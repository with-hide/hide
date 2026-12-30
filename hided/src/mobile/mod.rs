//! Mobile: this daemon on the operator's phone (PRD mobile-companion) and
//! outside bot connections on Hide's relay (mission-157).
//!
//! The daemon keeps listening on loopback only. A phone pairs with a
//! five-minute code from the relay's QR, holds a credential of its own, and
//! talks only inside an end-to-end Noise session that reaches this daemon by
//! one of two roads: Hide's relay (`relay.rs`), or the direct door on the
//! operator's tailnet (`direct.rs`) when the two share one. The direct door
//! runs only while a phone is paired or the QR window wants a code; the relay
//! socket also stays up while a bot connection that joined by the relay or a
//! live bot invite exists (`bot_relay.rs`, mission-157 D9), or a phone that was
//! let go has not heard so (`Phones::owes_goodbye`). In a phone session
//! (`phone.rs`) a phone sees the agent list (`projection.rs`), reads and answers one pane
//! (`pane.rs`), reads its agent's conversation (`conversation.rs`), and
//! receives Web Push (`push.rs`). The core knows nothing of
//! phones; this module reads its snapshot like any other client.
//!
//! A desktop window answers an agent's ask through here too
//! (`screen_ask.rs`, PRD desk-2-ui B14), on the phone's own ask rules
//! (`ask.rs`) and write, so the two never judge a choice apart.
//!
//! What the renderer sees is one `mobile` frame, republished on every
//! change; what it asks is one of the `mobile_*` events.

pub mod ask;
mod bot_relay;
mod bots;
pub mod calls;
pub mod command;
pub mod conversation;
pub mod dictation;
pub mod direct;
pub mod html_look;
pub mod look_budget;
pub mod looks;
pub mod pace;
pub mod page_shot;
pub mod pane;
pub mod phone;
pub mod phones;
pub mod projection;
pub mod prs;
mod public_page;
pub mod push;
pub mod relay;
pub mod screen_ask;
pub mod start;
pub mod store;
pub mod tailscale;
pub mod uploads;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use tokio::sync::{Notify, watch};

use crate::core::CoreHandle;
use crate::notifier::Recipient;
use hide_core::engine::EngineHandle;
use hide_relay_protocol::admission::PushOutcome;
use phones::{PairRefusal, Phones};
use projection::{
    AgentKey, PhoneAutomations, PhoneBotTurns, PhoneBots, PhoneMissions, PhoneNotices, PhonePrs,
    PhoneUsage, Projection,
};
use store::{
    ApnsRegistration, FcmRegistration, MobileSettings, Notifications, Opens, PhoneRecord, PushMode,
    PushSubscription,
};
use tailscale::CliSource;

fn projection_failed(stage: &str, message: &str) {
    hide_core::diagnostic!(
        json!({"component": "hided", "kind": "mobile.projection_failed", "stage": stage, "message": message})
    );
}

/// How often the resident loop wakes for its owed notices.
const OBSERVE_INTERVAL: Duration = Duration::from_secs(3);
/// How often the seven-day sweep runs.
const SWEEP_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// How often the direct door is reconciled: while it is wanted, to open it
/// once Tailscale is ready and to notice what changed under it; otherwise to
/// finish a removal that failed.
const BACKGROUND_INTERVAL: Duration = Duration::from_secs(60);
/// How many input request ids per phone are remembered to refuse a repeat: a
/// day of keys and replies, so the memory's name ([`Mobile::input_memory`])
/// seldom changes under a phone that comes back.
const REMEMBERED_INPUTS: usize = 256;
/// Live connections one phone may hold; a newer one closes the oldest.
const CONNECTIONS_PER_PHONE: usize = 2;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

/// The road a phone's session came by: Hide's relay, or the direct door on
/// the tailnet both machines share (`direct.rs`). The session is the same
/// Noise session on both.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Road {
    Relay,
    Direct,
}

impl Road {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Relay => "relay",
            Self::Direct => "direct",
        }
    }

    /// The live connection id a session of this road takes: the carrier's
    /// number, with a bit of the road's own, so the two roads' ids never meet
    /// each other or the loopback server's counter.
    pub(super) fn connection_id(self, connection: u32) -> u64 {
        u64::from(connection)
            | match self {
                Self::Relay => 1 << 63,
                Self::Direct => 1 << 62,
            }
    }

    fn analytics(self) -> hide_core::product_analytics::PhoneRoad {
        match self {
            Self::Relay => hide_core::product_analytics::PhoneRoad::Relay,
            Self::Direct => hide_core::product_analytics::PhoneRoad::Direct,
        }
    }
}

/// Where a phone's notices go: its Web Push subscription, or the relay for an
/// app (Apple for the iOS app, Google's FCM for the Android app), whose
/// registration is read again at send.
#[derive(Clone)]
enum Route {
    Web(PushSubscription),
    App,
}

/// An app phone's registration, read at send: one of the two a record holds.
enum AppRegistration {
    Apns(ApnsRegistration),
    Fcm(FcmRegistration),
}

impl Route {
    fn of(phone: &PhoneRecord) -> Option<Self> {
        match &phone.push {
            Some(subscription) => Some(Self::Web(subscription.clone())),
            None if phone.apns.is_some() || phone.fcm.is_some() => Some(Self::App),
            None => None,
        }
    }
}

/// How many notices wait for the relay link per phone, and how long one stays worth sending.
/// A notice is about what an agent is doing now; past a minute it is old news.
const HELD_PER_PHONE: usize = 8;
const HELD_MAX_AGE: Duration = Duration::from_secs(60);

/// A notice that found no relay link. The follower's first pass runs before the relay socket is admitted, so without
/// this the notice is dropped. At most one waits per agent tag (a newer notice for the tag replaces it, as it replaces
/// the older one on the phone), and the link's coming up sends each once.
struct Held {
    notice: Outgoing,
    at: std::time::Instant,
}

/// One notice on its way to one phone, whole from the follower's pass to its send: a job's (`send_jobs`), and the
/// same value through a hold for the relay link (`Held`, `flush_held`). It carries what is sent and what decides,
/// each time it is about to go, whether it still does: its serial says whether its root still waits
/// (`LiveNotices`), and `placed` whether the phones' rest holds it back (`Mobile::rested`).
#[derive(Clone, Debug)]
struct Outgoing {
    payload: Value,
    /// A waiting root's notice's serial (`LiveNotices`); `None` for a human delivery notice.
    generation: Option<u64>,
    /// The canonical notice, even on a legacy phone that sees a batch's lead.
    notice_key: Option<AgentKey>,
    /// The place rule gave this notice to the phones because no computer takes it (`Judged::placed`): no computer
    /// shows it later, so it goes whatever the phones' rest says, at its first send and after a hold alike.
    placed: bool,
}

/// Puts a notice at the end of a phone's held queue: it replaces the one held for the same agent tag, and the oldest
/// go past `HELD_PER_PHONE`.
fn hold_in(held: &mut VecDeque<Held>, notice: Outgoing, at: std::time::Instant) {
    let tag = notice.payload.get("tag").cloned();
    held.retain(|older| older.notice.payload.get("tag") != tag.as_ref());
    held.push_back(Held { notice, at });
    while held.len() > HELD_PER_PHONE {
        held.pop_front();
    }
}

/// Which notice of a waiting root is current, by tag. Each notice handed to delivery takes the next serial of this
/// Mobile's life, and closing the root's notice takes its tag out, so a job or held notice is sent or held only while
/// its serial is the tag's current one: a notice closed before it went out is never sent, and one of an earlier wait
/// never rides on a later one. A human delivery notice carries no serial and is never withdrawn. One entry per root
/// with a notice out, taken out by its close or by `clear` when the follower stops tracking.
#[derive(Default)]
struct LiveNotices {
    current: HashMap<String, u64>,
    serial: u64,
}

impl LiveNotices {
    fn stamp(&mut self, tag: String) -> u64 {
        self.serial += 1;
        self.current.insert(tag, self.serial);
        self.serial
    }

    fn close(&mut self, tag: &str) {
        self.current.remove(tag);
    }

    fn is_current(&self, notice: &Outgoing) -> bool {
        notice.generation.is_none_or(|generation| {
            let tag = notice.notice_key.as_ref().map(AgentKey::tag);
            tag.as_deref()
                .or_else(|| notice.payload.get("tag").and_then(Value::as_str))
                .and_then(|tag| self.current.get(tag))
                == Some(&generation)
        })
    }
}

/// What became of a waiting notice at the moment it was to be sent or held.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Handoff {
    /// Its root stopped waiting first: nothing was sent.
    Withdrawn,
    /// Older than `HELD_MAX_AGE`: nothing was sent.
    Expired,
    /// Handed to the push path, whatever it answered.
    Tried,
}

/// One notice for one phone.
struct Job {
    phone_id: String,
    route: Route,
    notice: Outgoing,
}

/// What one notifier pass gives the phones ([`notice_pass`]).
#[derive(Debug, Default, PartialEq)]
struct Judged {
    rings: Vec<PhoneRing>,
    /// The notices that close, by key.
    seen: BTreeSet<AgentKey>,
    /// Pass-local legacy clears, sent only with a push from this pass.
    legacy: BTreeMap<Recipient, BTreeSet<String>>,
    /// How many lines 내 차례 has as this pass read it, which each notice
    /// carries for the phone's app icon number (`push::with_lines`).
    lines: usize,
}

/// One ring for the phones.
#[derive(Clone, Debug, PartialEq)]
struct PhoneRing {
    notice: push::Notice,
    /// What a phone whose app reads no batch is sent instead.
    lead: push::Notice,
    /// The place rule gave it to the phones though a computer may be in
    /// use: one a computer was handed and did not take, or one no computer
    /// could be handed (PRD device-connect-iroh B71). No computer shows it
    /// later, so the phones' rest does not hold it back.
    placed: bool,
}

/// Withdraws the waiting notices a follower handed out when it ends, on every path (`Mobile::withdraw_waiting`).
struct WithdrawOnExit(Arc<Mobile>);

impl Drop for WithdrawOnExit {
    fn drop(&mut self) {
        self.0.withdraw_waiting();
    }
}

/// Whether a phone whose app opens `opens` opens the notice `payload` that
/// is a line's no agent row carries, or a batch's.
fn opens_payload(opens: store::Opens, payload: &Value) -> bool {
    if payload.get("kind").and_then(Value::as_str) == Some(push::LineKind::List.as_str()) {
        opens.list
    } else {
        opens.own
    }
}

/// A held notice waits at most `HELD_MAX_AGE`: a flush after that drops it instead of sending a stale question.
fn held_expired(at: std::time::Instant, now: std::time::Instant) -> bool {
    now.saturating_duration_since(at) > HELD_MAX_AGE
}

struct Inner {
    settings: MobileSettings,
    phones: Phones,
    /// Until when the QR window (or `hide phone pair`) wants a code: the
    /// relay comes up for it with no phone paired, and a code is made once it
    /// connects. It ends with the code's life, so an asker that left without
    /// saying so keeps nothing running.
    pairing: Option<u64>,
    /// The tailnet name the phones' `hello` names as the direct door, once
    /// this daemon's own check through it answered (`direct.rs`).
    direct: Option<String>,
    /// The name and daemon port whose door this daemon last opened itself.
    door_checked: Option<(String, u16)>,
    /// The last reason the door gave for not opening, recorded once
    /// (`Mobile::say`), and how many passes in a row it has not opened,
    /// which slow the background clock (`direct::door_interval`).
    door_said: Option<Value>,
    door_failures: u32,
    relay_state: relay::State,
    relay_keys: Option<Arc<relay::Keys>>,
    /// The running relay socket's push path, while it runs; the only way an
    /// iOS app phone's notice reaches Apple (`docs/RELAY_PROTOCOL.md`).
    relay_link: Option<relay::Link>,
    /// Renderer connections with Settings › Devices open.
    observers: HashSet<u64>,
    /// Notices for an iOS app phone that found no relay link, kept until one is up (`Held`).
    held: HashMap<String, VecDeque<Held>>,
    /// Which waiting root's notice is current (`LiveNotices`).
    live: LiveNotices,
    /// The one notifier's state (`crate::notifier`).
    notices: crate::notifier::Notifier,
    /// Since when no one can be told, while they are waited for
    /// ([`Mobile::follower_active`]).
    alone_since: Option<std::time::Instant>,
    /// Input request ids each phone sent, and how each ended (PRD B27).
    inputs: HashMap<String, Inputs>,
    /// Whether a pass is owed for a change no pass has read yet.
    reconcile_owed: PassOwed,
    /// The last code a phone paired with, by its `command::code_id`, and
    /// that phone's name: what `hide phone pair` waits for.
    paired_code: Option<(String, String)>,
    /// New phones whose "새 폰이 연결됐어요" the phones already paired and the
    /// connected computers that may open this one are still owed (PRD
    /// device-connect-iroh D-70), oldest first. `observe_loop` sends
    /// them, one batch at a time; a computer keeps no more than
    /// `phones::MAX_PHONES` phones, so no more are owed, and at that cap the
    /// oldest is dropped.
    paired_notices: VecDeque<PhoneRecord>,
    /// The other machines this computer opens that run work of their own,
    /// as the follower last read them (`other_machines`).
    machines: Vec<OtherMachine>,
}

/// A change of hide's own settings, or the start, that no pass has read yet.
/// A pass takes it when it reads the settings, so two changes that arrive
/// before a pass starts cost one pass, and a pass never repeats what an
/// earlier one already read.
#[derive(Clone, Copy, Debug)]
struct PassOwed(bool);

impl PassOwed {
    fn owe(&mut self) {
        self.0 = true;
    }

    /// Whether a pass that reads the settings now should run, and the debt it
    /// settles by running. A forced pass (the background clock) runs whatever
    /// is owed, because it asks Tailscale again rather than act on a change
    /// of ours.
    fn owed(&self) -> bool {
        self.0
    }

    fn take(&mut self, forced: bool) -> bool {
        let run = forced || self.0;
        if run {
            self.0 = false;
        }
        run
    }
}

impl Inner {
    /// The QR window closed: its code goes, and with it the roads' reason to
    /// run for a pairing. True when a pairing was wanted.
    fn end_pairing(&mut self) -> bool {
        self.phones.clear_code();
        self.pairing.take().is_some()
    }

    /// Whether the phones' roads are needed: a phone that can connect is
    /// paired, or the QR window wants a code. With neither, nothing runs
    /// (mission-127).
    fn phone_roads_needed(&self) -> bool {
        self.pairing.is_some() || !self.phones.none_current()
    }

    /// Whether the roads run: they are needed and this host reaches out.
    fn phone_roads_wanted(&self, network: bool) -> bool {
        network && self.phone_roads_needed()
    }

    /// Whether the relay socket is needed: phone roads, live bot demand, or a
    /// phone that was let go and has not heard it, which only a refusal over
    /// the link can tell (`Phones::owes_goodbye`). That last one opens no
    /// direct door and keeps no program running.
    /// Keys are prepared for this demand even before networking is enabled.
    fn relay_socket_needed(
        &self,
        bot_relay_demand: &hide_core::access::BotRelayDemand,
        now_ms: u64,
    ) -> bool {
        self.phone_roads_needed()
            || bot_relay_demand.is_live(now_ms)
            || self.phones.owes_goodbye(now_ms)
    }

    /// Whether the relay socket runs for that demand on this host.
    fn relay_socket_wanted(
        &self,
        network: bool,
        bot_relay_demand: &hide_core::access::BotRelayDemand,
        now_ms: u64,
    ) -> bool {
        network && self.relay_socket_needed(bot_relay_demand, now_ms)
    }

    /// The relay link is now `state`, which only the link and its
    /// supervisor say, whether or not anything still wants it. A link that
    /// connects makes the code a QR window waits for; any other state voids
    /// the code, which only a connected link carries. True when it changed.
    fn relay_moved(&mut self, state: relay::State) -> bool {
        if self.relay_state == state {
            return false;
        }
        if state == relay::State::Connected {
            // The QR window asked before the relay was up: its code is made now.
            if self.pairing.is_some() && self.phones.code().is_none() {
                let (_, expires) = self.phones.new_code(now_ms());
                self.pairing = Some(expires);
            }
        } else {
            self.phones.clear_code();
        }
        self.relay_state = state;
        true
    }
}

/// Where one input request id stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputState {
    /// Being written now; a repeat must not write it again.
    InFlight,
    /// The engine took it.
    Written,
    /// The engine did not answer in time: it may or may not have landed, so a
    /// repeat of this id is never written again.
    Uncertain,
}

/// The input request ids one phone sent, the newest last, and how many it has
/// ever claimed here.
#[derive(Default)]
struct Inputs {
    seen: VecDeque<(String, InputState)>,
    claimed: usize,
}

/// What a phone's input request id allows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reservation {
    /// A new id: write it now.
    Write,
    /// Seen before, in this state: answer from it without writing.
    Seen(InputState),
}

/// A live bot connection session on the relay road (`bot_relay.rs`).
struct LiveBot {
    connection_id: String,
    revoked: watch::Sender<bool>,
}

#[derive(Debug)]
pub(super) enum BotSlotError {
    Unauthorized,
    Busy,
}

pub(super) struct BotSessionGuard {
    mobile: Arc<Mobile>,
    session_id: u64,
}

impl Drop for BotSessionGuard {
    fn drop(&mut self) {
        self.mobile
            .live_bots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.session_id);
    }
}

/// A phone on a live connection.
struct LivePhone {
    phone_id: String,
    /// The road its session came by, which Settings › Devices shows.
    road: Road,
    viewing: Option<AgentKey>,
    /// The Hide Bot thread this connection has open (`bot_viewing`).
    thread: Option<u64>,
    /// Its bundle shows the agents' usage.
    usage: bool,
    close: Arc<Notify>,
    /// Why it ended, told as it goes (`Mobile::unregister`).
    ended: phone::Ended,
    /// When it registered, so a phone's newest connection wins.
    since: u64,
}

impl LivePhone {
    /// Asks its loop to close it, which tells the phone.
    fn end(&self, reason: &'static str) {
        self.ended.because(reason);
        self.close.notify_one();
    }
}

/// What the phones show now, as the core is told it (`phone_viewing`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Viewing {
    panes: BTreeSet<String>,
    threads: BTreeSet<u64>,
    usage: bool,
}

/// What every phone loop is told besides the agent list.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PhoneMeta {
    pub push_mode: PushMode,
    pub live_phones: usize,
    /// The other machines this computer opens that run work of their own
    /// ([`other_machines`]).
    pub machines: Vec<OtherMachine>,
}

/// Another machine this computer opens over a connection between two Hides
/// and that tells it work of its own (`navigator.peer_work`): its work is
/// that machine's, which a phone sees only once it adds that machine, so a
/// phone that has not hears of it once (PRD device-connect-iroh B56, D-57).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct OtherMachine {
    /// Its product device id, which its own phone hello names it by
    /// (`machine`).
    pub machine: String,
    pub name: String,
}

/// The most other machines a phone is told of: as many as the gathered view
/// shows computers.
pub const MAX_OTHER_MACHINES: usize = 16;

/// [`OtherMachine`]s from the core's rest: each machine `navigator.peer_work`
/// lists, named as `navigator.peers` names it, by name, at most
/// [`MAX_OTHER_MACHINES`]. One with no name there is left out.
pub fn other_machines(rest: &Value) -> Vec<OtherMachine> {
    let navigator = &rest["navigator"];
    let peers = navigator["peers"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut machines: Vec<OtherMachine> = navigator["peer_work"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|work| {
            let key = work["key"].as_str()?;
            let peer = peers
                .iter()
                .find(|peer| peer["key"].as_str() == Some(key))?;
            Some(OtherMachine {
                machine: work["device_id"].as_str()?.to_owned(),
                name: peer["name"]
                    .as_str()
                    .filter(|name| !name.is_empty())?
                    .to_owned(),
            })
        })
        .collect();
    machines.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.machine.cmp(&b.machine)));
    machines.dedup_by(|a, b| a.machine == b.machine);
    machines.truncate(MAX_OTHER_MACHINES);
    machines
}

pub struct Config {
    pub state_dir: PathBuf,
    /// Where this Mac's agents write their transcripts.
    pub home: PathBuf,
    pub port: u16,
    pub relay_url: String,
    /// Checks the direct door on loopback, for a test or a development run
    /// whose tailnet name does not resolve (`HIDE_DIRECT_CHECK_LOOPBACK`).
    pub direct_check_loopback: bool,
    pub cli: CliSource,
    /// The machine's name on the phone (`mac_name`), as other Hides name it.
    pub host_name: Option<String>,
    pub core: Arc<CoreHandle>,
    /// Asked at every write to a pane, so a reply never lands in the shell
    /// under an agent that is ending, asleep or waking.
    pub input_gate: Arc<hide_core::input_gate::PaneInputGate>,
    /// Which connections show a start surface; a phone's open start sheet is one.
    pub start_demand: Arc<crate::demand::ObservationDemand>,
    /// Whether this host reaches outside the machine (the relay, its
    /// observers, the `tailscale serve` entry): every daemon's does, and a
    /// test that drives the phone boundary alone starts none of it.
    pub network: bool,
    /// The desktop windows' notifications, judged on the projection this
    /// follower reads (`desktop_notices.rs`).
    pub desktop: Arc<crate::desktop_notices::DesktopNotices>,
    /// The boundary and the roots a phone's file read is confined by: the
    /// ones the desktop's `file_bytes` uses (`looks.rs`).
    pub boundary: Arc<crate::boundary::Boundary>,
    pub roots: Arc<crate::RootFollower>,
    /// The desktop windows' gateways, which a page View's screenshot goes
    /// through (`page_shot.rs`).
    pub browser_control: Arc<crate::browser_control::BrowserControl>,
    /// The outside files agents opened, which a View of one is read from
    /// (`looks.rs`).
    pub outside_files: Arc<crate::outside_files::OutsideFiles>,
    /// The store a phone's attached files are uploaded into: the desktop's
    /// uploads' own, with its caps, eviction and release (`uploads.rs`).
    pub attachments: Arc<crate::attachments::Attachments>,
    /// The engine this computer's windows dictate with, which a phone's
    /// sound goes to too (`dictation.rs`).
    pub voice: Arc<crate::voice::Dictation>,
    /// The desktop windows' keyed Hide Bot sends, which a phone's send with
    /// files runs under too (`desk_thread_call::phone_send`), so the same
    /// post is made once whichever screen sent it.
    pub desk_calls: Arc<crate::desk_thread_call::KeyedCalls>,
    /// Shared bot `read --wait` slot accounting (`desk_talk::Talk`), shared
    /// between local `hide bot` commands and relay bot sessions.
    pub desk_talk: Arc<crate::desk_talk::Talk>,
    /// The kept pictures of mission nodes' pages, which a phone reads by the
    /// name its mission frame carries (`still_open`, `looks.rs`): the
    /// desktop's own reader (`PageStills::open`).
    pub page_stills: Arc<crate::page_stills::PageStills>,
}

/// Keys typed into a pane that a node refused after taking them, or whose
/// connection ended before anything came back: the core's `last_error` of
/// the kinds the desktop shows as its input-lost notice.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct KeysLost {
    pub pane_id: String,
    pub kind: &'static str,
    occurred_at: u64,
}

impl KeysLost {
    fn of(rest: &Value) -> Option<Self> {
        let error = rest.pointer("/status/last_error")?;
        let kind = error["kind"].as_str()?;
        Some(Self {
            pane_id: error["pane_id"].as_str()?.to_owned(),
            kind: hide_node::terminal::KEYS_NOT_SENT
                .into_iter()
                .find(|known| *known == kind)?,
            occurred_at: error["occurred_at"].as_u64()?,
        })
    }
}

pub struct Mobile {
    config: Config,
    inner: Mutex<Inner>,
    /// Names this process's memory of the phones' input request ids, which
    /// begins empty with it; none where the system gave no random bytes.
    input_memory: Option<String>,
    /// One pass of the direct door at a time, so two changes or two startup
    /// passes converge on one serve entry (`Inner::reconcile_owed` keeps the
    /// second from running at all when the first has read what it was asked
    /// about).
    reconcile_lock: tokio::sync::Mutex<()>,
    /// The direct door's sockets and their numbers (`direct.rs`).
    door: direct::Door,
    frame: watch::Sender<Arc<Value>>,
    projection: watch::Sender<Arc<Projection>>,
    /// The missions a phone lists, built from the same inputs as `projection`.
    missions: watch::Sender<Arc<PhoneMissions>>,
    /// The pull requests a phone lists, built from the same inputs as `projection`.
    prs: watch::Sender<Arc<PhonePrs>>,
    /// The automations a phone lists, built from the core's own section.
    automations: watch::Sender<Arc<PhoneAutomations>>,
    /// Hide Bot's bots, their rows and their 내 차례 lines a phone lists,
    /// built from the core's own `desk` and `desk_threads` sections.
    bots: watch::Sender<Arc<PhoneBots>>,
    /// The keys typed into a pane that it told last were not sent or may not
    /// have arrived: each phone with that pane open is told once.
    keys_lost: watch::Sender<Option<KeysLost>>,
    /// What each running Hide Bot turn does now, projected from the core's
    /// `desk_live`, which moves with every word a turn writes: sent on only
    /// when a step, a start or an end moved.
    bot_turns: watch::Sender<Arc<PhoneBotTurns>>,
    /// The core's one notice list as a phone reads it (mission-135 phone):
    /// its missions', automations' and Hide Bot threads' items on the
    /// machines `projection` lists, and its 내 차례 count.
    notices: watch::Sender<Arc<PhoneNotices>>,
    /// The agents' usage a phone shows, built from the core's own `usage`
    /// section, its pins and its profiles' names.
    usage: watch::Sender<Arc<PhoneUsage>>,
    /// What the Views took of this computer's day on the relay, every
    /// phone's together (`look_budget.rs`).
    look_budget: Arc<look_budget::LookBudget>,
    /// The one read of a pull request's file under way (`looks::open_pr_file`).
    pr_file_turn: Arc<tokio::sync::Semaphore>,
    /// This machine's missions and automations in 내 차례, read in full for
    /// the notifier, past the caps of the phone's frames.
    own_asks: watch::Sender<Arc<hide_core::agent_state::push::OwnAsks>>,
    /// The core's one notice list and what words its items, as one pass of
    /// the follower laid them, for what this machine tells the machines that
    /// open it (`hide_core::peer_work::told`).
    own_work: watch::Sender<hide_core::peer_work::OwnWork>,
    /// What the start sheet lists, republished when it changes.
    catalog: watch::Sender<Arc<start::Catalog>>,
    /// The core's answers to start requests, for the requests waiting on them.
    answers: watch::Sender<start::Answers>,
    starts: start::Desk,
    meta: watch::Sender<PhoneMeta>,
    notice_moves: watch::Sender<()>,
    live: Mutex<HashMap<u64, LivePhone>>,
    /// Live bot sessions on the relay road (`bot_relay.rs`), closed at once on
    /// revoke, leave or bot delete.
    live_bots: Mutex<HashMap<u64, LiveBot>>,
    /// What the bots want of the relay and of the idle exit, from the core.
    bot_relay_demand: watch::Receiver<hide_core::access::BotRelayDemand>,
    /// The keys and codes the relay door refused lately, counted so a flood
    /// of them never fills the log (`bot_relay::RefusalWindow`).
    bot_refusals: Mutex<bot_relay::RefusalWindow>,
    /// The agents the core was last told the phones have open
    /// (`announce_viewing`); held while the core is told, so two changes
    /// reach it in the order they happened.
    viewing_announced: Mutex<Viewing>,
    vapid: Option<push::Vapid>,
    wake: Notify,
    stopping: watch::Sender<bool>,
    relay_change: watch::Sender<u64>,
    relay_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// The task that runs Mobile's resident loops: the seven-day sweep, and
    /// once the core opens, `observe_loop`, `follow` and the first reconcile.
    /// `shutdown` joins it, and with it the notice batch and delivery pass
    /// the observe loop has in flight.
    resident_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

/// What a reply the write refused tells the core of the terminal's input, for
/// the strip above every conversation box (`docs/delivery.md`, Words left in
/// the terminal's input): the words it held, an empty string where
/// `그대로 보내기` found it empty, or nothing for any other refusal.
fn unsent_held(unwritten: &hide_core::operator_input::Unwritten) -> Option<&str> {
    use hide_core::operator_input::{LEFT_GONE, Unwritten};
    match unwritten {
        Unwritten::Holds(words) => Some(words),
        Unwritten::Unready(LEFT_GONE) => Some(""),
        _ => None,
    }
}

impl Mobile {
    /// The core's own machine, whose agents the navigator lists.
    pub fn node(&self) -> &hide_core::node::NodeId {
        self.config.core.node()
    }

    pub fn start(config: Config) -> Arc<Self> {
        let mut settings: MobileSettings = store::read(&store::settings_path(&config.state_dir));
        let vapid = match settings
            .vapid_pkcs8
            .as_deref()
            .and_then(|stored| URL_SAFE_NO_PAD.decode(stored).ok())
            .map(|bytes| push::Vapid::from_pkcs8(&bytes))
        {
            Some(Ok(vapid)) => Some(vapid),
            _ => match push::Vapid::generate() {
                Ok((vapid, pkcs8)) => {
                    settings.vapid_pkcs8 = Some(URL_SAFE_NO_PAD.encode(pkcs8));
                    store::write_logged(&store::settings_path(&config.state_dir), &settings);
                    Some(vapid)
                }
                Err(message) => {
                    hide_core::diagnostic!(json!({
                        "component": "mobile_push", "kind": "vapid.unavailable", "message": message,
                    }));
                    None
                }
            },
        };
        let mut phones = Phones::load(store::phones_path(&config.state_dir));
        // The switch is gone (mission-127): phones an operator had switched
        // off would otherwise connect again with nothing asked. They end
        // here, before anything can let them in, and the old "off" is cleared
        // only once the list without them is on disk. Until then every write
        // of the settings keeps it (`MobileSettings::enabled`), so a list that
        // could not be written ends them again on the next start. A phone
        // paired before the off is cleared ends then too: it fails closed,
        // and the log says why.
        if settings.enabled == Some(false) {
            let (ended, saved) = phones.revoke_all();
            for phone in ended {
                hide_core::diagnostic!(json!({
                    "component": "mobile_phone", "kind": "phone.revoked", "phone_id": phone.id,
                    "reason": "phones_were_off", "had_subscription": phone.reachable(),
                }));
            }
            if saved {
                settings.enabled = None;
            }
            if !saved || !store::write_logged(&store::settings_path(&config.state_dir), &settings) {
                hide_core::diagnostic!(json!({
                    "component": "mobile_phone", "kind": "phones_off.kept",
                    "list_saved": saved,
                    "message": "the old switch stays off on disk: the phones on file end again at the next start",
                }));
            }
        }
        phones.owe_older_goodbyes(settings.relay_keys.is_some(), now_ms());
        let push_mode = settings.push_mode;
        let bot_relay_demand = config.core.bot_relay_demand();
        let look_budget = look_budget::LookBudget::load(store::views_path(&config.state_dir));
        let starts = start::Desk::new({
            let desktop = Arc::clone(&config.desktop);
            move || desktop.phone_input(std::time::Instant::now())
        });
        let mobile = Arc::new(Self {
            inner: Mutex::new(Inner {
                settings,
                phones,
                pairing: None,
                direct: None,
                door_checked: None,
                door_said: None,
                door_failures: 0,
                relay_state: relay::State::Off,
                relay_keys: None,
                relay_link: None,
                observers: HashSet::new(),
                held: HashMap::new(),
                live: LiveNotices::default(),
                notices: crate::notifier::Notifier::new(crate::notifier::Rung::load(
                    &config.state_dir,
                )),
                alone_since: None,
                inputs: HashMap::new(),
                reconcile_owed: PassOwed(true),
                paired_code: None,
                paired_notices: VecDeque::new(),
                machines: Vec::new(),
            }),
            input_memory: crate::attachments::random_id(),
            config,
            reconcile_lock: tokio::sync::Mutex::new(()),
            door: direct::Door::default(),
            frame: watch::channel(Arc::new(Value::Null)).0,
            projection: watch::channel(Arc::new(Projection::default())).0,
            missions: watch::channel(Arc::new(PhoneMissions::default())).0,
            prs: watch::channel(Arc::new(PhonePrs::default())).0,
            automations: watch::channel(Arc::new(PhoneAutomations::default())).0,
            bots: watch::channel(Arc::new(PhoneBots::default())).0,
            keys_lost: watch::channel(None).0,
            bot_turns: watch::channel(Arc::new(PhoneBotTurns::default())).0,
            notices: watch::channel(Arc::new(PhoneNotices::default())).0,
            usage: watch::channel(Arc::new(PhoneUsage::default())).0,
            look_budget: Arc::new(look_budget),
            pr_file_turn: Arc::new(tokio::sync::Semaphore::new(1)),
            own_asks: watch::channel(Arc::default()).0,
            own_work: watch::channel(hide_core::peer_work::OwnWork::default()).0,
            catalog: watch::channel(Arc::new(start::Catalog::default())).0,
            answers: watch::channel(Arc::new(Vec::new())).0,
            starts,
            meta: watch::channel(PhoneMeta {
                push_mode,
                ..PhoneMeta::default()
            })
            .0,
            notice_moves: watch::channel(()).0,
            live: Mutex::new(HashMap::new()),
            live_bots: Mutex::new(HashMap::new()),
            bot_relay_demand,
            bot_refusals: Mutex::default(),
            viewing_announced: Mutex::default(),
            vapid,
            wake: Notify::new(),
            stopping: watch::channel(false).0,
            relay_change: watch::channel(0).0,
            relay_task: Mutex::new(None),
            resident_task: Mutex::new(None),
        });
        let restored = mobile.lock().notices.standing_tags();
        crate::desktop_notices::DesktopNotices::publish_peers(
            &mobile.config.desktop.peer_notices(),
            &restored,
        );
        // A notice for an app phone carries the relay room, which comes from these keys. The
        // supervisor's first pass makes them too, but a notice can be delivered before that pass
        // runs (`push_payload`), and one that finds no keys is dropped with its closes; making
        // them here means the first delivery reads the same pair as every later one.
        mobile.prepare_relay_keys();
        *mobile
            .relay_task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some(tokio::spawn(relay::supervise(Arc::clone(&mobile))));
        mobile.sweep();
        mobile.publish();
        let startup = Arc::clone(&mobile);
        let opened = async move {
            if !startup.config.network || *startup.stopping.borrow() {
                return;
            }
            tokio::join!(
                Arc::clone(&startup).observe_loop(),
                Arc::clone(&startup).follow(),
                startup.reconcile_if_owed(),
            );
        };
        let resident = tokio::spawn({
            let sweeping = Arc::clone(&mobile);
            let bot_watch = Arc::clone(&mobile);
            async move {
                tokio::join!(
                    sweeping.sweep_loop(),
                    bot_watch.watch_bot_relay_demand(),
                    opened,
                );
            }
        });
        *mobile
            .resident_task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(resident);
        mobile
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn live(&self) -> std::sync::MutexGuard<'_, HashMap<u64, LivePhone>> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn save_settings(&self, inner: &Inner) {
        store::write_logged(
            &store::settings_path(&self.config.state_dir),
            &inner.settings,
        );
    }

    /// Makes the relay keys before anything needs them, while a road is wanted: a notice's room, a
    /// pairing QR, a bot invite, the relay link and the direct door all read the one pair.
    fn prepare_relay_keys(&self) {
        if !self.relay_socket_needed() {
            return;
        }
        // A pair that cannot be made leaves no room for a notice, so the relay line says so
        // (`key_unavailable`, with its retry) instead of a notice failing later on its own.
        if self.relay_keys().is_err() {
            hide_core::diagnostic!(json!({
                "component": "mobile_relay", "kind": "relay.keys_unprepared",
            }));
            self.relay_state(relay::State::KeyUnavailable);
        }
    }

    pub(crate) fn relay_keys(&self) -> Result<Arc<relay::Keys>, ()> {
        let mut inner = self.lock();
        if let Some(keys) = &inner.relay_keys {
            return Ok(Arc::clone(keys));
        }
        if let Some(stored) = &inner.settings.relay_keys {
            let keys = Arc::new(relay::Keys::load(stored).map_err(|_| ())?);
            inner.relay_keys = Some(Arc::clone(&keys));
            return Ok(keys);
        }
        let (keys, stored) = relay::Keys::generate().map_err(|_| ())?;
        let mut settings = inner.settings.clone();
        settings.relay_keys = Some(stored);
        // Never advertise an identity whose private keys were not persisted.
        if !store::write_logged(&store::settings_path(&self.config.state_dir), &settings) {
            return Err(());
        }
        inner.settings = settings;
        let keys = Arc::new(keys);
        inner.relay_keys = Some(Arc::clone(&keys));
        Ok(keys)
    }

    /// This machine's relay room when relay keys already exist on disk or in
    /// memory; returns `None` without generating keys when this machine has
    /// never paired a phone or made a bot invite.
    pub fn relay_room(&self) -> Option<String> {
        let mut inner = self.lock();
        if let Some(keys) = &inner.relay_keys {
            return Some(keys.room());
        }
        let stored = inner.settings.relay_keys.as_ref()?;
        let keys = Arc::new(relay::Keys::load(stored).ok()?);
        let room = keys.room();
        inner.relay_keys = Some(keys);
        Some(room)
    }

    /// Whether the phones' direct road runs (`Inner::phone_roads_wanted`): the Tailscale
    /// direct door serves phones only, never bot connections.
    fn phone_roads_wanted(&self) -> bool {
        self.lock().phone_roads_wanted(self.config.network)
    }

    /// Whether the relay socket is needed, independent of networking.
    fn relay_socket_needed(&self) -> bool {
        self.lock()
            .relay_socket_needed(&self.bot_relay_demand.borrow(), now_ms())
    }

    /// Whether the relay socket runs for that demand on this host.
    fn relay_socket_wanted(&self) -> bool {
        self.lock().relay_socket_wanted(
            self.config.network,
            &self.bot_relay_demand.borrow(),
            now_ms(),
        )
    }

    /// Registers one authenticated bot session on the relay road, enforcing
    /// per-connection and total caps and checking standing under one lock so
    /// a concurrent revoke never leaves a session open.
    pub(super) fn register_bot(
        self: &Arc<Self>,
        session_id: u64,
        connection_id: String,
    ) -> Result<(BotSessionGuard, watch::Receiver<bool>), BotSlotError> {
        let mut bots = self
            .live_bots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !self.bot_relay_demand.borrow().stands(&connection_id) {
            return Err(BotSlotError::Unauthorized);
        }
        if bots.len() >= bot_relay::MAX_SESSIONS {
            return Err(BotSlotError::Busy);
        }
        let for_connection = bots
            .values()
            .filter(|bot| bot.connection_id == connection_id)
            .count();
        if for_connection >= bot_relay::MAX_CONNECTION_SESSIONS {
            return Err(BotSlotError::Busy);
        }
        let (revoked_tx, revoked_rx) = watch::channel(false);
        bots.insert(
            session_id,
            LiveBot {
                connection_id,
                revoked: revoked_tx,
            },
        );
        Ok((
            BotSessionGuard {
                mobile: Arc::clone(self),
                session_id,
            },
            revoked_rx,
        ))
    }

    fn close_revoked_bots(&self, demand: &hide_core::access::BotRelayDemand) {
        let bots = self
            .live_bots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for bot in bots.values() {
            if !demand.stands(&bot.connection_id) {
                let _ = bot.revoked.send(true);
            }
        }
    }

    fn close_all_bots(&self) {
        let bots = self
            .live_bots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for bot in bots.values() {
            let _ = bot.revoked.send(true);
        }
    }

    async fn watch_bot_relay_demand(self: Arc<Self>) {
        let mut demand = self.bot_relay_demand.clone();
        let mut stopping = self.stopping.subscribe();
        loop {
            if *stopping.borrow_and_update() {
                break;
            }
            let current = demand.borrow_and_update().clone();
            self.close_revoked_bots(&current);
            if self.relay_socket_wanted() {
                self.prepare_relay_keys();
            }
            self.relay_changed();
            let expiry_sleep = if current.connections.is_empty() {
                current.invite_until_ms.and_then(|until| {
                    let wait_ms = until.saturating_sub(now_ms());
                    (wait_ms > 0).then(|| Duration::from_millis(wait_ms.saturating_add(50)))
                })
            } else {
                None
            };
            match expiry_sleep {
                Some(wait) => {
                    tokio::select! {
                        changed = demand.changed() => {
                            if changed.is_err() {
                                break;
                            }
                        }
                        _ = tokio::time::sleep(wait) => {}
                        _ = stopping.wait_for(|stopping| *stopping) => break,
                    }
                }
                None => {
                    tokio::select! {
                        changed = demand.changed() => {
                            if changed.is_err() {
                                break;
                            }
                        }
                        _ = stopping.wait_for(|stopping| *stopping) => break,
                    }
                }
            }
        }
    }

    fn relay_state(&self, state: relay::State) {
        if self.lock().relay_moved(state) {
            self.publish();
        }
    }

    /// Whether the relay link may end now that it carries no peer: true
    /// when nothing wants it, and then it is already off. The answer and the
    /// state change under one lock, so a QR window asking at the same moment
    /// either finds the link connected and gets its code on it, or finds it
    /// off and gets its code from the next link (`show_code`).
    fn release_relay(&self) -> bool {
        let moved = {
            let mut inner = self.lock();
            if inner.relay_socket_wanted(
                self.config.network,
                &self.bot_relay_demand.borrow(),
                now_ms(),
            ) {
                return false;
            }
            inner.relay_moved(relay::State::Off)
        };
        if moved {
            self.publish();
        }
        true
    }

    fn relay_changed(&self) {
        self.relay_change
            .send_modify(|generation| *generation = generation.wrapping_add(1));
    }

    /// Whether the roads are wanted may have changed (a phone paired or left,
    /// the QR window opened or closed): the relay supervisor reads it again
    /// and the direct door owes a pass, which the resident loop runs.
    /// The relay link's state stays what the link is: one still up while
    /// nothing wants it is left to the link, which ends itself
    /// (`release_relay`), so a QR window opened again before then reads it
    /// connected.
    fn roads_changed(&self) {
        if self.relay_socket_wanted() {
            self.prepare_relay_keys();
        }
        self.relay_changed();
        self.owe_pass();
    }

    /// The machine's name on the phone.
    pub fn mac_name(&self) -> Option<String> {
        self.config.host_name.clone()
    }

    /// The tailnet name the direct door answers at, while it does: the
    /// `direct` of every `hello` (`direct.rs`).
    pub fn direct_host(&self) -> Option<String> {
        self.lock().direct.clone()
    }

    /// The operator acted on the phone of live `connection`: the core counts
    /// the phone's day with the road its session came by.
    pub fn note_phone_active(&self, connection: u64) {
        let road = self.live().get(&connection).map(|phone| phone.road);
        if let Some(road) = road {
            self.config.core.note_phone_active(road.analytics());
        }
    }

    /// A phone that can connect keeps the daemon from its idle exit (D-10),
    /// and so does a bot connection, by either road, or a live bot invite:
    /// its program reaches Hide only while this daemon runs (ADR 0023).
    pub fn keep_alive(&self) -> bool {
        self.phone_paired() || self.bot_relay_demand.borrow().keeps_running(now_ms())
    }

    /// Whether a phone is paired that the door still lets in, connected now
    /// or not: what an agent opens with no window waits on its list. One past
    /// the seven-day rule is not, whether or not the sweep has come by.
    pub fn phone_let_in(&self) -> bool {
        let live: Vec<String> = self
            .live()
            .values()
            .map(|phone| phone.phone_id.clone())
            .collect();
        self.lock().phones.let_in(now_ms(), &live)
    }

    /// Whether a phone that can connect is paired.
    fn phone_paired(&self) -> bool {
        !self.lock().phones.none_current()
    }

    /// The follower reads the core for the phones while Mobile is on with a
    /// phone paired, and for the computers while one could show a notice (a
    /// desktop window has notifications on, or a computer that may open
    /// this machine is connected), so they share one snapshot read per burst.
    /// Whoever could be told and left, as this Hide or the one before it
    /// ended, is waited for a moment (`notifier::VANISHED_TTL`), so an ask
    /// that comes meanwhile rings for whoever comes first.
    fn follower_active(&self) -> bool {
        self.follower_active_at(std::time::Instant::now())
    }

    /// The clock here stops while the computer sleeps, which only has the
    /// follower wait longer: what it holds has a time of its own.
    fn follower_active_at(&self, at: std::time::Instant) -> bool {
        let judging = self.config.desktop.judging();
        let mut inner = self.lock();
        if judging || !inner.phones.none_current() || inner.notices.has_recipients() {
            inner.alone_since = None;
            return true;
        }
        if !inner.notices.told() {
            return false;
        }
        let since = *inner.alone_since.get_or_insert(at);
        at.saturating_duration_since(since) < crate::notifier::VANISHED_TTL
    }

    /// Republishes the phone's automations when they changed, and records
    /// when the list first goes over its caps, not on every change while it
    /// stays over (the count is in the frame).
    fn publish_automations(&self, automations: PhoneAutomations) {
        self.automations.send_if_modified(|current| {
            if **current == automations {
                return false;
            }
            if automations.omitted > 0 && current.omitted == 0 {
                hide_core::diagnostic!(json!({
                    "component": "mobile_phone", "kind": "automations.capped",
                    "omitted": automations.omitted,
                    "cap": hide_core::agent_state::phone::MAX_AUTOMATIONS,
                    "budget": hide_core::agent_state::phone::LIST_BUDGET,
                }));
            }
            *current = Arc::new(automations);
            true
        });
    }

    fn publish_usage(&self, usage: PhoneUsage) {
        self.usage.send_if_modified(|current| {
            let moved = **current != usage;
            if moved {
                *current = Arc::new(usage);
            }
            moved
        });
    }

    /// Tells the phones of keys a pane did not take (`KeysLost`), when `rest`
    /// holds a failure they were not told of.
    fn publish_keys_lost(&self, rest: &Value) {
        let Some(lost) = KeysLost::of(rest) else {
            return;
        };
        self.keys_lost.send_if_modified(|current| {
            let fresh = current.as_ref() != Some(&lost);
            if fresh {
                *current = Some(lost);
            }
            fresh
        });
    }

    fn publish_bot_turns(&self, turns: PhoneBotTurns) {
        self.bot_turns.send_if_modified(|current| {
            let moved = **current != turns;
            if moved {
                *current = Arc::new(turns);
            }
            moved
        });
    }

    /// Republishes Hide Bot's bots when they changed, and records when the
    /// rows first go over the frame's budget, not on every change while they
    /// stay over (the count is in the frame).
    fn publish_bots(&self, bots: PhoneBots) {
        self.bots.send_if_modified(|current| {
            if **current == bots {
                return false;
            }
            if bots.omitted > 0 && current.omitted == 0 {
                hide_core::diagnostic!(json!({
                    "component": "mobile_phone", "kind": "bots.capped",
                    "omitted": bots.omitted,
                    "budget": hide_core::agent_state::phone::LIST_BUDGET,
                }));
            }
            *current = Arc::new(bots);
            true
        });
    }

    /// A desktop window turned its notifications on: the follower starts if
    /// it was resting, or seeds the windows' transitions on its next pass.
    pub fn wake_follower(&self) {
        self.wake.notify_one();
    }

    pub fn subscribe_frame(&self) -> watch::Receiver<Arc<Value>> {
        self.frame.subscribe()
    }

    pub fn subscribe_projection(&self) -> watch::Receiver<Arc<Projection>> {
        self.projection.subscribe()
    }

    /// The agent list as it stands now, for a last look before a write.
    pub fn projection_now(&self) -> Arc<Projection> {
        Arc::clone(&self.projection.borrow())
    }

    pub fn subscribe_missions(&self) -> watch::Receiver<Arc<PhoneMissions>> {
        self.missions.subscribe()
    }

    /// The missions a phone may name in a request now.
    pub fn missions(&self) -> Arc<PhoneMissions> {
        Arc::clone(&self.missions.borrow())
    }

    pub fn subscribe_prs(&self) -> watch::Receiver<Arc<PhonePrs>> {
        self.prs.subscribe()
    }

    /// The pull requests a phone may name in a request now.
    pub fn prs(&self) -> Arc<PhonePrs> {
        Arc::clone(&self.prs.borrow())
    }

    pub fn subscribe_automations(&self) -> watch::Receiver<Arc<PhoneAutomations>> {
        self.automations.subscribe()
    }

    /// The automations a phone may name in a request now.
    pub fn automations(&self) -> Arc<PhoneAutomations> {
        Arc::clone(&self.automations.borrow())
    }

    pub fn subscribe_bots(&self) -> watch::Receiver<Arc<PhoneBots>> {
        self.bots.subscribe()
    }

    pub(super) fn subscribe_keys_lost(&self) -> watch::Receiver<Option<KeysLost>> {
        self.keys_lost.subscribe()
    }

    pub fn subscribe_bot_turns(&self) -> watch::Receiver<Arc<PhoneBotTurns>> {
        self.bot_turns.subscribe()
    }

    /// The bots and threads a phone may name in a request now.
    pub fn bots(&self) -> Arc<PhoneBots> {
        Arc::clone(&self.bots.borrow())
    }

    /// This machine's own work, for what it tells the machines that open it.
    pub fn subscribe_own_work(&self) -> watch::Receiver<hide_core::peer_work::OwnWork> {
        self.own_work.subscribe()
    }

    pub fn subscribe_notices(&self) -> watch::Receiver<Arc<PhoneNotices>> {
        self.notices.subscribe()
    }

    pub fn subscribe_usage(&self) -> watch::Receiver<Arc<PhoneUsage>> {
        self.usage.subscribe()
    }

    pub fn pr_file_turn(&self) -> &Arc<tokio::sync::Semaphore> {
        &self.pr_file_turn
    }

    pub fn look_budget(&self) -> &Arc<look_budget::LookBudget> {
        &self.look_budget
    }

    /// Counts a View's `bytes` that left for the relay, and keeps the count
    /// off the caller's thread when it is due.
    fn charge_look(&self, bytes: u64) {
        if self.look_budget.charge(now_ms(), bytes) {
            let budget = Arc::clone(&self.look_budget);
            tokio::task::spawn_blocking(move || budget.save());
        }
    }

    pub fn subscribe_catalog(&self) -> watch::Receiver<Arc<start::Catalog>> {
        self.catalog.subscribe()
    }

    pub(super) fn subscribe_notice_moves(&self) -> watch::Receiver<()> {
        self.notice_moves.subscribe()
    }

    pub(super) fn phone_notice_state(&self, phone_id: &str) -> Option<Value> {
        let inner = self.lock();
        if !inner
            .phones
            .get(phone_id)
            .is_some_and(|phone| phone.opens().notice_state)
        {
            return None;
        }
        let tags = inner
            .notices
            .tags_for(&Recipient::Phone(phone_id.to_owned()));
        let state =
            crate::notifier::notice_state(tags, hide_core::agent_state::phone::FRAME_LIMIT - 32);
        Some(json!({"type": "notice_state", "tags": state.tags, "complete": state.complete}))
    }

    pub fn subscribe_meta(&self) -> watch::Receiver<PhoneMeta> {
        self.meta.subscribe()
    }

    pub fn vapid_public_key(&self) -> Option<String> {
        self.vapid.as_ref().map(push::Vapid::public_key)
    }

    /// Rebuilds the renderer frame and the phones' meta from current state.
    /// Both are sent under the lock, so two publishes racing each other
    /// never leave the older state as the last one sent.
    fn publish(&self) {
        let inner = self.lock();
        self.frame.send_replace(Arc::new(self.frame_value(&inner)));
        let push_mode = inner.settings.push_mode;
        let live_phones = {
            let live = self.live();
            live.values()
                .map(|phone| phone.phone_id.clone())
                .collect::<HashSet<_>>()
                .len()
        };
        self.meta.send_if_modified(|meta| {
            let next = PhoneMeta {
                push_mode,
                live_phones,
                machines: inner.machines.clone(),
            };
            if *meta == next {
                false
            } else {
                *meta = next;
                true
            }
        });
    }

    fn frame_value(&self, inner: &Inner) -> Value {
        let code = (inner.relay_state == relay::State::Connected)
            .then(|| inner.phones.code())
            .flatten()
            .filter(|(_, expiry)| now_ms() < *expiry);
        let qr = code.and_then(|(code, _)| {
            inner.relay_keys.as_ref().and_then(|keys| {
                keys.qr(code, self.config.host_name.as_deref().unwrap_or("Hide"))
                    .ok()
            })
        });
        // A phone with two live sockets (one replacing the other) shows the
        // road of its newest.
        let mut live: HashMap<String, (u64, Road)> = HashMap::new();
        for phone in self.live().values() {
            let newest = live
                .get(&phone.phone_id)
                .is_none_or(|(since, _)| *since <= phone.since);
            if newest {
                live.insert(phone.phone_id.clone(), (phone.since, phone.road));
            }
        }
        let row = |phone: &PhoneRecord, rescan: bool| {
            let road = live.get(&phone.id).map(|(_, road)| road.as_str());
            json!({
                "id": phone.id,
                "name": phone.shown_name(),
                // The name it was paired under, once the operator chose
                // another, which a rename's empty field takes it back to.
                "own_name": phone.chosen_name.as_ref().map(|_| phone.name.as_str()),
                "last_seen_ms": phone.last_seen_ms,
                "connected": road.is_some(),
                // The road its session came by while it is connected
                // (mission-127): `direct` or `relay`, none while it is not.
                "road": road,
                // Paired the old Tailscale way: it connects no more until it
                // scans the QR again (`Phones::rescan`).
                "rescan": rescan,
                "notifications": match (phone.notifications, phone.reachable()) {
                    (_, true) => "on",
                    (Notifications::Off, false) => "off",
                    _ => "unasked",
                },
                "revoke_at_ms": phone.last_seen_ms + phones::INACTIVE_REVOKE_MS,
            })
        };
        let phones: Vec<Value> = inner
            .phones
            .current()
            .map(|phone| row(phone, false))
            .chain(inner.phones.rescan().map(|phone| row(phone, true)))
            .collect();
        json!({
            "relay": inner.relay_state.value(),
            "url": hide_relay_protocol::qr::APP_URL,
            "qr": qr,
            "code_expires_at_ms": code.map(|(_, expires)| expires),
            "phones": phones,
            "max_phones": phones::MAX_PHONES,
            "push_mode": inner.settings.push_mode.as_str(),
            "now_ms": now_ms(),
        })
    }

    /// Reads the direct door again now (`direct.rs`), one pass at a time.
    pub async fn reconcile(&self) {
        self.pass(true).await;
    }

    /// A change of what the roads need asks for a pass: the resident loop
    /// runs one on its next tick unless a pass that read that change already
    /// ran.
    fn owe_pass(&self) {
        self.lock().reconcile_owed.owe();
    }

    async fn reconcile_if_owed(&self) {
        self.pass(false).await;
    }

    /// Ends the phones' sessions and the relay link, and removes hide's
    /// serve entry as the daemon stops (a graceful exit); a crash leaves it to
    /// the next start's pass.
    pub async fn shutdown(&self) {
        self.stopping.send_replace(true);
        self.close_phones("stopping");
        self.close_all_bots();
        let resident = self
            .resident_task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(task) = resident {
            let _ = task.await;
        }
        let relay_task = self
            .relay_task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(task) = relay_task {
            let _ = task.await;
        }
        self.touch_live();
        self.look_budget.save();
        self.close_door().await;
    }

    /// A phone on a live connection is being seen now: its last-seen time
    /// moves, so a phone connected for a week is not revoked at the next start.
    fn touch_live(&self) {
        let live: HashSet<String> = self
            .live()
            .values()
            .map(|phone| phone.phone_id.clone())
            .collect();
        let mut inner = self.lock();
        for phone_id in &live {
            inner.phones.touch(phone_id, now_ms());
        }
    }

    /// Sends the owed notices, and reads the direct door again once a minute
    /// while it is wanted (Tailscale may come up after hided, or its entry be
    /// removed by hand) or a removal of hide's entry is still owed.
    async fn observe_loop(self: Arc<Self>) {
        let mut stopping = self.stopping.subscribe();
        let mut since_background = Duration::ZERO;
        let mut since_delivery = BACKGROUND_INTERVAL;
        let mut pending_delivery: Option<tokio::task::JoinHandle<()>> = None;
        let mut pending_paired: Option<tokio::task::JoinHandle<()>> = None;
        let mut pending_pass: Option<tokio::task::JoinHandle<()>> = None;
        loop {
            // `wait_for` reads the flag as it is now, so a stop that came
            // before this loop first ran ends it too, and `shutdown` never
            // waits on a loop that missed it.
            tokio::select! {
                _ = tokio::time::sleep(OBSERVE_INTERVAL) => {}
                _ = stopping.wait_for(|stopping| *stopping) => break,
            }
            if pending_paired
                .as_ref()
                .is_some_and(tokio::task::JoinHandle::is_finished)
            {
                pending_paired = None;
            }
            if pending_paired.is_none() {
                let owed: Vec<PhoneRecord> = self.lock().paired_notices.drain(..).collect();
                if !owed.is_empty() {
                    let mobile = Arc::clone(&self);
                    // One batch at a time, joined below before this owner ends.
                    pending_paired = Some(tokio::task::spawn_blocking(move || {
                        mobile.tell_paired(&owed);
                    }));
                }
            }
            if pending_delivery
                .as_ref()
                .is_some_and(tokio::task::JoinHandle::is_finished)
                && let Some(pending) = pending_delivery.take()
            {
                let _ = pending.await;
            }
            since_background += OBSERVE_INTERVAL;
            since_delivery += OBSERVE_INTERVAL;
            if since_delivery >= BACKGROUND_INTERVAL {
                since_delivery = Duration::ZERO;
                if pending_delivery.is_none() {
                    let mobile = Arc::clone(&self);
                    // This resident owner retains one pass until it finishes.
                    // A slow Push never delays the existing settings checks.
                    // No timer/queue joins pane input or agent refresh.
                    pending_delivery = Some(tokio::task::spawn_blocking(move || {
                        mobile.claim_observer_warnings()
                    }));
                }
            }
            self.expire_pairing();
            self.config
                .attachments
                .expire_left(std::time::Instant::now());
            if pending_pass
                .as_ref()
                .is_some_and(tokio::task::JoinHandle::is_finished)
                && let Some(pending) = pending_pass.take()
            {
                let _ = pending.await;
            }
            if pending_pass.is_none() {
                let (background, owed, interval) = {
                    let inner = self.lock();
                    (
                        inner.phone_roads_wanted(self.config.network)
                            || inner.settings.serve.is_some(),
                        inner.reconcile_owed.owed(),
                        direct::door_interval(inner.door_failures),
                    )
                };
                // The clock that asks Tailscale again, slower after passes
                // that could not open the door; a change of what the roads
                // need is read within a tick.
                let forced = background && since_background >= interval;
                if forced {
                    since_background = Duration::ZERO;
                }
                if forced || owed {
                    let mobile = Arc::clone(&self);
                    // One pass at a time, off this loop: a pass that waits on
                    // Tailscale (its own check of the door takes up to 30 s)
                    // never holds the notices and the delivery pass behind it.
                    // Joined below before this owner ends.
                    pending_pass = Some(tokio::spawn(async move { mobile.pass(forced).await }));
                }
            }
        }
        for pending in [pending_delivery, pending_paired, pending_pass]
            .into_iter()
            .flatten()
        {
            // The stop flag prevents another channel call, and this owner
            // joins the one already started before releasing its resources.
            let _ = pending.await;
        }
    }

    /// Claims the observer warnings nobody read within the hour: the claim
    /// puts each watched row in the operator's turn
    /// (`agent_state::escalation`), and that line is its only notice.
    fn claim_observer_warnings(&self) {
        if *self.stopping.borrow() {
            return;
        }
        match self
            .config
            .core
            .prepare_delivery_human()
            .and_then(|prepared| prepared.run(Duration::from_secs(5)))
        {
            Ok(claimed) if !claimed.is_empty() => hide_core::diagnostic!(json!({
                "component": "delivery", "kind": "human.claimed", "watches": claimed.len(),
            })),
            Ok(_) => {}
            Err(code) => hide_core::diagnostic!(
                json!({"component":"delivery","kind":"human.claim_failed","code":code})
            ),
        }
    }

    /// `Ok` when a phone got the notice. `Err` is why none did: a reason
    /// `push::notice_route` found before sending, `send_failed` or
    /// `subscription_gone` after trying, or `stopping`.
    fn push_payload(
        &self,
        notice: &push::Notice,
        clear: &BTreeSet<AgentKey>,
    ) -> Result<Value, &'static str> {
        let mut payload = push::payload(notice, clear);
        // One lock and one clone on the path every notice takes: the pair is made when the roads
        // come to be wanted (`prepare_relay_keys`), and this reads what that left. A delivery that
        // still finds none makes it before the first notice needs its room.
        let prepared = self.lock().relay_keys.clone();
        let keys = match prepared {
            Some(keys) => keys,
            None => self.relay_keys().map_err(|()| "relay_key_unavailable")?,
        };
        payload["room"] = json!(keys.room());
        Ok(payload)
    }

    /// Every phone a notice can reach, but `except`.
    fn routes(inner: &Inner, except: Option<&str>) -> Vec<(String, Route)> {
        inner
            .phones
            .current()
            .filter(|phone| Some(phone.id.as_str()) != except)
            .filter_map(|phone| Route::of(phone).map(|route| (phone.id.clone(), route)))
            .take(phones::MAX_PHONES)
            .collect()
    }

    /// The contact a Web Push request names (RFC 8292's `sub`).
    fn push_subject(inner: &Inner) -> String {
        inner
            .settings
            .serve
            .as_ref()
            .map(|serve| format!("https://{}", serve.dns_name))
            .unwrap_or_else(|| "mailto:hide@localhost".into())
    }

    /// Tells each owed new phone (D-70): to the connected computers that may
    /// open this one, then to the phones already paired. Blocking: it sends
    /// the phones' pushes.
    fn tell_paired(&self, owed: &[PhoneRecord]) {
        for phone in owed {
            self.config.desktop.phone_paired(&phone.name);
            self.push_phone_paired(phone);
        }
    }

    /// A new phone paired: each phone already paired hears it once, whether
    /// or not the computer is in use, so a pairing the operator did not make
    /// is seen (PRD device-connect-iroh D-70). The notice names this computer
    /// and the new phone, and opens this computer's list.
    fn push_phone_paired(&self, phone: &PhoneRecord) {
        if *self.stopping.borrow() {
            return;
        }
        let title = self.mac_name().unwrap_or_else(|| "Hide".to_owned());
        let (targets, subject) = {
            let inner = self.lock();
            (
                Self::routes(&inner, Some(&phone.id)),
                Self::push_subject(&inner),
            )
        };
        if targets.is_empty() {
            return;
        }
        let notice = push::Notice {
            key: AgentKey {
                device_id: String::new(),
                pane_id: String::new(),
            },
            kind: push::LineKind::Agent,
            count: 1,
            title,
            status_code: None,
            detail: Some(phone.name.clone()),
            subject: None,
            state: push::NoticeState::PhonePaired,
            place: String::new(),
        };
        let sent = self
            .push_payload(&notice, &BTreeSet::new())
            .and_then(|payload| self.send_notice(targets, &subject, &payload));
        if let Err(reason) = sent {
            hide_core::diagnostic!(json!({
                "component": "mobile_pairing", "kind": "phone.paired_notice_failed",
                "phone_id": phone.id, "reason": reason,
            }));
        }
    }

    /// Owes the phones already paired the notice of `phone` (D-70), for
    /// `observe_loop` to send; at the cap the oldest owed one is dropped and
    /// the log says which.
    fn owe_paired_notice(&self, phone: PhoneRecord) {
        let mut inner = self.lock();
        if inner.paired_notices.len() >= phones::MAX_PHONES
            && let Some(dropped) = inner.paired_notices.pop_front()
        {
            hide_core::diagnostic!(json!({
                "component": "mobile_pairing", "kind": "phone.paired_notice_dropped", "phone_id": dropped.id,
            }));
        }
        inner.paired_notices.push_back(phone);
    }

    /// Sends one notice to `targets`: `Ok` when a phone got it, else why
    /// none did (`send_failed`, `subscription_gone` or `stopping`).
    fn send_notice(
        &self,
        targets: Vec<(String, Route)>,
        subject: &str,
        payload: &Value,
    ) -> Result<(), &'static str> {
        let (mut delivered, mut failed) = (false, false);
        for (phone_id, route) in targets {
            if *self.stopping.borrow() {
                return Err("stopping");
            }
            let subscription = match route {
                Route::Web(subscription) => subscription,
                Route::App => {
                    match self.push_to_app(&phone_id, payload) {
                        Ok(()) => delivered = true,
                        Err("token_gone") => {}
                        Err(_) => failed = true,
                    }
                    continue;
                }
            };
            let Some(vapid) = self.vapid.as_ref() else {
                failed = true;
                continue;
            };
            match self.send_web(&phone_id, vapid, subject, &subscription, payload) {
                push::SendOutcome::Delivered => delivered = true,
                push::SendOutcome::Gone(_) => {
                    self.lock()
                        .phones
                        .drop_subscription(&phone_id, &subscription.endpoint);
                    self.publish();
                }
                push::SendOutcome::Failed(_) => failed = true,
            }
        }
        match (delivered, failed) {
            (true, _) => Ok(()),
            (false, true) => Err("send_failed"),
            (false, false) => Err("subscription_gone"),
        }
    }

    async fn sweep_loop(self: Arc<Self>) {
        let mut stopping = self.stopping.subscribe();
        loop {
            tokio::select! {
                _ = tokio::time::sleep(SWEEP_INTERVAL) => {}
                _ = stopping.wait_for(|stopping| *stopping) => return,
            }
            self.sweep();
        }
    }

    /// Revokes every phone unseen for seven days (PRD D-04).
    fn sweep(&self) {
        self.touch_live();
        let connected: Vec<String> = self
            .live()
            .values()
            .map(|phone| phone.phone_id.clone())
            .collect();
        let (revoked, waited) = {
            let mut inner = self.lock();
            let revoked = inner.phones.sweep(now_ms(), &connected);
            (revoked, inner.phones.drop_late_goodbyes(now_ms()))
        };
        for phone in &revoked {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phone.revoked", "phone_id": phone.id,
                "reason": "inactive_7_days", "had_subscription": phone.reachable(),
            }));
        }
        if !revoked.is_empty() || waited {
            self.roads_changed();
            self.publish();
        }
    }

    /// Handles one `mobile_*` event from a renderer.
    pub fn handle_event(self: &Arc<Self>, connection: u64, event: &Value) -> Result<(), String> {
        let kind = event.get("kind").and_then(Value::as_str).unwrap_or("");
        let payload = event.get("payload").cloned().unwrap_or(Value::Null);
        match kind {
            "mobile_retry" => {
                if self.lock().relay_state != relay::State::Connected {
                    self.relay_changed();
                }
            }
            "mobile_observe" => {
                let observing = payload
                    .get("observing")
                    .and_then(Value::as_bool)
                    .ok_or("mobile_observe.observing must be a boolean")?;
                let ended = {
                    let mut inner = self.lock();
                    if observing {
                        // Opening Settings › Devices issues no code and voids
                        // none (B58); only `mobile_show_code` does.
                        inner.observers.insert(connection);
                        false
                    } else {
                        inner.observers.remove(&connection);
                        // The last Mobile page closing takes the QR with it.
                        inner.observers.is_empty() && inner.end_pairing()
                    }
                };
                if ended {
                    self.roads_changed();
                }
                self.publish();
            }
            "mobile_show_code" => {
                self.show_code();
            }
            "mobile_hide_code" => {
                if self.lock().end_pairing() {
                    self.roads_changed();
                }
                self.publish();
            }
            "mobile_revoke" => {
                let id = payload
                    .get("phone_id")
                    .and_then(Value::as_str)
                    .ok_or("mobile_revoke.phone_id must be a string")?;
                self.revoke(id, "revoked_in_settings");
            }
            "mobile_rename" => {
                let id = payload
                    .get("phone_id")
                    .and_then(Value::as_str)
                    .ok_or("mobile_rename.phone_id must be a string")?;
                let name = payload
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or("mobile_rename.name must be a string")?;
                self.rename(id, name).map_err(str::to_owned)?;
            }
            "mobile_push_mode" => {
                let mode = payload
                    .get("mode")
                    .and_then(Value::as_str)
                    .and_then(PushMode::parse)
                    .ok_or("mobile_push_mode.mode must be app_closed or always")?;
                {
                    let mut inner = self.lock();
                    inner.settings.push_mode = mode;
                    self.save_settings(&inner);
                }
                self.publish();
                self.wake.notify_one();
            }
            other => return Err(format!("unknown mobile event {other}")),
        }
        Ok(())
    }

    /// The QR window (or `hide phone pair`) wants a code: the roads come up
    /// for it, and a fresh code, which voids any earlier one, is made now
    /// while the relay is connected, or as soon as it connects.
    pub(super) fn show_code(&self) {
        let started = {
            let mut inner = self.lock();
            let started = inner.pairing.is_none();
            let now = now_ms();
            inner.pairing = Some(now + phones::CODE_TTL_MS);
            if inner.relay_state == relay::State::Connected {
                let (_, expires) = inner.phones.new_code(now);
                inner.pairing = Some(expires);
            } else {
                inner.phones.clear_code();
            }
            started
        };
        if started {
            self.roads_changed();
        }
        self.publish();
    }

    /// A pairing whose code ran out ends, with the roads it kept up.
    fn expire_pairing(&self) {
        let ended = {
            let mut inner = self.lock();
            let over = inner.pairing.is_some_and(|until| now_ms() >= until);
            over && inner.end_pairing()
        };
        if ended {
            self.roads_changed();
            self.publish();
        }
    }

    /// A renderer connection closed: it no longer watches Settings › Devices.
    pub fn release(&self, connection: u64) {
        let (removed, ended) = {
            let mut inner = self.lock();
            let removed = inner.observers.remove(&connection);
            let ended = removed && inner.observers.is_empty() && inner.end_pairing();
            (removed, ended)
        };
        if ended {
            self.roads_changed();
        }
        if removed {
            self.publish();
        }
    }

    /// Gives a phone the name this computer's operator chose; an empty
    /// `name` takes it back to the one it was paired under. The name is
    /// saved before any list shows it, and one that cannot be saved is
    /// refused with the list as it was.
    pub fn rename(&self, phone_id: &str, name: &str) -> Result<(), &'static str> {
        let chosen = match name.trim() {
            "" => None,
            _ => Some(hide_core::device_command::device_name(name).ok_or("phone_name_invalid")?),
        };
        let renamed = self.lock().phones.rename(phone_id, chosen);
        match renamed {
            Ok(true) => {
                self.publish();
                Ok(())
            }
            Ok(false) => Err("phone_unknown"),
            Err(error) => {
                hide_core::diagnostic!(json!({
                    "component": "mobile_phone", "kind": "phone.rename_failed", "phone_id": phone_id,
                    "message": error.to_string(),
                }));
                Err("phone_rename_failed")
            }
        }
    }

    /// Revokes a phone: its credential and push subscription go in one
    /// write and its live connections close. A second revoke is a no-op.
    pub fn revoke(&self, phone_id: &str, reason: &str) {
        let removed = {
            let mut inner = self.lock();
            inner.inputs.remove(phone_id);
            inner.held.remove(phone_id);
            let removed = inner.phones.revoke(phone_id, now_ms());
            if removed.is_some() {
                inner
                    .notices
                    .forget_recipient(&Recipient::Phone(phone_id.to_owned()));
            }
            removed
        };
        if let Some(phone) = removed {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phone.revoked", "phone_id": phone.id,
                "reason": reason, "had_subscription": phone.reachable(),
            }));
            for live in self
                .live()
                .values()
                .filter(|live| live.phone_id == phone_id)
            {
                live.end("revoked");
            }
            self.roads_changed();
        }
        self.publish();
        self.wake.notify_one();
    }

    fn close_phones(&self, reason: &'static str) {
        let live = self.live();
        if !live.is_empty() {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phones.closed", "reason": reason, "count": live.len(),
            }));
        }
        for phone in live.values() {
            phone.end(reason);
        }
    }

    /// Pairs a phone with the live code (the phone's `pair` handshake), on
    /// whichever road it came by. A code exists only while the QR window
    /// wants one and the relay is connected.
    pub fn pair(
        self: &Arc<Self>,
        code: &str,
        user_agent: &str,
    ) -> Result<(PhoneRecord, String), PairRefusal> {
        let result = {
            let mut inner = self.lock();
            let spent = inner.phones.code().map(|(code, _)| command::code_id(code));
            let result = inner.phones.pair(code, user_agent, now_ms());
            if let (Ok((phone, _)), Some(spent)) = (&result, spent) {
                inner.paired_code = Some((spent, phone.name.clone()));
                // The code is spent and the phone keeps the roads up; the
                // next phone needs `mobile_show_code`.
                inner.pairing = None;
            }
            result
        };
        match &result {
            Ok((phone, _)) => {
                hide_core::diagnostic!(json!({
                    "component": "mobile_pairing", "kind": "phone.paired", "phone_id": phone.id, "name": phone.name,
                }));
                self.config
                    .core
                    .capture_product_event(hide_core::product_analytics::Event::PhonePaired);
                self.roads_changed();
                self.owe_paired_notice(phone.clone());
            }
            Err(refusal) => hide_core::diagnostic!(json!({
                "component": "mobile_pairing", "kind": "pairing.refused", "reason": refusal.reason(),
            })),
        }
        self.publish();
        self.wake.notify_one();
        result
    }

    /// The phone a credential belongs to; `revoked` for a credential no
    /// current phone holds, which is what a revoked phone's credential is.
    pub fn authenticate(&self, credential: &str) -> Result<PhoneRecord, &'static str> {
        let mut inner = self.lock();
        let phone = inner
            .phones
            .authenticate(credential)
            .cloned()
            .ok_or("revoked")?;
        // The seven-day rule holds at the door too, not only at the hourly
        // sweep, whose timer does not run while the Mac sleeps.
        if phones::lapsed(&phone, now_ms()) {
            drop(inner);
            self.revoke(&phone.id, "inactive_7_days");
            return Err("revoked");
        }
        inner.phones.touch(&phone.id, now_ms());
        Ok(phone)
    }

    /// Why a registered connection must close at once: the phone was revoked
    /// or Mobile switched off between its handshake and its registration.
    /// The core's input gate, which admits one write to a pane's terminal
    /// and refuses it while the pane's agent is ending, asleep or waking.
    pub fn input_gate(&self) -> &Arc<hide_core::input_gate::PaneInputGate> {
        &self.config.input_gate
    }

    pub fn still_admitted(&self, phone_id: &str) -> Result<(), &'static str> {
        let inner = self.lock();
        if inner.phones.current().any(|phone| phone.id == phone_id) {
            Ok(())
        } else {
            Err("revoked")
        }
    }

    /// A phone that dialed with `credential` said it read its refusal
    /// (`phone::refuse`). The relay link may have waited for that alone, and
    /// ends once this connection closes (`relay::serve_link`).
    pub(super) fn credential_heard_goodbye(&self, credential: &str) {
        let heard = self.lock().phones.credential_heard_goodbye(credential);
        self.goodbye_heard(heard);
    }

    /// The same of a phone revoked while it was connected.
    pub(super) fn phone_heard_goodbye(&self, phone_id: &str) {
        let heard = self.lock().phones.heard_goodbye(phone_id);
        self.goodbye_heard(heard);
    }

    fn goodbye_heard(&self, heard: bool) {
        if heard {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phone.revoke_heard",
            }));
            self.roads_changed();
        }
    }

    pub fn phone(&self, id: &str) -> Option<PhoneRecord> {
        self.lock().phones.get(id).cloned()
    }

    fn register(
        &self,
        connection: u64,
        phone_id: &str,
        road: Road,
        ended: phone::Ended,
    ) -> Arc<Notify> {
        let close = Arc::new(Notify::new());
        {
            let mut live = self.live();
            // One phone holds at most two sockets: a phone that reconnects
            // while its old socket is still half-open closes the oldest, so
            // flapping never crowds the desktop out of MAX_CLIENTS.
            let mut own: Vec<(u64, u64)> = live
                .iter()
                .filter(|(_, phone)| phone.phone_id == phone_id)
                .map(|(connection, phone)| (phone.since, *connection))
                .collect();
            own.sort_unstable();
            while own.len() >= CONNECTIONS_PER_PHONE {
                let (_, oldest) = own.remove(0);
                if let Some(phone) = live.get(&oldest) {
                    phone.end("replaced");
                }
            }
            live.insert(
                connection,
                LivePhone {
                    phone_id: phone_id.to_owned(),
                    road,
                    viewing: None,
                    thread: None,
                    usage: false,
                    close: Arc::clone(&close),
                    ended,
                    since: now_ms(),
                },
            );
        }
        hide_core::diagnostic!(json!({
            "component": "mobile_phone", "kind": "phone.connected", "phone_id": phone_id,
            "road": road.as_str(),
        }));
        self.publish();
        self.wake.notify_one();
        close
    }

    pub fn unregister(&self, connection: u64) {
        self.set_start_sheet(connection, false);
        // The files a phone uploaded that no reply committed go with its
        // connection, as a desktop window's do.
        let cut = self.config.attachments.release(connection);
        let removed = self.live().remove(&connection);
        if removed
            .as_ref()
            .is_some_and(|phone| phone.viewing.is_some() || phone.thread.is_some() || phone.usage)
        {
            self.announce_viewing();
        }
        if let Some(phone) = removed {
            self.lock().phones.touch(&phone.phone_id, now_ms());
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phone.disconnected", "phone_id": phone.phone_id,
                "road": phone.road.as_str(), "reason": phone.ended.reason(), "uploads_unfinished": cut,
            }));
        }
        self.publish();
    }

    /// This connection's start sheet opened or closed: while any surface
    /// shows one, the core reads the provider catalog.
    pub fn set_start_sheet(&self, connection: u64, open: bool) {
        self.config.start_demand.set(connection, open, |aggregate| {
            crate::server::dispatch_observation(
                &self.config.core,
                crate::server::Demand::Start,
                connection,
                aggregate,
            )
        });
    }

    /// One `start_agent` frame: refused before anything is dispatched when
    /// the phone is no longer admitted, else started through the core and
    /// answered once the core says how it went (PRD D-24, D-25). Its files
    /// are committed as the start leaves for the core, so a repeat of its id
    /// commits none, and a start refused here leaves them for the next one.
    pub async fn start_agent(
        self: &Arc<Self>,
        connection: u64,
        phone_id: &str,
        message: &Value,
    ) -> Value {
        let refused = |reason: &str| json!({"type": "start_result", "request_id": message.get("request_id"), "ok": false, "reason": reason});
        let Some(request_id) = message
            .get("request_id")
            .and_then(Value::as_str)
            .filter(|id| start::request_id_valid(id))
        else {
            return json!({"type": "start_result", "ok": false, "reason": "invalid_request"});
        };
        if let Err(reason) = self.still_admitted(phone_id) {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "start.refused", "phone_id": phone_id, "reason": reason,
            }));
            return refused(reason);
        }
        let text = |field: &str| message.get(field).and_then(Value::as_str);
        let (Some(prompt), Some(target), Some(kind)) = (text("text"), text("target"), text("kind"))
        else {
            return refused("invalid_request");
        };
        let (Ok(model), Ok(effort)) = (
            start::chosen(message, "model"),
            start::chosen(message, "effort"),
        ) else {
            return refused("invalid_request");
        };
        let stages = match phone::stages_of(message) {
            Ok(stages) => stages,
            Err(reason) => return refused(reason),
        };
        let catalog = Arc::clone(&self.catalog.borrow());
        let mobile = Arc::clone(self);
        let named = stages.clone();
        let answer = self
            .starts
            .start(
                phone_id,
                start::Request {
                    request_id,
                    text: prompt,
                    target,
                    kind,
                    model,
                    effort,
                    stages: &stages,
                },
                &catalog,
                self.answers.subscribe(),
                start::ANSWER_LIMIT,
                move |mut event| {
                    let start = &event["payload"];
                    let words = phone::attached_words(
                        &mobile,
                        connection,
                        start["device_id"]
                            .as_str()
                            .unwrap_or(mobile.node().as_str()),
                        start["prompt"].as_str().unwrap_or_default(),
                        &named,
                    )?;
                    event["payload"]["prompt"] = json!(words);
                    mobile.dispatch_start(&event)
                },
            )
            .await;
        // Files sent from the phone, counted as a reply's are.
        if answer["ok"] == true && !stages.is_empty() {
            self.config
                .core
                .note_feature_used(hide_core::product_analytics::Feature::PhoneAttachments);
        }
        answer
    }

    /// One `delegate_pr` frame (PRD mobile-companion-ui D-13, B44): the
    /// desktop PR card's hand-over for a listed pull request that a checkout
    /// holds, started through the same claim and answered the same way as a
    /// start from the sheet.
    pub async fn delegate_pr(self: &Arc<Self>, phone_id: &str, message: &Value) -> Value {
        let Some(request_id) = message
            .get("request_id")
            .and_then(Value::as_str)
            .filter(|id| start::request_id_valid(id))
        else {
            return json!({"type": "start_result", "ok": false, "reason": "invalid_request"});
        };
        if let Err(reason) = self.still_admitted(phone_id) {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "start.refused", "phone_id": phone_id, "reason": reason,
            }));
            return json!({"type": "start_result", "request_id": request_id, "ok": false, "reason": reason});
        }
        let event = prs::delegate(message, &self.prs(), request_id);
        if let Err(reason) = &event {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "scope.refused", "phone_id": phone_id,
                "request": format!("delegate_pr:{reason}"),
            }));
        }
        let mobile = Arc::clone(self);
        self.starts
            .start_event(
                phone_id,
                request_id,
                event,
                self.answers.subscribe(),
                start::ANSWER_LIMIT,
                move |event| mobile.dispatch_start(&event),
            )
            .await
    }

    /// Hands a start's event to the core. Blocks on its owner thread.
    fn dispatch_start(&self, event: &Value) -> Result<(), &'static str> {
        self.config
            .core
            .dispatch(event.to_string().into_bytes())
            .map_err(|message| {
                hide_core::diagnostic!(json!({
                    "component": "mobile_phone", "kind": "start.core_unavailable", "message": message,
                }));
                "unavailable"
            })
    }

    /// The agent this connection has open, or none. An agent a phone has
    /// open is read on both surfaces, as the desktop's focus on its pane
    /// reads it, for as long as it stays open (`announce_viewing`).
    pub fn set_viewing(&self, connection: u64, viewing: Option<AgentKey>) {
        if let Some(phone) = self.live().get_mut(&connection) {
            phone.viewing = viewing;
        }
        self.announce_viewing();
    }

    /// The phone on this connection is being refused: it looks at nothing any
    /// more, though its socket stays until it read why.
    pub(super) fn stop_viewing(&self, connection: u64) {
        if let Some(phone) = self.live().get_mut(&connection) {
            phone.viewing = None;
            phone.thread = None;
            phone.usage = false;
        }
        self.announce_viewing();
    }

    /// The Hide Bot thread this connection has open, or none, read on every
    /// surface for as long as it stays open, as an agent is.
    pub fn set_viewing_thread(&self, connection: u64, thread: Option<u64>) {
        if let Some(phone) = self.live().get_mut(&connection) {
            phone.thread = thread;
        }
        self.announce_viewing();
    }

    /// This connection's phone shows the agents' usage, so the core reads it
    /// while the phone is connected, window or no window.
    pub fn set_shows_usage(&self, connection: u64) {
        if let Some(phone) = self.live().get_mut(&connection) {
            phone.usage = true;
        }
        self.announce_viewing();
    }

    /// Tells the core every agent and Hide Bot thread the phones have open
    /// now, and whether one shows the usage, when that changed (`phone_viewing`). The list is read and sent under
    /// `viewing_announced`, so whichever change is told last tells the
    /// latest list; a list the core did not take is told again with the
    /// next change.
    fn announce_viewing(&self) {
        let mut announced = self
            .viewing_announced
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let viewing = {
            let live = self.live();
            let panes = live
                .values()
                .filter_map(|phone| phone.viewing.as_ref())
                .map(|key| key.pane_id.clone())
                .collect::<BTreeSet<_>>();
            let threads = live
                .values()
                .filter_map(|phone| phone.thread)
                .collect::<BTreeSet<_>>();
            Viewing {
                panes,
                threads,
                usage: live.values().any(|phone| phone.usage),
            }
        };
        if *announced == viewing {
            return;
        }
        let event = json!({
            "schema_version": hide_core::SCHEMA_VERSION, "kind": "phone_viewing",
            "payload": {
                "pane_ids": viewing.panes, "threads": viewing.threads, "usage": viewing.usage,
            },
        });
        match self.config.core.dispatch(event.to_string().into_bytes()) {
            Ok(()) => *announced = viewing,
            Err(error) => hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phone.viewing_unrecorded",
                "message": error,
            })),
        }
    }

    #[cfg(test)]
    fn usage_announced(&self) -> bool {
        self.viewing_announced.lock().unwrap().usage
    }

    #[cfg(test)]
    fn threads_announced(&self) -> BTreeSet<u64> {
        self.viewing_announced.lock().unwrap().threads.clone()
    }

    #[cfg(test)]
    fn viewing_announced(&self) -> BTreeSet<String> {
        self.viewing_announced.lock().unwrap().panes.clone()
    }

    /// Whether any phone has this root agent's detail open (no push then).
    fn viewed(&self, root: &AgentKey, projection: &Projection) -> bool {
        self.live()
            .values()
            .filter_map(|phone| phone.viewing.as_ref())
            .any(|viewing| {
                viewing == root
                    || projection
                        .find(viewing)
                        .is_some_and(|agent| &agent.root_key() == root)
            })
    }

    /// Where a request id stands, when this phone has sent it before; nothing is claimed. A repeat is answered from
    /// this before anything else about the request is judged, because what the first write changed (the agent left
    /// its question, its pane may have closed) must not turn the answer to the same intent into a refusal.
    pub fn claimed_input(&self, phone_id: &str, request_id: &str) -> Option<InputState> {
        self.lock()
            .inputs
            .get(phone_id)?
            .seen
            .iter()
            .find(|(id, _)| id == request_id)
            .map(|(_, state)| *state)
    }

    /// Claims an input request id before it is written, in one step, so a
    /// repeat on this or another socket of the phone never writes it twice.
    pub fn reserve_input(&self, phone_id: &str, request_id: &str) -> Reservation {
        let mut inner = self.lock();
        let inputs = inner.inputs.entry(phone_id.to_owned()).or_default();
        if let Some((_, state)) = inputs.seen.iter().find(|(id, _)| id == request_id) {
            return Reservation::Seen(*state);
        }
        if inputs.seen.len() >= REMEMBERED_INPUTS {
            inputs.seen.pop_front();
        }
        inputs.claimed += 1;
        inputs
            .seen
            .push_back((request_id.to_owned(), InputState::InFlight));
        Reservation::Write
    }

    /// The name of what is remembered of `phone_id`'s input request ids, said
    /// in its hello (`inputs`): while it is the same, every id claimed since
    /// it was said is still remembered, so an id unknown here was never
    /// written. It changes with the process, which forgets them all, and once
    /// in `REMEMBERED_INPUTS` claims, before an id claimed under it is let go.
    pub fn input_memory(&self, phone_id: &str) -> Option<String> {
        let claimed = self
            .lock()
            .inputs
            .get(phone_id)
            .map_or(0, |inputs| inputs.claimed);
        let memory = self.input_memory.as_ref()?;
        Some(format!("{memory}.{}", claimed / REMEMBERED_INPUTS))
    }

    /// Settles a reserved id; `None` forgets it (nothing was written, so the
    /// phone may send it again).
    pub fn settle_input(&self, phone_id: &str, request_id: &str, state: Option<InputState>) {
        let mut inner = self.lock();
        let Some(Inputs { seen, .. }) = inner.inputs.get_mut(phone_id) else {
            return;
        };
        match state {
            Some(state) => {
                if let Some(entry) = seen.iter_mut().find(|(id, _)| id == request_id) {
                    let accepted = state == InputState::Written && entry.1 != InputState::Written;
                    entry.1 = state;
                    if accepted {
                        self.config.desktop.phone_input(std::time::Instant::now());
                    }
                }
            }
            None => seen.retain(|(id, _)| id != request_id),
        }
    }

    pub fn set_subscription(&self, phone_id: &str, push: PushSubscription, opens: Opens) -> bool {
        if !push::subscription_valid(&push) {
            hide_core::diagnostic!(json!({
                "component": "mobile_push", "kind": "subscription.refused", "phone_id": phone_id,
            }));
            return false;
        }
        let changed = self
            .lock()
            .phones
            .set_registration(phone_id, phones::Way::Web(push), opens);
        if changed {
            self.notice_moves.send_replace(());
            hide_core::diagnostic!(json!({
                "component": "mobile_push", "kind": "subscription.stored", "phone_id": phone_id,
                "opens_own": opens.own, "opens_list": opens.list,
            }));
            self.publish();
        }
        true
    }

    /// Stores an iOS app phone's APNs registration, given inside its
    /// encrypted session; `false` when its shape is wrong. Neither the token
    /// nor the key reaches a log.
    pub fn set_apns(&self, phone_id: &str, registration: ApnsRegistration, opens: Opens) -> bool {
        let valid = push::registration_valid(&registration);
        self.set_app(
            phone_id,
            "apns",
            valid,
            phones::Way::Apns(registration),
            opens,
        )
    }

    /// Stores an Android app phone's FCM registration, as `set_apns` stores
    /// an iOS app's.
    pub fn set_fcm(&self, phone_id: &str, registration: FcmRegistration, opens: Opens) -> bool {
        let valid = push::fcm_registration_valid(&registration);
        self.set_app(
            phone_id,
            "fcm",
            valid,
            phones::Way::Fcm(registration),
            opens,
        )
    }

    /// `opens`: what the app opens of a notice beyond an agent's line, as the
    /// registration said (PRD Hide Bot 2 B37, mission-126); stored with the
    /// way.
    fn set_app(
        &self,
        phone_id: &str,
        service: &str,
        valid: bool,
        way: phones::Way,
        opens: Opens,
    ) -> bool {
        if !valid {
            hide_core::diagnostic!(json!({
                "component": "mobile_push", "kind": "registration.refused", "phone_id": phone_id,
                "service": service,
            }));
            return false;
        }
        let changed = self.lock().phones.set_registration(phone_id, way, opens);
        if changed {
            self.notice_moves.send_replace(());
            hide_core::diagnostic!(json!({
                "component": "mobile_push", "kind": "registration.stored", "phone_id": phone_id,
                "service": service, "opens_own": opens.own, "opens_list": opens.list,
            }));
            self.publish();
        }
        true
    }

    fn send_web(
        &self,
        phone_id: &str,
        vapid: &push::Vapid,
        subject: &str,
        subscription: &PushSubscription,
        payload: &Value,
    ) -> push::SendOutcome {
        let payload = {
            let inner = self.lock();
            let mut payload = payload.clone();
            if inner
                .phones
                .get(phone_id)
                .is_some_and(|phone| phone.opens().notice_state)
            {
                push::with_notice_state(
                    &mut payload,
                    inner
                        .notices
                        .tags_for(&Recipient::Phone(phone_id.to_owned())),
                );
            }
            payload
        };
        match push::prepare(vapid, subject, subscription, &payload, now_ms() / 1000) {
            Ok(request) => request.send(),
            Err(message) => push::SendOutcome::Failed(message),
        }
    }

    /// Sends one notice to an app phone: encrypted for the key it registered,
    /// handed to the relay over the running link as a `push_request` (the
    /// iOS app, Apple) or an `fcm_request` (the Android app, Google), and
    /// answered by the relay with the push service's outcome. Blocking, on a
    /// thread where Web Push sends run. A token the service calls gone is
    /// dropped (`token_gone`); every other `Err` names why nothing was
    /// delivered, and none is retried (`docs/RELAY_PROTOCOL.md`, Push relay).
    pub fn push_to_app(&self, phone_id: &str, payload: &Value) -> Result<(), &'static str> {
        let (registration, link, payload) = {
            let inner = self.lock();
            let phone = inner.phones.current().find(|phone| phone.id == phone_id);
            // Judged with the registration it goes by: a phone that registered
            // again from an older app since the notice was made is not sent a
            // line that is no agent's.
            if push::payload_is_own(payload)
                && !phone.is_some_and(|phone| opens_payload(phone.opens(), payload))
            {
                return Err("not_opened");
            }
            let registration = phone
                .and_then(|phone| {
                    (phone.apns.clone().map(AppRegistration::Apns))
                        .or_else(|| phone.fcm.clone().map(AppRegistration::Fcm))
                })
                .ok_or("no_registration")?;
            let link = inner.relay_link.clone().ok_or("relay_unavailable")?;
            let mut payload = payload.clone();
            if phone.is_some_and(|phone| phone.opens().notice_state) {
                push::with_notice_state(
                    &mut payload,
                    inner
                        .notices
                        .tags_for(&Recipient::Phone(phone_id.to_owned())),
                );
            }
            (registration, link, payload)
        };
        // The token the answer is about, the service for the diagnostic, and
        // Apple's environment, which says which build a refused token is for.
        let (token, service, environment) = match &registration {
            AppRegistration::Apns(apns) => (apns.token.clone(), "apns", Some(apns.environment)),
            AppRegistration::Fcm(fcm) => (fcm.token.clone(), "fcm", None),
        };
        let request = match &registration {
            AppRegistration::Apns(apns) => {
                push::app_request(apns, &payload).map(relay::AppRequest::Apns)
            }
            AppRegistration::Fcm(fcm) => {
                push::fcm_request(fcm, &payload).map(relay::AppRequest::Fcm)
            }
        }?;
        match link.push(request)? {
            PushOutcome::Delivered => Ok(()),
            PushOutcome::TokenGone => {
                let dropped = self.lock().phones.drop_app(phone_id, &token);
                if dropped {
                    hide_core::diagnostic!(json!({
                        "component": "mobile_push", "kind": "registration.dropped", "phone_id": phone_id,
                        "service": service,
                    }));
                    self.publish();
                }
                Err("token_gone")
            }
            // The push service refuses the token itself: for Apple the build's environment or topic and the relay's
            // do not agree, for Google the app's Firebase project and the relay's, or the token is malformed. That is
            // a configuration problem to read in the log, not a gone install, so the registration stays: dropping it
            // would only make the app register the same token again on the next connection and be refused again.
            PushOutcome::TokenRejected => {
                hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "registration.rejected", "phone_id": phone_id,
                    "service": service, "environment": environment,
                }));
                Err("token_rejected")
            }
            PushOutcome::RateLimited => Err("rate_limited"),
            PushOutcome::Unavailable => Err("unavailable"),
            PushOutcome::Failed => Err("failed"),
        }
    }

    /// Sends one notice to an iOS app phone, or keeps it when the relay link is not up yet. Blocking, like
    /// `push_to_app`; the outcome is a diagnostic naming the reason, never the notice. `generation` is a waiting
    /// root's notice's serial (`LiveNotices`), which a hold checks; `None` is a notice no close withdraws. A notice
    /// handed in here is none the place rule gave the phones; a follower's job goes through `send_or_hold` whole.
    pub fn push_or_hold(&self, phone_id: &str, payload: Value, generation: Option<u64>) {
        self.send_or_hold(
            phone_id,
            Outgoing {
                payload,
                generation,
                notice_key: None,
                placed: false,
            },
        );
    }

    /// [`Mobile::push_or_hold`] of a notice on its way, kept whole when it is held, so the send after the hold
    /// decides as this one did.
    fn send_or_hold(&self, phone_id: &str, notice: Outgoing) {
        match self.push_to_app(phone_id, &notice.payload) {
            Ok(()) => {
                // A live send is newer than anything held for the tag.
                self.forget_held(phone_id, &notice.payload);
                hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "push.sent", "phone_id": phone_id,
                    "route": "app", "tag": notice.payload.get("tag"),
                }));
            }
            Err("relay_unavailable") => {
                let kind = if self.hold(phone_id, notice) {
                    "push.held"
                } else {
                    "push.withdrawn"
                };
                hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": kind, "phone_id": phone_id, "route": "app",
                }));
            }
            Err(reason) => {
                hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "push.failed", "phone_id": phone_id,
                    "route": "app", "reason": reason,
                }));
            }
        }
    }

    /// Keeps a notice for `phone_id` until the relay link is up, replacing the one held for the same agent tag and
    /// dropping the oldest past `HELD_PER_PHONE`; a waiting notice whose root stopped waiting is not kept (`false`).
    fn hold(&self, phone_id: &str, mut notice: Outgoing) -> bool {
        let mut inner = self.lock();
        if !inner.live.is_current(&notice) {
            return false;
        }
        if let Some(payload) = notice.payload.as_object_mut() {
            payload.remove("clear");
        }
        let held = inner.held.entry(phone_id.to_owned()).or_default();
        hold_in(held, notice, std::time::Instant::now());
        true
    }

    /// Whether a notice is still worth sending: always for a human delivery notice, and for a waiting root's only
    /// while its serial is current. Asked right before each send, under the lock a close takes.
    fn is_current(&self, notice: &Outgoing) -> bool {
        self.lock().live.is_current(notice)
    }

    /// Whether the phones' rest holds `notice` back now: a waiting root's notice while a computer is in use
    /// (`rests_phone`), unless the place rule gave it to the phones. The one answer for a notice about to go,
    /// at its first send and after a hold; one held back is dropped, since nothing is retained for a later away.
    fn rested(&self, notice: &Outgoing) -> bool {
        notice.generation.is_some() && !notice.placed && self.rests_phone()
    }

    /// Closes waiting roots' notices: none of them is sent or held from now on, and what is held for them goes.
    fn close_waiting(inner: &mut Inner, closed: &BTreeSet<AgentKey>) {
        for key in closed {
            inner.live.close(&key.tag());
        }
        let Inner { live, held, .. } = inner;
        for queue in held.values_mut() {
            queue.retain(|held| live.is_current(&held.notice));
        }
    }

    /// The follower stopped (Mobile off with no computer to show a notice,
    /// or the follower ended): the notifier starts over at its next pass,
    /// which seeds, and no phone notice it handed out is sent or held any
    /// longer. What was rung stays rung.
    fn withdraw_waiting(&self) {
        self.withdraw_phones();
        self.lock().notices.reset();
    }

    /// No phone takes notices now: none handed out is sent or held any
    /// longer.
    fn withdraw_phones(&self) {
        let mut inner = self.lock();
        inner.live.current.clear();
        for queue in inner.held.values_mut() {
            queue.retain(|held| held.notice.generation.is_none());
        }
    }

    /// Drops what is held for the tag of a notice that has just gone out live.
    fn forget_held(&self, phone_id: &str, payload: &Value) {
        let tag = payload.get("tag");
        if let Some(held) = self.lock().held.get_mut(phone_id) {
            held.retain(|older| older.notice.payload.get("tag") != tag);
        }
    }

    /// Sends what waited for the relay link, once each: the link is up, so a notice that fails now fails as any
    /// other and is not held again. A notice older than `HELD_MAX_AGE` is dropped. Blocking work runs on a
    /// blocking thread, like every other push.
    pub(crate) fn flush_held(self: &Arc<Self>) -> Option<tokio::task::JoinHandle<Vec<Handoff>>> {
        let waiting: Vec<(String, Held)> = {
            let mut inner = self.lock();
            std::mem::take(&mut inner.held)
                .into_iter()
                .flat_map(|(phone, held)| held.into_iter().map(move |held| (phone.clone(), held)))
                .collect()
        };
        if waiting.is_empty() {
            return None;
        }
        let mobile = Arc::clone(self);
        Some(tokio::task::spawn_blocking(move || {
            let mut outcomes = Vec::new();
            for (phone_id, Held { notice, at }) in waiting {
                if *mobile.stopping.borrow() {
                    break;
                }
                if held_expired(at, std::time::Instant::now()) {
                    hide_core::diagnostic!(json!({
                        "component": "mobile_push", "kind": "push.expired", "phone_id": phone_id,
                    }));
                    outcomes.push(Handoff::Expired);
                    continue;
                }
                if !mobile.is_current(&notice) {
                    hide_core::diagnostic!(json!({
                        "component": "mobile_push", "kind": "push.withdrawn", "phone_id": phone_id,
                        "route": "app", "after": "held",
                    }));
                    outcomes.push(Handoff::Withdrawn);
                    continue;
                }
                if mobile.rested(&notice) {
                    continue;
                }
                outcomes.push(Handoff::Tried);
                let outcome = mobile.push_to_app(&phone_id, &notice.payload);
                match outcome {
                    Ok(()) => hide_core::diagnostic!(json!({
                        "component": "mobile_push", "kind": "push.sent", "phone_id": phone_id,
                        "route": "app", "after": "held", "tag": notice.payload.get("tag"),
                    })),
                    Err(reason) => hide_core::diagnostic!(json!({
                        "component": "mobile_push", "kind": "push.failed", "phone_id": phone_id,
                        "route": "app", "after": "held", "reason": reason,
                    })),
                }
            }
            outcomes
        }))
    }

    pub fn set_notifications(&self, phone_id: &str, notifications: Notifications) {
        let changed = {
            let mut inner = self.lock();
            let changed = inner.phones.set_notifications(phone_id, notifications);
            if notifications == Notifications::Off {
                inner.held.remove(phone_id);
            }
            changed
        };
        if changed {
            self.publish();
        }
    }

    pub fn home(&self) -> &std::path::Path {
        &self.config.home
    }

    /// The accounts this machine's node reads sessions in, its profiles'
    /// included (`hide_host::profiles::session_accounts`): the phone reads
    /// a conversation in one of them and nowhere else.
    pub fn session_accounts(&self) -> std::sync::Arc<hide_session::Accounts> {
        hide_host::profiles::session_accounts(Some(&self.config.state_dir), &self.config.home)
    }

    /// Tells the core the reply's write announced by [`Self::note_input`]
    /// typed nothing, so the next turn is not the operator's.
    pub fn note_unsent(&self, pane_id: &str, unwritten: &hide_core::operator_input::Unwritten) {
        let held = unsent_held(unwritten);
        let event = json!({
            "schema_version": 2,
            "kind": "pane_input_unsent",
            "payload": {"pane_id": pane_id, "held": held},
        });
        if let Err(message) = self.config.core.dispatch(event.to_string().into_bytes()) {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "input.unsent_unrecorded", "message": message,
            }));
        }
    }

    /// Tells the core the operator submitted a reply to `pane_id` from the
    /// phone, so the message it writes reads as theirs (PRD
    /// overview-request-view D-19). A refusal only loses that attribution.
    pub fn note_submit(&self, pane_id: &str) {
        let event = json!({
            "schema_version": 2,
            "kind": "pane_input_submitted",
            "payload": {"pane_id": pane_id},
        });
        if let Err(message) = self.config.core.dispatch(event.to_string().into_bytes()) {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "input.submit_unrecorded", "message": message,
            }));
        }
    }

    /// Tells the core a phone write to `pane_id` is about to be made, so the
    /// doorbell treats the pane as typed into. Sent before the write: one
    /// the engine then refuses still holds the pane until a prompt hook or a turn
    /// clears it, which is safer than a window where the write lands unseen.
    /// `reply` when the write types the operator's words, whose turn the
    /// core counts as theirs (`Turns::typing`); keys and choices are not.
    pub fn note_input(&self, pane_id: &str, reply: bool) {
        let event = json!({
            "schema_version": 2,
            "kind": "pane_input_sent",
            "payload": {"pane_id": pane_id, "reply": reply},
        });
        if let Err(message) = self.config.core.dispatch(event.to_string().into_bytes()) {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "input.sent_unrecorded", "message": message,
            }));
        }
    }

    pub fn core(&self) -> &Arc<CoreHandle> {
        &self.config.core
    }

    pub fn boundary(&self) -> Arc<crate::boundary::Boundary> {
        Arc::clone(&self.config.boundary)
    }

    pub fn roots(&self) -> Arc<crate::RootFollower> {
        Arc::clone(&self.config.roots)
    }

    pub fn browser_control(&self) -> &Arc<crate::browser_control::BrowserControl> {
        &self.config.browser_control
    }

    pub fn outside_files(&self) -> &Arc<crate::outside_files::OutsideFiles> {
        &self.config.outside_files
    }

    /// Marks a View the phone showed seen, with the event Desk sends when
    /// its lane shows an output (PRD mobile-companion-ui D-15, B24). Seen is
    /// the View's own state, so the desktop's eye and count follow at once.
    pub fn mark_seen(&self, view: &hide_core::LookView) {
        if let Err(message) = self.config.core.dispatch(looks::seen_event(view)) {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "look.seen_unrecorded",
                "view_id": view.display_id, "message": message,
            }));
        }
    }

    pub fn attachments(&self) -> &crate::attachments::Attachments {
        &self.config.attachments
    }

    /// A phone connection's dictation, whose session ends with it.
    pub fn dictation(&self) -> crate::voice::Connection {
        self.config.voice.connection()
    }

    pub fn page_stills(&self) -> &crate::page_stills::PageStills {
        &self.config.page_stills
    }

    /// Where the files a reply attaches go before its words are typed into a
    /// pane of `device_id` (`hide_core::operator_input::Attach`). Blocks on
    /// the core's owner thread.
    pub fn input_attach(
        &self,
        device_id: &str,
    ) -> Result<hide_core::operator_input::Attach, &'static str> {
        self.config.core.input_attach(device_id).map_err(|message| {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "input.attach_unavailable", "message": message,
            }));
            "unavailable"
        })
    }

    pub fn terminals(&self) -> &dyn hide_node_link::terminal::TerminalNode {
        self.config.core.terminals.as_ref()
    }

    /// The engine that runs a pane on this Mac or a connected device.
    pub fn engine(&self, device_id: &str) -> Result<EngineHandle, pane::PaneError> {
        if self.node() == device_id {
            return Ok(self.config.core.engine().clone());
        }
        match self.config.core.device_engine(device_id) {
            Ok(Some(engine)) => Ok(engine),
            Ok(None) => Err(pane::PaneError::DeviceUnreachable),
            Err(message) => Err(pane::PaneError::Unavailable(message)),
        }
    }

    /// Follows the core's snapshot while Mobile is on with a phone paired or
    /// a desktop window has notifications on: one read per notification
    /// burst, the phone projection republished only when it changed, and the
    /// phones' and the desktop windows' transitions judged on it, each only
    /// while its own side wants it.
    async fn follow(self: Arc<Self>) {
        let mut changes = self.config.core.notify.subscribe();
        let mut stopping = self.stopping.subscribe();
        let mut cursor = 0_u64;
        let mut rest = Value::Null;
        // The core's automations section as last sent: the list is projected
        // again only when it moves.
        let mut automations: Option<Arc<hide_core::automations::AutomationsSnapshot>> = None;
        // The core's notice list as last sent, projected again when it or
        // the machines the phone lists move.
        let mut notices: Arc<hide_core::agent_state::Notices> = Arc::default();
        // Hide Bot's two sections as last sent: the bots are projected again
        // only when either moves.
        let mut desk = None;
        let mut desk_threads = None;
        // The sessions Hide Bot started, by whose title a reply another
        // machine is told may read.
        let mut desk_jobs = None;
        // The core's usage section as last sent: projected again only when
        // it, the pins or a machine's profiles move.
        let mut usage = None;
        // Whatever ends the follower, no waiting notice it handed out is sent or held after it.
        let _withdraw = WithdrawOnExit(Arc::clone(&self));
        loop {
            if *stopping.borrow() {
                return;
            }
            if !self.follower_active() {
                cursor = 0;
                rest = Value::Null;
                automations = None;
                notices = Arc::default();
                desk = None;
                desk_threads = None;
                desk_jobs = None;
                usage = None;
                self.withdraw_waiting();
                self.save_notices();
                self.catalog
                    .send_replace(Arc::new(start::Catalog::default()));
                self.answers.send_replace(Arc::new(Vec::new()));
                self.projection.send_if_modified(|current| {
                    if **current == Projection::default() {
                        false
                    } else {
                        *current = Arc::new(Projection::default());
                        true
                    }
                });
                self.missions.send_if_modified(|current| {
                    if **current == PhoneMissions::default() {
                        false
                    } else {
                        *current = Arc::new(PhoneMissions::default());
                        true
                    }
                });
                self.prs.send_if_modified(|current| {
                    if **current == PhonePrs::default() {
                        false
                    } else {
                        *current = Arc::new(PhonePrs::default());
                        true
                    }
                });
                self.automations.send_if_modified(|current| {
                    if **current == PhoneAutomations::default() {
                        false
                    } else {
                        *current = Arc::new(PhoneAutomations::default());
                        true
                    }
                });
                self.bots.send_if_modified(|current| {
                    if **current == PhoneBots::default() {
                        false
                    } else {
                        *current = Arc::new(PhoneBots::default());
                        true
                    }
                });
                self.notices.send_if_modified(|current| {
                    if **current == PhoneNotices::default() {
                        false
                    } else {
                        *current = Arc::new(PhoneNotices::default());
                        true
                    }
                });
                self.publish_bot_turns(PhoneBotTurns::default());
                self.publish_usage(PhoneUsage::default());
                self.own_asks.send_replace(Arc::default());
                self.own_work.send_replace(Default::default());
                tokio::select! {
                    _ = self.wake.notified() => continue,
                    _ = self.config.desktop.judge_wanted() => continue,
                    _ = stopping.changed() => return,
                }
            }
            let core = Arc::clone(&self.config.core);
            let have_revision = cursor;
            let read = tokio::task::spawn_blocking(move || core.snapshot(have_revision)).await;
            let payload = match read {
                Ok(Ok(payload)) => payload,
                Ok(Err(_)) => return,
                Err(error) => {
                    projection_failed("snapshot_worker", &error.to_string());
                    return;
                }
            };
            cursor = payload.revision;
            // The core's own section comes only when it moved past the cursor;
            // its asks are in `rest`, read again only when `rest` moved.
            let section_moved = payload.automations.is_some();
            if let Some(section) = &payload.automations {
                automations = Some(Arc::clone(section));
            }
            let rest_moved =
                projection::update_inputs(&mut rest, &payload.current_rest, payload.have_revision);
            if section_moved {
                self.publish_automations(PhoneAutomations::project(automations.as_deref()));
            }
            let listed = &payload.current_rest.navigator.notices;
            let notices_moved = listed.revision > payload.have_revision;
            if notices_moved {
                notices = Arc::clone(&listed.value);
            }
            if section_moved || matches!(rest_moved, Ok(true)) {
                let own =
                    hide_core::agent_state::push::OwnAsks::read(&rest, automations.as_deref());
                self.own_asks.send_if_modified(|current| {
                    let moved = **current != own;
                    if moved {
                        *current = Arc::new(own);
                    }
                    moved
                });
            }
            if let Some(section) = &payload.desk_jobs {
                desk_jobs = Some(Arc::clone(section));
            }
            let desk_moved = payload.desk.is_some() || payload.desk_threads.is_some();
            if let Some(section) = &payload.desk {
                desk = Some(Arc::clone(section));
            }
            if let Some(section) = &payload.desk_threads {
                desk_threads = Some(Arc::clone(section));
            }
            if desk_moved {
                self.publish_bots(PhoneBots::project(desk.as_deref(), desk_threads.as_deref()));
            }
            if let Some(section) = &payload.desk_live {
                self.publish_bot_turns(PhoneBotTurns::project(section));
            }
            let current_rest = &payload.current_rest;
            let usage_moved = payload.usage.is_some()
                || current_rest.ui_state.revision > payload.have_revision
                || current_rest.navigator.devices.revision > payload.have_revision;
            if let Some(section) = &payload.usage {
                usage = Some(Arc::clone(section));
            }
            if usage_moved && let Some(section) = &usage {
                self.publish_usage(PhoneUsage::project(
                    section,
                    current_rest,
                    self.node().as_str(),
                ));
            }
            match rest_moved {
                Err(error) => {
                    projection_failed("inputs", &error.to_string());
                    return;
                }
                Ok(true) => {
                    self.publish_keys_lost(&rest);
                    let machines = other_machines(&rest);
                    let moved = {
                        let mut inner = self.lock();
                        let moved = inner.machines != machines;
                        inner.machines = machines;
                        moved
                    };
                    if moved {
                        self.publish();
                    }
                    let catalog = start::Catalog::of(&rest, self.node().as_str());
                    self.catalog.send_if_modified(|current| {
                        if **current == catalog {
                            false
                        } else {
                            catalog.report_cap(current);
                            *current = Arc::new(catalog);
                            true
                        }
                    });
                    self.answers.send_if_modified(|current| {
                        let mut kept = current.as_ref().clone();
                        let changed = start::record(
                            &mut kept,
                            start::answers_of(&rest, self.node().as_str()),
                        );
                        if changed {
                            *current = Arc::new(kept);
                        }
                        changed
                    });
                    let next = projection::project(&rest, self.node().as_str());
                    let missions = PhoneMissions::project(&rest, self.node().as_str(), &next);
                    self.missions.send_if_modified(|current| {
                        if **current == missions {
                            return false;
                        }
                        // Recorded when the record first goes over a cap (the counts or
                        // the frame's bytes), not on every change while it stays over
                        // (the counts are in the frame).
                        let left_out =
                            |missions: &PhoneMissions| missions.omitted + missions.nodes_omitted();
                        if left_out(&missions) > 0 && left_out(current) == 0 {
                            hide_core::diagnostic!(json!({
                                "component": "mobile_phone", "kind": "missions.capped",
                                "omitted": missions.omitted,
                                "steps_omitted": missions.nodes_omitted(),
                                "open_cap": hide_core::agent_state::phone::MAX_OPEN,
                                "closed_cap": hide_core::agent_state::phone::MAX_CLOSED,
                                "budget": hide_core::agent_state::phone::LIST_BUDGET,
                            }));
                        }
                        *current = Arc::new(missions);
                        true
                    });
                    let prs = PhonePrs::project(&rest, self.node().as_str(), &next);
                    self.prs.send_if_modified(|current| {
                        if **current == prs {
                            return false;
                        }
                        // Recorded when the list first goes over the cap, not on every
                        // change while it stays over (the count is in the frame).
                        if prs.omitted > 0 && current.omitted == 0 {
                            hide_core::diagnostic!(json!({
                                "component": "mobile_phone", "kind": "prs.capped",
                                "omitted": prs.omitted,
                                "open_cap": hide_core::agent_state::phone::MAX_PRS,
                                "settled_cap": hide_core::agent_state::phone::MAX_SETTLED,
                            }));
                        }
                        *current = Arc::new(prs);
                        true
                    });
                    self.projection.send_if_modified(|current| {
                        if **current == next {
                            false
                        } else {
                            *current = Arc::new(next.clone());
                            true
                        }
                    });
                }
                Ok(false) => {}
            }
            let current = Arc::clone(&self.projection.borrow());
            if notices_moved || matches!(rest_moved, Ok(true)) {
                let phone = PhoneNotices::project(&notices, &current);
                self.notices.send_if_modified(|kept| {
                    if **kept == phone {
                        return false;
                    }
                    // Recorded when the list first goes over the frame's
                    // budget, not on every change while it stays over.
                    if phone.omitted > 0 && kept.omitted == 0 {
                        hide_core::diagnostic!(json!({
                            "component": "mobile_phone", "kind": "notices.capped",
                            "omitted": phone.omitted,
                            "budget": hide_core::agent_state::phone::LIST_BUDGET,
                        }));
                    }
                    *kept = Arc::new(phone);
                    true
                });
            }
            // Told again only when a part the list or its words read was laid
            // anew: nothing else in a snapshot tells a machine anything.
            let own = hide_core::peer_work::OwnWork {
                here: self.node().as_str().to_owned(),
                notices: Arc::clone(&notices),
                agents: Arc::clone(&current),
                bots: self.bots(),
                threads: desk_threads.clone(),
                jobs: desk_jobs.clone(),
                automations: automations.clone(),
                asks: Arc::clone(&self.own_asks.borrow()),
                missions: self.missions(),
            };
            self.own_work.send_if_modified(|current| {
                let moved = !own.same(current);
                if moved {
                    *current = own;
                }
                moved
            });
            self.notice_pass(&current, cursor != 0);
            // A phone notice waiting out its moment, or a notice another
            // computer was handed and has not answered, wakes the follower
            // when it is due. A change already there goes first, so the
            // snapshot is read and judged before any deadline (whose notice
            // that pass also sends); a deadline alone reads no core and runs
            // the judging pass on the projection this follower already holds.
            loop {
                let settle = {
                    let inner = self.lock();
                    let alone = inner.alone_since;
                    [
                        inner.notices.next_due(),
                        alone.map(|since| since + crate::notifier::VANISHED_TTL),
                    ]
                };
                let settle = settle
                    .into_iter()
                    .chain([self.config.desktop.next_due()])
                    .flatten()
                    .min();
                tokio::select! {
                    biased;
                    _ = stopping.changed() => return,
                    changed = changes.recv() => {
                        if matches!(changed, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
                            return;
                        }
                        while changes.try_recv().is_ok() {}
                        break;
                    }
                    _ = self.wake.notified() => break,
                    _ = self.config.desktop.judge_wanted() => break,
                    _ = tokio::time::sleep_until(tokio::time::Instant::from_std(
                        settle.unwrap_or_else(std::time::Instant::now),
                    )), if settle.is_some() => {
                        if !self.follower_active() {
                            break;
                        }
                        let current = Arc::clone(&self.projection.borrow());
                        self.notice_pass(&current, false);
                    }
                }
            }
        }
    }

    /// One pass of the one notifier over 내 차례 as this follower holds it:
    /// the agents' projection and this machine's own lines. What rings goes
    /// to its place, what is withdrawn is closed wherever it went, and the
    /// rung ledger's write runs off every lock. `read`: a list was read from
    /// the core, so a notifier that has not seeded seeds from it.
    fn notice_pass(self: &Arc<Self>, current: &Projection, read: bool) {
        let list = hide_core::agent_state::push::TurnList::of(
            current,
            &self.bots(),
            &self.own_asks.borrow(),
        );
        let phone_on = self.phone_paired();
        if !phone_on {
            self.withdraw_phones();
        }
        let judged = {
            let mut inner = self.lock();
            let phone_mode = phone_on.then_some(inner.settings.push_mode);
            notice_pass(
                &mut inner.notices,
                phone_mode,
                &self.config.desktop,
                &list,
                read,
                std::time::Instant::now(),
                now_ms(),
            )
        };
        if let Some(judged) = judged {
            self.deliver(judged, current);
            self.notice_moves.send_replace(());
        }
        self.save_notices();
    }

    /// The rung ledger's write owed now, off every lock.
    fn save_notices(&self) {
        if let Some(save) = self.lock().notices.save() {
            tokio::task::spawn_blocking(move || save.run());
        }
    }

    /// Prepares one job for each routed phone. Record the intended
    /// recipients before a job can go out, and recheck before sending.
    fn deliver(self: &Arc<Self>, judged: Judged, projection: &Projection) {
        let Judged {
            rings,
            seen,
            lines,
            legacy,
        } = judged;
        let (targets, subject) = {
            let mut inner = self.lock();
            Self::close_waiting(&mut inner, &seen);
            let targets: Vec<_> = inner
                .phones
                .current()
                .filter_map(|phone| {
                    Route::of(phone).map(|route| (phone.id.clone(), route, phone.opens()))
                })
                .collect();
            (targets, Self::push_subject(&inner))
        };
        let mut jobs = Vec::new();
        for ring in rings {
            if ring.notice.kind == push::LineKind::Agent
                && self.viewed(&ring.notice.key, projection)
            {
                hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "push.skipped", "reason": "viewing",
                }));
                continue;
            }
            let generation = self.lock().live.stamp(ring.notice.key.tag());
            for (phone_id, route, opens) in &targets {
                let notice = if ring.notice.kind == push::LineKind::List && !opens.list {
                    &ring.lead
                } else {
                    &ring.notice
                };
                if push::is_own(&notice.key) && !opens.own {
                    continue;
                }
                match self.push_payload(notice, &BTreeSet::new()) {
                    Ok(mut payload) => {
                        if let Some(agent) = projection.find(&notice.key) {
                            push::with_ask(&mut payload, agent);
                        }
                        push::with_lines(&mut payload, lines);
                        let to = Recipient::Phone(phone_id.clone());
                        let mut inner = self.lock();
                        if !inner
                            .phones
                            .get(phone_id)
                            .is_some_and(|phone| phone.opens() == *opens)
                        {
                            continue;
                        }
                        if !inner
                            .notices
                            .can_deliver(&ring.notice.key, &to, phones::MAX_PHONES)
                        {
                            hide_core::diagnostic!(json!({
                                "component": "mobile_push", "kind": "push.failed", "reason": "notice_recipients_full",
                            }));
                            continue;
                        }
                        inner.notices.delivered(
                            &ring.notice.key,
                            to,
                            notice.key.tag(),
                            opens.notice_state,
                        );
                        jobs.push(Job {
                            phone_id: phone_id.clone(),
                            route: route.clone(),
                            notice: Outgoing {
                                payload,
                                generation: Some(generation),
                                notice_key: Some(ring.notice.key.clone()),
                                placed: ring.placed,
                            },
                        });
                    }
                    Err(reason) => {
                        hide_core::diagnostic!(json!({
                            "component":"mobile_push", "kind":"push.failed", "reason":reason,
                        }));
                    }
                }
            }
        }
        if jobs.is_empty() {
            return;
        }
        let mobile = Arc::clone(self);
        tokio::task::spawn_blocking(move || mobile.send_jobs_with_legacy(jobs, &subject, legacy));
    }

    /// Sends the jobs of one burst in order, on a blocking thread. Each is
    /// checked right before it goes: one whose root stopped waiting since
    /// `deliver` made it is withdrawn, not sent or held.
    #[cfg(test)]
    fn send_jobs(&self, jobs: Vec<Job>, subject: &str) -> Vec<Handoff> {
        self.send_jobs_with_legacy(jobs, subject, BTreeMap::new())
    }

    fn send_jobs_with_legacy(
        &self,
        jobs: Vec<Job>,
        subject: &str,
        mut legacy: BTreeMap<Recipient, BTreeSet<String>>,
    ) -> Vec<Handoff> {
        let mut outcomes = Vec::new();
        for Job {
            phone_id,
            route,
            mut notice,
        } in jobs
        {
            if !self.is_current(&notice) {
                hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "push.withdrawn", "phone_id": phone_id,
                }));
                outcomes.push(Handoff::Withdrawn);
                continue;
            }
            if self.rested(&notice) {
                continue;
            }
            let to = Recipient::Phone(phone_id.clone());
            if let Some(tags) = legacy.remove(&to) {
                let inner = self.lock();
                if inner
                    .phones
                    .get(&phone_id)
                    .is_some_and(|phone| !phone.opens().notice_state)
                {
                    let cleared: Vec<_> = tags
                        .into_iter()
                        .filter(|tag| !inner.notices.legacy_stands(&to, tag))
                        .take(hide_peer::protocol::core::MAX_CLEAR_TAGS)
                        .collect();
                    notice.payload["clear"] = json!(cleared);
                }
            }
            outcomes.push(Handoff::Tried);
            let subscription = match route {
                Route::Web(subscription) => subscription,
                Route::App => {
                    self.send_or_hold(&phone_id, notice);
                    continue;
                }
            };
            let payload = notice.payload;
            // As `push_to_app` judges it, by the registration it goes by: the
            // subscription this job carries must still be the phone's, and
            // that registration must say its app opens the notice.
            if push::payload_is_own(&payload)
                && !self.lock().phones.current().any(|phone| {
                    phone.id == phone_id
                        && opens_payload(phone.opens(), &payload)
                        && phone.push.as_ref() == Some(&subscription)
                })
            {
                hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "push.failed", "phone_id": phone_id,
                    "reason": "not_opened",
                }));
                continue;
            }
            let Some(vapid) = self.vapid.as_ref() else {
                hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "push.failed", "phone_id": phone_id,
                    "reason": "no_vapid",
                }));
                continue;
            };
            let outcome = self.send_web(&phone_id, vapid, subject, &subscription, &payload);
            match outcome {
                push::SendOutcome::Delivered => hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "push.sent", "phone_id": phone_id,
                    "tag": payload.get("tag"),
                })),
                push::SendOutcome::Gone(status) => {
                    self.lock()
                        .phones
                        .drop_subscription(&phone_id, &subscription.endpoint);
                    hide_core::diagnostic!(json!({
                        "component": "mobile_push", "kind": "subscription.dropped", "phone_id": phone_id,
                        "status": status,
                    }));
                    self.publish();
                }
                push::SendOutcome::Failed(message) => hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "push.failed", "phone_id": phone_id,
                    "message": message,
                })),
            }
        }
        outcomes
    }

    /// The existing transport gate discards a waiting notice if computer use
    /// resumed after its follower pass. Nothing is retained for a later away.
    /// A notice the place rule gave the phones is not asked ([`Mobile::rested`]).
    fn rests_phone(&self) -> bool {
        !push::mode_allows(
            self.lock().settings.push_mode,
            self.config.desktop.rests_phone(),
        )
    }
}

/// One pass of the one notifier (`crate::notifier`) over `list`, and each
/// ring taken to its place (D-60): this machine's windows, another computer
/// in use, or the phones, which `phone_mode` says are on and how they rest.
/// A notice another computer was handed and did not take goes to its next
/// place first (B71). The phones are sent a ring that is theirs by the
/// place rule, and every ring while they never rest (`PushMode::Always`).
/// What is withdrawn closes wherever it went. `read`: a list was read from
/// the core, so a notifier that has not seeded seeds from it (B33). Returns
/// what the phones are sent and close.
fn notice_pass(
    notifier: &mut crate::notifier::Notifier,
    phone_mode: Option<PushMode>,
    desktop: &crate::desktop_notices::DesktopNotices,
    list: &hide_core::agent_state::push::TurnList,
    read: bool,
    at: std::time::Instant,
    unix_ms: u64,
) -> Option<Judged> {
    use crate::desktop_notices::{DesktopNotices, MAX_COMPUTERS, Placed};
    use crate::notifier::record_withdrawn;
    let mut judged = Judged {
        lines: list.phone_len(),
        ..Judged::default()
    };
    let peer_notices = desktop.peer_notices();
    let reached = phone_mode.is_some() || desktop.rests_phone();
    notifier.reach(reached, at);
    // Withdraw before expiring handoffs, so an answered row never falls
    // through to the next place in the same pass (B71).
    let pass = (notifier.seeded() || read).then(|| notifier.observe(list, at, unix_ms));
    let mut computers = Vec::new();
    for withdrawn in pass.iter().flat_map(|pass| &pass.withdrawn) {
        record_withdrawn(withdrawn);
        for (to, tag) in &withdrawn.legacy {
            judged
                .legacy
                .entry(to.clone())
                .or_default()
                .insert(tag.clone());
        }
        if withdrawn.went.computer {
            computers.push(withdrawn.key.clone());
        }
        if withdrawn.went.phone {
            judged.seen.insert(withdrawn.key.clone());
        }
    }
    desktop.withdraw_notices(&computers);
    let always = phone_mode == Some(PushMode::Always);
    // What another computer was handed and did not take by now goes to its
    // next place (B71), if its line still stands. A phone that is sent
    // every ring already has it.
    let expired = desktop.expire_routed(
        at,
        |key| notifier.stands(key),
        |tag, peer| notifier.can_deliver(tag, &Recipient::Peer(peer.to_owned()), MAX_COMPUTERS),
    );
    let replaced = !expired.is_empty();
    // No computer took it and there is no phone for it.
    let nowhere =
        |placed: &Placed| phone_mode.is_none() && matches!(placed, Placed::Phone | Placed::Fell);
    for (ring, placed, refused) in expired {
        let phone =
            phone_mode.is_some() && !always && matches!(placed, Placed::Phone | Placed::Fell);
        // A computer that said nothing may have shown it, and it never rings
        // twice.
        if refused && nowhere(&placed) {
            notifier.not_placed(&ring, at);
            continue;
        }
        record_ring(notifier, &mut judged, ring, &placed, phone, true);
    }
    let moved = pass
        .as_ref()
        .is_some_and(|pass| !pass.withdrawn.is_empty() || !pass.rings.is_empty());
    for ring in pass.into_iter().flat_map(|pass| pass.rings) {
        let placed = desktop.route(&ring, at, |tag, peer| {
            notifier.can_deliver(tag, &Recipient::Peer(peer.to_owned()), MAX_COMPUTERS)
        });
        if nowhere(&placed) {
            notifier.not_placed(&ring, at);
            continue;
        }
        let phone =
            phone_mode.is_some() && (matches!(placed, Placed::Phone | Placed::Fell) || always);
        record_ring(
            notifier,
            &mut judged,
            ring,
            &placed,
            phone,
            placed == Placed::Fell,
        );
    }
    if moved || replaced {
        DesktopNotices::publish_peers(&peer_notices, &notifier.standing_tags());
    }
    judged.legacy.retain(|to, tags| {
        let Recipient::Peer(peer) = to else {
            return true;
        };
        let gone = tags
            .iter()
            .filter(|tag| !notifier.legacy_stands(to, tag))
            .cloned()
            .collect();
        desktop.clear_legacy(peer, gone);
        false
    });
    (!judged.rings.is_empty() || !judged.seen.is_empty()).then_some(judged)
}

/// Records where one ring went, each place on its own record (rule 5), and
/// the recipients of the standing notice, and hands the phones theirs; `placed` on a phone ring sends it though the
/// phones rest.
fn record_ring(
    notifier: &mut crate::notifier::Notifier,
    judged: &mut Judged,
    ring: crate::notifier::Ring,
    placed: &crate::desktop_notices::Placed,
    phone: bool,
    sent_anyway: bool,
) {
    use crate::desktop_notices::Placed;
    use crate::notifier::{Went, record_sent};
    let computer = match placed {
        Placed::Here => {
            record_sent("desktop", &ring);
            true
        }
        Placed::Computer {
            key,
            tag,
            reads_state,
        } => {
            notifier.delivered(
                &ring.notice.key,
                Recipient::Peer(key.clone()),
                tag.clone(),
                *reads_state,
            );
            record_sent("computer", &ring);
            true
        }
        Placed::Phone | Placed::Fell => false,
    };
    if phone {
        record_sent("phone", &ring);
    } else if !computer {
        record_sent("none", &ring);
    }
    notifier.went(&ring.notice.key, Went { computer, phone });
    if phone {
        judged.rings.push(PhoneRing {
            notice: ring.notice,
            lead: ring.lead,
            placed: sent_anyway,
        });
    }
}

/// A Mobile over a bare core in `directory`, for tests that drive it directly.
#[cfg(test)]
pub(super) fn test_mobile(
    directory: &std::path::Path,
    gate: &Arc<hide_core::input_gate::PaneInputGate>,
) -> Arc<Mobile> {
    test_mobile_with(directory, gate, Arc::default())
}

/// [`test_mobile`] with the computers' notices a test names, such as those of
/// a build where two Hides connect.
#[cfg(test)]
pub(super) fn test_mobile_with(
    directory: &std::path::Path,
    gate: &Arc<hide_core::input_gate::PaneInputGate>,
    desktop: Arc<crate::desktop_notices::DesktopNotices>,
) -> Arc<Mobile> {
    // These tests drive the phone boundary directly, never a network supervisor.
    test_mobile_from(directory, gate, false, desktop)
}

/// [`test_mobile`] on a host that reaches outside the machine, as every
/// daemon's does, so its resident loops run.
#[cfg(test)]
pub(super) fn test_mobile_on_network(
    directory: &std::path::Path,
    gate: &Arc<hide_core::input_gate::PaneInputGate>,
) -> Arc<Mobile> {
    test_mobile_from(directory, gate, true, Arc::default())
}

#[cfg(test)]
pub(super) fn test_mobile_from(
    directory: &std::path::Path,
    gate: &Arc<hide_core::input_gate::PaneInputGate>,
    network: bool,
    desktop: Arc<crate::desktop_notices::DesktopNotices>,
) -> Arc<Mobile> {
    let core = Arc::new(crate::core::CoreHandle::bare(directory));
    let boundary = Arc::new(crate::boundary::Boundary::new(directory).unwrap());
    let windows = Arc::<crate::browser_control::BrowserControl>::default();
    Mobile::start(Config {
        state_dir: directory.join("state"),
        home: directory.to_path_buf(),
        port: 0,
        // A discard port that refuses: no test dials the production relay.
        relay_url: "ws://127.0.0.1:9/ws".to_owned(),
        direct_check_loopback: false,
        cli: tailscale::CliSource::Off,
        host_name: None,
        core: Arc::clone(&core),
        input_gate: Arc::clone(gate),
        start_demand: Arc::default(),
        network,
        desktop,
        boundary: Arc::clone(&boundary),
        roots: Arc::new(crate::RootFollower::new(
            Arc::clone(&core),
            boundary,
            Arc::new(crate::watch::WatchService::new(Arc::clone(&core))),
            Arc::new(crate::index::IndexService::new()),
        )),
        browser_control: Arc::clone(&windows),
        outside_files: Arc::new(crate::outside_files::OutsideFiles::new(windows)),
        attachments: Arc::new(crate::attachments::Attachments::new(
            &directory.join("state"),
        )),
        voice: crate::voice::Dictation::new(directory, None, Box::new(|| ())),
        desk_calls: Arc::default(),
        desk_talk: Arc::default(),
        page_stills: Arc::new(crate::page_stills::PageStills::new(
            &directory.join("state"),
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop_notices::DesktopNotices;
    use crate::notifier::ringing;
    use hide_core::agent_state::phone::project;

    /// words-back: a reply refused for words left in the terminal's input
    /// tells the core those words, one `그대로 보내기` found empty tells it
    /// an empty string, and any other refusal tells it nothing of the input.
    #[test]
    fn a_refused_reply_tells_the_core_what_the_terminal_input_held() {
        use hide_core::operator_input::{LEFT_GONE, Unwritten};
        assert_eq!(
            super::unsent_held(&Unwritten::Holds("로그인 버그 고쳐줘".to_owned())),
            Some("로그인 버그 고쳐줘")
        );
        assert_eq!(super::unsent_held(&Unwritten::Unready(LEFT_GONE)), Some(""));
        assert_eq!(
            super::unsent_held(&Unwritten::Unready("pane_changed")),
            None
        );
        assert_eq!(super::unsent_held(&Unwritten::Busy("agent_busy")), None);
    }

    /// mission-135 phone: the core's notice list reaches the phone's notices
    /// frame through the snapshot the phone loop reads, a finished mission's
    /// ask and an automation's line on this computer, and a count elsewhere
    /// in the scope moves no phone input.
    #[test]
    fn the_cores_notice_list_reaches_the_phones_notices_frame() {
        use hide_core::agent_state::AgentGroup;
        use hide_core::agent_state::notice_table::NoticeKind;
        use hide_core::agent_state::notices::{Alerts, Notice, NoticePlace};
        let options: hide_core::CoreOptions = serde_json::from_value(json!({
            "schema_version": 2, "node_id": "test-node", "app_state_path": ""
        }))
        .unwrap();
        let mut snapshot = hide_core::Snapshot::initial(&options);
        let item = |kind, place, group| Notice {
            kind,
            place,
            group,
            alerts: Alerts::of(kind),
        };
        snapshot.navigator.notices.items = vec![
            item(
                NoticeKind::FinishedMissionAsk,
                NoticePlace::Mission {
                    device: "test-node".into(),
                    id: "m1".into(),
                },
                AgentGroup::NeedsYou,
            ),
            item(
                NoticeKind::AutomationLook,
                NoticePlace::Automation {
                    device: "test-node".into(),
                    id: "once".into(),
                    run: None,
                },
                AgentGroup::Done,
            ),
        ];
        let first = hide_core::RestSections::capture(&snapshot, None, 1);
        let mut kept = Value::Null;
        assert!(projection::update_inputs(&mut kept, &first, 0).unwrap());
        let listed = &first.navigator.notices;
        assert!(listed.revision > 0);
        let frame = phone::notices_frame(&PhoneNotices::project(
            &listed.value,
            &project(&kept, "test-node"),
        ));
        assert_eq!(frame["needs_you"], 1);
        let places: Vec<(&Value, &Value)> = frame["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| (&item["place"]["id"], &item["group"]))
            .collect();
        assert_eq!(
            places,
            [
                (&json!("m1"), &json!("needs_you")),
                (&json!("once"), &json!("done"))
            ]
        );

        snapshot.navigator.agent_scope.overview_needs_you = 7;
        let counted = hide_core::RestSections::capture(&snapshot, Some(&first), 2);
        assert!(
            !projection::update_inputs(&mut kept, &counted, 1).unwrap(),
            "a count moves no phone input"
        );
        assert!(counted.navigator.notices.revision <= 1, "nor the list");
    }

    #[test]
    fn a_phones_held_queue_keeps_one_per_agent_and_at_most_eight() {
        let at = std::time::Instant::now();
        let notice = |tag: &str, title: &str| outgoing(json!({"tag": tag, "title": title}), None);
        let titles = |held: &VecDeque<Held>| -> Vec<String> {
            held.iter()
                .map(|held| held.notice.payload["title"].as_str().unwrap().to_owned())
                .collect()
        };
        let mut held = VecDeque::new();
        hold_in(&mut held, notice("a", "first"), at);
        hold_in(&mut held, notice("b", "other"), at);
        hold_in(&mut held, notice("a", "newer"), at);
        assert_eq!(
            titles(&held),
            ["other", "newer"],
            "a newer notice replaces the tag's older one"
        );
        for number in 0..12 {
            hold_in(
                &mut held,
                notice(&format!("t{number}"), &format!("n{number}")),
                at,
            );
        }
        assert_eq!(held.len(), HELD_PER_PHONE, "past the cap the oldest go");
        assert_eq!(
            titles(&held),
            ["n4", "n5", "n6", "n7", "n8", "n9", "n10", "n11"]
        );
    }

    #[test]
    fn a_held_notice_is_dropped_after_sixty_seconds_and_not_before() {
        let at = std::time::Instant::now();
        let second = Duration::from_secs(1);
        assert!(!held_expired(at, at));
        assert!(
            !held_expired(at, at + HELD_MAX_AGE),
            "exactly sixty seconds still goes out"
        );
        assert!(held_expired(at, at + HELD_MAX_AGE + second));
        // A clock that did not move forward never expires one.
        assert!(!held_expired(at + HELD_MAX_AGE * 2, at));
    }

    /// Two changes that arrive before a pass starts are one pass, a pass that
    /// already read them leaves nothing for the next, and a forced pass runs
    /// whatever is owed. A start owes the first pass.
    #[test]
    fn changes_before_a_pass_cost_one_pass_and_a_forced_pass_always_runs() {
        let mut owed = PassOwed(true);
        owed.owe();
        assert!(owed.take(false), "the first pass runs");
        assert!(!owed.take(false), "the second read nothing new");
        assert!(owed.take(true), "a forced pass asks Tailscale again");
        assert!(!owed.take(false), "a forced pass settles the debt it read");
        owed.owe();
        assert!(owed.take(false), "a change after a pass owes another");
    }

    fn projected(group: &str, demand: &str) -> Projection {
        project(
            &json!({
                "navigator": {
                    "agents": [{
                        "pane_id": "w1:p1", "group": group, "mark": "going",
                        "identity_label": "Add a dark mode switch", "agent_kind": "claude",
                        "changed_at_unix_ms": 1_790_000_000_000_u64, "status_code": "idle",
                        "demand": demand,
                    }],
                    "workspaces": [{"label": "my-app", "is_git": true, "checkouts": [
                        {"label": "main", "branch": "main", "tabs": [{"panes": [{"id": "w1:p1"}]}]},
                    ]}],
                    "devices": [{"id": "node", "label": null}],
                },
            }),
            "node",
        )
    }

    fn turn_list(current: &Projection) -> hide_core::agent_state::push::TurnList {
        hide_core::agent_state::push::TurnList::of(
            current,
            &Default::default(),
            &Default::default(),
        )
    }

    /// A notifier with nothing rung and nothing saved.
    fn notifier() -> crate::notifier::Notifier {
        crate::notifier::Notifier::new(crate::notifier::Rung::in_memory())
    }

    /// What one pass of the notifier hands each side once its batch's
    /// moment is up: the phones' rings, and whether a desktop frame went out.
    fn pass(
        notices: &mut crate::notifier::Notifier,
        phone_mode: Option<PushMode>,
        desktop: &DesktopNotices,
        current: &Projection,
    ) -> (usize, bool) {
        let mut frames = desktop.subscribe();
        let at = std::time::Instant::now();
        let list = turn_list(current);
        let phones = [at, at + crate::notifier::SETTLE]
            .into_iter()
            .filter_map(|at| notice_pass(notices, phone_mode, desktop, &list, true, at, now_ms()))
            .map(|judged| judged.rings.len())
            .sum();
        (phones, frames.try_recv().is_ok())
    }

    /// A computer of this build that takes every notice it is handed.
    struct Taking;
    impl crate::desktop_notices::Computers for Taking {
        fn tell(&self, _: &str, _: hide_peer::protocol::core::CoreMessage) -> bool {
            true
        }

        fn reads_lines(&self, _: &str) -> bool {
            true
        }
    }

    fn in_use() -> hide_core::notice_place::Seat {
        hide_core::notice_place::Seat {
            input: Some(std::time::Duration::ZERO),
            shows: true,
            phone: None,
        }
    }

    /// PRD device-connect-iroh B71: while another computer is the place the
    /// phones rest, and a line that computer did not take in time is the
    /// phones' at once, on the timer alone.
    #[test]
    fn a_line_the_other_computer_did_not_take_reaches_the_phones() {
        let mut notices = notifier();
        let desktop = DesktopNotices::new();
        desktop.set_computers(Arc::new(Taking));
        desktop.peer_seat("macbook", in_use());
        let at = std::time::Instant::now();
        let mut judge = |current: &Projection, at| {
            notice_pass(
                &mut notices,
                Some(PushMode::AppClosed),
                &desktop,
                &turn_list(current),
                true,
                at,
                now_ms(),
            )
            .map(|judged| judged.rings.len())
        };
        assert_eq!(judge(&projected("working", "none"), at), None);
        let waiting = projected("needs_you", "approval");
        assert_eq!(judge(&waiting, at), None, "the batch waits its moment");
        let rang = at + crate::notifier::SETTLE;
        assert_eq!(judge(&waiting, rang), None, "the computer has the notice");
        let late = rang + hide_core::notice_place::TAKEN_WITHIN;
        assert_eq!(desktop.next_due(), Some(late));
        assert_eq!(judge(&waiting, late), Some(1));
        assert_eq!(judge(&waiting, late), None, "sent once");
    }

    /// A line answered in the same pass as the other computer's timeout is
    /// withdrawn there and handed to no one: not this machine, not the
    /// phones (structure review of 2026-12-04).
    #[test]
    fn a_line_answered_as_the_other_computer_times_out_goes_nowhere() {
        let mut notices = notifier();
        let desktop = DesktopNotices::new();
        desktop.set_computers(Arc::new(Taking));
        desktop.peer_seat("macbook", in_use());
        let at = std::time::Instant::now();
        let mut judge = |current: &Projection, at| {
            notice_pass(
                &mut notices,
                Some(PushMode::AppClosed),
                &desktop,
                &turn_list(current),
                true,
                at,
                now_ms(),
            )
        };
        let working = projected("working", "none");
        assert!(judge(&working, at).is_none());
        let waiting = projected("needs_you", "approval");
        assert!(judge(&waiting, at).is_none());
        let rang = at + crate::notifier::SETTLE;
        assert!(
            judge(&waiting, rang).is_none(),
            "the computer has the notice"
        );
        let late = rang + hide_core::notice_place::TAKEN_WITHIN;
        let judged = judge(&working, late);
        assert!(
            judged.as_ref().is_none_or(|judged| judged.rings.is_empty()),
            "an answered line is sent nowhere: {:?}",
            judged.map(|judged| judged.rings.len())
        );
        assert_eq!(desktop.next_due(), None, "and is no longer waited on");
    }

    /// Rule 5 on every hand-over: a batch another computer did not take is
    /// recorded at each place it goes next, the next computer, this machine
    /// or the phones, with its true size and its age as of then.
    #[test]
    fn a_notice_not_taken_is_recorded_wherever_it_goes_next() {
        use crate::notifier::SENT;
        let sends = |run: &mut dyn FnMut()| {
            SENT.with(|sent| sent.borrow_mut().clear());
            run();
            SENT.with(|sent| std::mem::take(&mut *sent.borrow_mut()))
                .into_iter()
                .map(|record| {
                    (
                        record["channel"].as_str().unwrap().to_owned(),
                        record["batch"].as_u64().unwrap(),
                        record["age_ms"].as_u64(),
                    )
                })
                .collect::<Vec<_>>()
        };
        // Next goes: another computer, this machine, the phones.
        for next in ["computer", "desktop", "phone"] {
            let mut notices = notifier();
            let desktop = DesktopNotices::new();
            desktop.set_computers(Arc::new(Taking));
            desktop.peer_seat("macbook", in_use());
            if next == "computer" {
                desktop.peer_seat(
                    "windows",
                    hide_core::notice_place::Seat {
                        input: Some(std::time::Duration::from_secs(30)),
                        ..in_use()
                    },
                );
            }
            let at = std::time::Instant::now();
            let unix_ms = now_ms();
            let mut judge = |current: &Projection, at, unix_ms| {
                notice_pass(
                    &mut notices,
                    Some(PushMode::AppClosed),
                    &desktop,
                    &turn_list(current),
                    true,
                    at,
                    unix_ms,
                )
            };
            judge(&roots(2, 0), at, unix_ms);
            judge(&roots(2, 2), at, unix_ms);
            let rang = at + crate::notifier::SETTLE;
            let first = sends(&mut || {
                judge(&roots(2, 2), rang, unix_ms + 3_000);
            });
            assert_eq!(first.len(), 1, "{next}: {first:?}");
            assert_eq!((first[0].0.as_str(), first[0].1), ("computer", 2));
            let age = first[0].2.expect("the lines' age");
            if next == "desktop" {
                desktop.set(7, true);
                desktop.activity(7, true);
            }
            let late = rang + hide_core::notice_place::TAKEN_WITHIN;
            let retried = sends(&mut || {
                judge(&roots(2, 2), late, unix_ms + 8_000);
            });
            assert_eq!(
                retried,
                [(
                    next.to_owned(),
                    2,
                    Some(age + hide_core::notice_place::TAKEN_WITHIN.as_millis() as u64)
                )],
                "{next}"
            );
        }
    }

    /// A computer that comes and is used becomes the place.
    fn comes(desktop: &DesktopNotices, place: &str) -> Option<PushMode> {
        match place {
            "computer" => desktop.peer_seat("macbook", in_use()),
            "window" => {
                desktop.set(7, true);
                desktop.activity(7, true);
            }
            _ => return Some(PushMode::AppClosed),
        }
        None
    }

    /// What each pass of a notifier told, as `(channel, lines)`.
    struct Told {
        notices: crate::notifier::Notifier,
        desktop: DesktopNotices,
        started: std::time::Instant,
    }

    impl Told {
        fn new(notices: crate::notifier::Notifier) -> Self {
            let desktop = DesktopNotices::new();
            desktop.set_computers(Arc::new(Taking));
            Self {
                notices,
                desktop,
                started: std::time::Instant::now(),
            }
        }

        fn pass(
            &mut self,
            phone: Option<PushMode>,
            rows: &Projection,
            at: std::time::Instant,
        ) -> Vec<(String, u64)> {
            self.pass_list(phone, &turn_list(rows), at)
        }

        fn pass_list(
            &mut self,
            phone: Option<PushMode>,
            list: &hide_core::agent_state::push::TurnList,
            at: std::time::Instant,
        ) -> Vec<(String, u64)> {
            use crate::notifier::SENT;
            SENT.with(|sent| sent.borrow_mut().clear());
            let (notices, desktop) = (&mut self.notices, &self.desktop);
            let unix_ms = 1_790_000_000_000 + at.duration_since(self.started).as_millis() as u64;
            notice_pass(notices, phone, desktop, list, true, at, unix_ms);
            SENT.with(|sent| std::mem::take(&mut *sent.borrow_mut()))
                .into_iter()
                .map(|record| {
                    let channel = record["channel"].as_str().unwrap().to_owned();
                    (channel, record["batch"].as_u64().unwrap())
                })
                .collect()
        }
    }

    /// Lines that enter while no computer, window or phone can take a notice
    /// ring together, once, for the first that comes, whichever it is; one
    /// answered meanwhile rings nothing.
    #[test]
    fn lines_with_nowhere_to_go_ring_once_for_the_first_place_that_comes() {
        for (place, channel) in [
            ("computer", "computer"),
            ("window", "desktop"),
            ("phone", "phone"),
        ] {
            let mut told = Told::new(notifier());
            let at = std::time::Instant::now();
            let settle = crate::notifier::SETTLE;
            told.pass(None, &rows(&[]), at);
            let three = rows(&[("w1:p1", Some(5)), ("w1:p2", Some(5)), ("w1:p3", Some(5))]);
            assert_eq!(told.pass(None, &three, at), []);
            assert_eq!(told.pass(None, &three, at + settle), [], "{place}: nowhere");
            assert_eq!(told.notices.next_due(), None, "{place}: it waits, unasked");
            let two = rows(&[("w1:p1", Some(5)), ("w1:p2", Some(5)), ("w1:p3", None)]);
            assert_eq!(told.pass(None, &two, at + settle * 2), []);

            let came = at + settle * 20;
            let phone = comes(&told.desktop, place);
            assert_eq!(told.pass(phone, &two, came), []);
            assert_eq!(told.notices.next_due(), Some(came + settle));
            let rang = told.pass(phone, &two, came + settle);
            assert_eq!(rang, [(channel.to_owned(), 2)], "{place}");
            told.desktop.answered("macbook", 0, true);
            for later in [came + settle * 2, came + settle * 3] {
                assert_eq!(told.pass(phone, &two, later), [], "{place}: once");
            }
        }
    }

    /// A computer whose window shows no notices is no place, and neither is
    /// one of an older build for a line it cannot read: the line waits on for
    /// one that can take it.
    #[test]
    fn a_computer_that_cannot_show_a_line_is_no_place_for_it() {
        use hide_core::agent_state::push::{OwnAsks, TurnList};
        let mission = |since: Option<u64>| {
            let asks = since.map(|since| json!({"kind": "decision", "since_unix_ms": since}));
            let asks: Vec<Value> = asks.into_iter().collect();
            let rest = json!({
                "navigator": {"agents": [], "agent_scope": {
                    "mission_asks": if asks.is_empty() { json!([]) } else { json!(["mission-1"]) },
                }},
                "missions": {"items": [{
                    "id": "mission-1", "title": "Ship it", "device_id": "node", "status": "running",
                    "decision": "Merge now?", "asks": asks, "nodes": [], "created_at_unix_ms": 1,
                    "question": {"key": 4, "options": ["merge", "wait"], "recommend": 1, "asked_at_unix_ms": 1},
                    "conductor": {"pane_id": "w1:p1", "name": "Conductor", "agent_kind": "claude",
                        "present": true, "takes_answers": true},
                }]},
            });
            TurnList::of(&rows(&[]), &Default::default(), &OwnAsks::read(&rest, None))
        };
        let silent = hide_core::notice_place::Seat {
            shows: false,
            ..in_use()
        };
        for (older, seat) in [(false, silent), (true, in_use())] {
            let mut told = Told::new(notifier());
            told.desktop = DesktopNotices::new();
            let computer = Arc::new(Recording {
                older,
                ..Recording::default()
            });
            told.desktop.set_computers(computer.clone());
            told.desktop.peer_seat("macbook", seat);
            let at = std::time::Instant::now();
            let settle = crate::notifier::SETTLE;
            told.pass_list(None, &mission(None), at);
            for pass in 0..5 {
                let none = told.pass_list(None, &mission(Some(5)), at + settle * pass);
                assert_eq!(none, [], "older {older}, pass {pass}");
                told.desktop.peer_seat("macbook", seat);
            }
            assert_eq!(computer.notices(), []);

            comes(&told.desktop, "window");
            let came = at + settle * 6;
            let mut rang = told.pass_list(None, &mission(Some(5)), came);
            rang.extend(told.pass_list(None, &mission(Some(5)), came + settle));
            assert_eq!(rang, [("desktop".to_owned(), 1)], "older {older}");
            let after = told.pass_list(None, &mission(Some(5)), came + settle * 2);
            assert_eq!(after, []);
        }
    }

    /// What waited for a place longer than a moment is old news for whoever
    /// comes back: it never rings, and what came after it still does.
    #[test]
    fn a_line_that_waited_for_a_place_too_long_never_rings() {
        let mut told = Told::new(notifier());
        let at = std::time::Instant::now();
        let long = crate::notifier::VANISHED_TTL;
        told.pass(None, &rows(&[]), at);
        let old = rows(&[("w1:p1", Some(5)), ("w1:p2", Some(5)), ("w1:p3", None)]);
        told.pass(None, &old, at);
        // A line that waits asks something new: that ask has a time of its own.
        let all = rows(&[("w1:p1", Some(5)), ("w1:p2", Some(9)), ("w1:p3", Some(9))]);
        told.pass(None, &all, at + long);

        let phone = comes(&told.desktop, "phone");
        let settle = crate::notifier::SETTLE;
        assert_eq!(told.pass(phone, &all, at + long), []);
        let rang = told.pass(phone, &all, at + long + settle);
        assert_eq!(rang, [("phone".to_owned(), 2)], "what is new alone");
        assert_eq!(told.pass(phone, &all, at + long + settle * 2), []);
        let asked_again = rows(&[("w1:p1", Some(12)), ("w1:p2", Some(9)), ("w1:p3", Some(9))]);
        told.pass(phone, &asked_again, at + long + settle * 3);
        let rang = told.pass(phone, &asked_again, at + long + settle * 4);
        assert_eq!(rang, [("phone".to_owned(), 1)], "a new ask is news");
    }

    /// A notice the one computer in use said it did not show, with no phone
    /// paired, went nowhere either: it rings once more when that computer is
    /// back. One it said nothing of may have shown, and never rings twice.
    #[test]
    fn a_notice_refused_with_no_other_place_rings_again_and_an_unanswered_one_never() {
        for refused in [true, false] {
            let mut told = Told::new(notifier());
            let at = std::time::Instant::now();
            let settle = crate::notifier::SETTLE;
            let took = hide_core::notice_place::TAKEN_WITHIN;
            comes(&told.desktop, "computer");
            told.pass(None, &rows(&[]), at);
            let one = rows(&[("w1:p1", Some(5))]);
            told.pass(None, &one, at);
            let handed = [("computer".to_owned(), 1)];
            assert_eq!(told.pass(None, &one, at + settle), handed);
            if refused {
                told.desktop.answered("macbook", 0, false);
            }
            told.pass(None, &one, at + settle + took);

            comes(&told.desktop, "computer");
            let back = at + settle * 6;
            let mut rang = told.pass(None, &one, back);
            rang.extend(told.pass(None, &one, back + settle));
            assert_eq!(rang.len(), usize::from(refused), "refused: {refused}");
            told.desktop.answered("macbook", 1, true);
            assert_eq!(told.pass(None, &one, back + settle * 9), [], "once");
        }
    }

    /// Whoever could be told and left is waited for a moment: the follower
    /// goes on, a start after them included, and past it rests, after which
    /// what stands is taken as rung. Where no one ever could be told it rests
    /// from the start.
    #[tokio::test]
    async fn the_follower_waits_a_moment_for_whoever_left() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let start = || test_mobile(directory.path(), &gate);
        let mobile = start();
        assert!(!mobile.follower_active(), "no one from the start");
        mobile.config.desktop.set(7, true);
        assert!(mobile.follower_active());
        let now = std::time::Instant::now();
        let read = |mobile: &Mobile| {
            let mut inner = mobile.lock();
            inner.notices.observe(&turn_list(&rows(&[])), now, now_ms());
            inner.notices.save().expect("a write owed").run();
        };
        read(&mobile);
        mobile.config.desktop.set(7, false);
        assert!(mobile.follower_active(), "they are waited for");

        let mobile = start();
        assert!(mobile.follower_active_at(now), "by the next Hide too");
        read(&mobile);
        assert!(!mobile.follower_active_at(now + crate::notifier::VANISHED_TTL));
        mobile.withdraw_waiting();
        mobile.lock().notices.save().expect("a write owed").run();
        assert!(!mobile.follower_active());
        assert!(!start().follower_active(), "and by no Hide after it");
    }

    /// Another computer that records what it is told, of a build that reads
    /// no batch when `older`, and can be reached while `reachable`.
    #[derive(Default)]
    struct Recording {
        told: std::sync::Mutex<Vec<(String, hide_peer::protocol::core::CoreMessage)>>,
        unreachable: std::sync::atomic::AtomicBool,
        older: bool,
    }
    impl crate::desktop_notices::Computers for Recording {
        fn tell(&self, key: &str, message: hide_peer::protocol::core::CoreMessage) -> bool {
            if self.unreachable.load(std::sync::atomic::Ordering::SeqCst) {
                return false;
            }
            self.told.lock().unwrap().push((key.to_owned(), message));
            true
        }

        fn reads_lines(&self, _: &str) -> bool {
            !self.older
        }
    }
    impl Recording {
        /// The tags each computer was told to close since the last look.
        fn clears(&self) -> Vec<(String, Vec<String>)> {
            std::mem::take(&mut *self.told.lock().unwrap())
                .into_iter()
                .filter_map(|(key, message)| match message {
                    hide_peer::protocol::core::CoreMessage::NoticeClear { tags } => {
                        Some((key, tags))
                    }
                    _ => None,
                })
                .collect()
        }

        /// The ids and tags of the notices handed since the last look.
        fn notices(&self) -> Vec<(u64, String)> {
            std::mem::take(&mut *self.told.lock().unwrap())
                .into_iter()
                .filter_map(|(_, message)| match message {
                    hide_peer::protocol::core::CoreMessage::Notice { id, notice, .. } => {
                        Some((id, notice.tag()))
                    }
                    _ => None,
                })
                .collect()
        }
    }

    /// Root agents `(pane, asks since)`: a row with `Some` waits on the
    /// operator on an ask of that moment, one with `None` is answered.
    fn rows(of: &[(&str, Option<u64>)]) -> Projection {
        let agents: Vec<Value> = of
            .iter()
            .map(|(pane, since)| {
                json!({
                    "pane_id": pane, "group": if since.is_some() { "needs_you" } else { "working" },
                    "mark": "going", "identity_label": format!("Task {pane}"), "agent_kind": "claude",
                    "changed_at_unix_ms": since.unwrap_or(1), "status_code": "idle",
                    "demand": if since.is_some() { "approval" } else { "none" },
                })
            })
            .collect();
        let panes: Vec<Value> = of.iter().map(|(pane, _)| json!({"id": pane})).collect();
        project(
            &json!({"navigator": {"agents": agents,
                "workspaces": [{"label": "my-app", "is_git": true, "checkouts": [
                    {"label": "main", "branch": "main", "tabs": [{"panes": panes}]}]}],
                "devices": [{"id": "node", "label": null}]}}),
            "node",
        )
    }

    /// An older computer uses the same display tag for a batch led by A
    /// and for A alone. Its one clear waits until no standing notice on
    /// that computer uses the tag.
    #[test]
    fn a_legacy_peer_receives_one_clear_after_the_last_notice_under_its_tag_ends() {
        let mut notices = notifier();
        let desktop = DesktopNotices::new();
        let computer = Arc::new(Recording {
            older: true,
            ..Recording::default()
        });
        desktop.set_computers(Arc::clone(&computer) as Arc<dyn crate::desktop_notices::Computers>);
        desktop.peer_seat("macbook", in_use());
        let at = std::time::Instant::now();
        let mut judge = |current: &Projection, at| {
            notice_pass(
                &mut notices,
                None,
                &desktop,
                &turn_list(current),
                true,
                at,
                now_ms(),
            )
        };
        judge(&rows(&[]), at);
        judge(&rows(&[("w1:p1", Some(5)), ("w1:p2", Some(5))]), at);
        judge(
            &rows(&[("w1:p1", Some(5)), ("w1:p2", Some(5))]),
            at + crate::notifier::SETTLE,
        );
        let sent = computer.notices();
        assert_eq!(
            sent.iter().map(|(_, tag)| tag.as_str()).collect::<Vec<_>>(),
            ["node|w1:p1"],
            "the batch as its first line"
        );
        desktop.answered("macbook", sent[0].0, true);
        desktop.peer_seat("macbook", in_use());

        let later = at + crate::notifier::SETTLE * 2;
        judge(&rows(&[("w1:p1", Some(8)), ("w1:p2", Some(5))]), later);
        judge(
            &rows(&[("w1:p1", Some(8)), ("w1:p2", Some(5))]),
            later + crate::notifier::SETTLE,
        );
        let sent = computer.notices();
        assert_eq!(
            sent.iter().map(|(_, tag)| tag.as_str()).collect::<Vec<_>>(),
            ["node|w1:p1"],
            "A alone"
        );
        desktop.answered("macbook", sent[0].0, true);
        assert_eq!(computer.clears(), []);

        let end = later + crate::notifier::SETTLE * 2;
        judge(&rows(&[("w1:p1", Some(8)), ("w1:p2", None)]), end);
        assert_eq!(
            computer.clears(),
            [],
            "B's answer ends the batch, not A's newer notice"
        );
        judge(
            &rows(&[("w1:p1", None), ("w1:p2", None)]),
            end + crate::notifier::SETTLE,
        );
        assert_eq!(
            computer.clears(),
            [("macbook".to_owned(), vec!["node|w1:p1".to_owned()])]
        );

        judge(
            &rows(&[("w1:p1", None), ("w1:p2", None)]),
            end + crate::notifier::SETTLE * 2,
        );
        assert_eq!(computer.clears(), []);
        assert_eq!(computer.notices(), []);
    }

    /// `count` root agents of one project, the first `asking` of them
    /// waiting on the operator.
    fn roots(count: usize, asking: usize) -> Projection {
        let agents: Vec<Value> = (0..count)
            .map(|index| {
                let asks = index < asking;
                json!({
                    "pane_id": format!("w1:p{index}"),
                    "group": if asks { "needs_you" } else { "working" }, "mark": "going",
                    "identity_label": format!("Task {index}"), "agent_kind": "claude",
                    "changed_at_unix_ms": 1_790_000_000_000_u64, "status_code": "idle",
                    "demand": if asks { "approval" } else { "none" },
                })
            })
            .collect();
        let panes: Vec<Value> = (0..count)
            .map(|index| json!({"id": format!("w1:p{index}")}))
            .collect();
        project(
            &json!({
                "navigator": {
                    "agents": agents,
                    "workspaces": [{"label": "my-app", "is_git": true, "checkouts": [
                        {"label": "main", "branch": "main", "tabs": [{"panes": panes}]},
                    ]}],
                    "devices": [{"id": "node", "label": null}],
                },
            }),
            "node",
        )
    }

    /// PRD device-connect-iroh B71 at the hand-over's cap: while another
    /// computer is in use and holds every notice computers may be handed,
    /// one more line is the phones' and is sent once though the phones
    /// rest; a notice of the ordinary kind is still held back there.
    #[tokio::test]
    async fn a_line_no_computer_can_be_handed_reaches_the_phones_though_one_is_in_use() {
        use crate::desktop_notices::MAX_HANDED;
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = test_mobile_with(directory.path(), &gate, Arc::new(DesktopNotices::new()));
        let desktop = &mobile.config.desktop;
        desktop.set_computers(Arc::new(Taking));
        desktop.peer_seat("macbook", in_use());
        let at = std::time::Instant::now();
        let full = roots(MAX_HANDED, MAX_HANDED);
        for agent in full.agents() {
            let key = AgentKey {
                device_id: agent.device_id.clone(),
                pane_id: agent.pane_id.clone(),
            };
            let notice = hide_core::agent_state::push::agent_notice(&key, agent);
            assert!(matches!(
                desktop.ring(&ringing(&notice, &notice), at),
                crate::desktop_notices::Placed::Computer { .. }
            ));
        }
        let judge = |current: &Projection, at| {
            let mut inner = mobile.lock();
            notice_pass(
                &mut inner.notices,
                Some(PushMode::AppClosed),
                desktop,
                &turn_list(current),
                true,
                at,
                now_ms(),
            )
        };
        assert_eq!(judge(&roots(MAX_HANDED + 1, 0), at), None);
        let over = roots(MAX_HANDED + 1, 1);
        assert_eq!(judge(&over, at), None);
        let judged = judge(&over, at + crate::notifier::SETTLE).expect("one more line");
        assert!(desktop.rests_phone(), "the computer is still in use");
        assert_eq!(judged.rings.len(), 1);
        let ring = &judged.rings[0];
        assert!(ring.placed);
        assert_eq!(ring.notice.key.pane_id, "w1:p0");
        assert_eq!(
            judge(&over, at + crate::notifier::SETTLE),
            None,
            "sent once"
        );

        // The send boundary, where the phones' rest is asked again: the
        // placed notice goes, and one of the ordinary kind does not.
        let job = |placed| Job {
            phone_id: "phone".to_owned(),
            route: Route::App,
            notice: Outgoing {
                payload: tagged(&ring.notice.key.tag()),
                notice_key: None,
                generation: Some(mobile.lock().live.stamp(ring.notice.key.tag())),
                placed,
            },
        };
        assert_eq!(
            mobile.send_jobs(vec![job(false)], "mailto:hide@localhost"),
            Vec::<Handoff>::new()
        );
        assert_eq!(
            mobile.send_jobs(vec![job(true)], "mailto:hide@localhost"),
            [Handoff::Tried]
        );
    }

    /// PRD device-connect-iroh B59, mission-126: a new line rings in one
    /// place, the computer while someone uses it and its window shows
    /// notices, and the phones otherwise; the phones that never rest
    /// (`PushMode::Always`) are rung beside the computer.
    #[test]
    fn a_new_line_rings_in_one_place() {
        for (phone, desktop_on, in_use) in [
            (Some(PushMode::AppClosed), true, true),
            (Some(PushMode::AppClosed), true, false),
            (Some(PushMode::AppClosed), false, true),
            (Some(PushMode::Always), true, true),
            (None, true, true),
            (None, true, false),
            (None, false, false),
        ] {
            let label = format!("phone {phone:?}, desktop {desktop_on}, in use {in_use}");
            let mut notices = notifier();
            let desktop = DesktopNotices::new();
            desktop.set(1, desktop_on);
            desktop.activity(1, in_use);
            assert_eq!(
                pass(&mut notices, phone, &desktop, &projected("working", "none")),
                (0, false),
                "{label}: the first read only seeds"
            );
            let here = desktop_on && in_use;
            let phones = phone.is_some() && (!here || phone == Some(PushMode::Always));
            assert_eq!(
                pass(
                    &mut notices,
                    phone,
                    &desktop,
                    &projected("needs_you", "approval")
                ),
                (usize::from(phones), here),
                "{label}: a new line rings in one place"
            );
        }
    }

    /// An old snapshot cannot ring for a retired request.
    #[test]
    fn a_connection_request_never_reaches_a_phone() {
        let request = hide_core::agent_state::push::OwnAsks::read(
            &json!({"navigator": {"agent_scope": {"connection_requests": [
                {"id": "r1", "line": "r1", "name": "claude-code", "since_unix_ms": 1},
            ]}}}),
            None,
        );
        let lists = [hide_core::agent_state::push::OwnAsks::default(), request].map(|own| {
            hide_core::agent_state::push::TurnList::of(
                &projected("working", "none"),
                &PhoneBots::default(),
                &own,
            )
        });
        for in_use in [true, false] {
            let mut notices = notifier();
            let desktop = DesktopNotices::new();
            desktop.set(1, true);
            desktop.activity(1, in_use);
            let mut frames = desktop.subscribe();
            let at = std::time::Instant::now();
            let mut pass = |list, at| {
                notice_pass(
                    &mut notices,
                    Some(PushMode::Always),
                    &desktop,
                    list,
                    true,
                    at,
                    now_ms(),
                )
            };
            assert!(pass(&lists[0], at).is_none(), "the first read only seeds");
            assert!(pass(&lists[1], at).is_none());
            assert!(
                pass(&lists[1], at + crate::notifier::SETTLE).is_none(),
                "in use {in_use}: no phone is rung"
            );
            assert!(frames.try_recv().is_err());
        }
    }

    /// mission-126: someone steps away from the computer that showed a
    /// line; the phones are rung only for lines that come after, never for
    /// the one already shown, and the computer's notice closes when the
    /// line leaves.
    #[test]
    fn after_stepping_away_only_new_lines_reach_the_phones() {
        let mut notices = notifier();
        let desktop = DesktopNotices::new();
        desktop.set(1, true);
        desktop.activity(1, true);
        let phone = Some(PushMode::AppClosed);
        assert_eq!(
            pass(&mut notices, phone, &desktop, &roots(2, 0)),
            (0, false)
        );
        assert_eq!(
            pass(&mut notices, phone, &desktop, &roots(2, 1)),
            (0, true),
            "shown on the computer in use"
        );
        desktop.activity(1, false);
        assert_eq!(
            pass(&mut notices, phone, &desktop, &roots(2, 1)),
            (0, false),
            "the line already shown is not sent again"
        );
        assert_eq!(
            pass(&mut notices, phone, &desktop, &roots(2, 2)),
            (1, false),
            "a new line is the phones'"
        );
        let (_, closed) = pass(&mut notices, phone, &desktop, &roots(2, 0));
        assert!(closed, "the computer's notice closes when its line leaves");
    }

    /// Notices start again once the follower restarts: what stood when it
    /// stopped is seeded, not told, on every side.
    #[test]
    fn a_reset_notifier_seeds_what_stands_and_rings_what_comes_after() {
        let mut notices = notifier();
        let desktop = DesktopNotices::default();
        desktop.set(1, true);
        desktop.activity(1, true);
        let waiting = projected("needs_you", "approval");
        pass(&mut notices, None, &desktop, &projected("working", "none"));
        notices.reset();
        let phone = Some(PushMode::Always);
        assert_eq!(pass(&mut notices, phone, &desktop, &waiting), (0, false));
        assert_eq!(pass(&mut notices, phone, &desktop, &waiting), (0, false));
        let (_, cleared) = pass(&mut notices, phone, &desktop, &projected("seen", "none"));
        assert!(cleared, "a line seeded is still closed when it leaves");
    }

    fn tagged(tag: &str) -> Value {
        json!({"tag": tag, "state": "needs_you", "title": tag})
    }

    /// A notice on its way that the place rule did not give the phones.
    fn outgoing(payload: Value, generation: Option<u64>) -> Outgoing {
        Outgoing {
            payload,
            generation,
            notice_key: None,
            placed: false,
        }
    }

    fn closed(tag: &str) -> BTreeSet<AgentKey> {
        let (device_id, pane_id) = tag.split_once('|').unwrap();
        BTreeSet::from([AgentKey {
            device_id: device_id.to_owned(),
            pane_id: pane_id.to_owned(),
        }])
    }

    /// The worker's own check: a job made before its root stopped waiting is
    /// withdrawn when its turn to go comes, and the root's next wait, which
    /// reuses the tag, is not taken for it.
    #[tokio::test]
    async fn a_job_of_a_closed_wait_is_withdrawn_and_the_next_wait_of_its_root_goes() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = test_mobile(directory.path(), &gate);
        let tag = "node|w1:p1";
        let first = mobile.lock().live.stamp(tag.to_owned());
        Mobile::close_waiting(&mut mobile.lock(), &closed(tag));
        let second = mobile.lock().live.stamp(tag.to_owned());
        let job = |generation| Job {
            phone_id: "phone".to_owned(),
            route: Route::App,
            notice: outgoing(tagged(tag), Some(generation)),
        };
        assert_eq!(
            mobile.send_jobs(vec![job(first), job(second)], "mailto:hide@localhost"),
            [Handoff::Withdrawn, Handoff::Tried]
        );
    }

    /// An older build's settings that say phone access was off end the
    /// phones they kept at the first start: none of their credentials lets a
    /// phone in, and the switch leaves the file, so a phone paired after it
    /// stays through the next start. A file whose switch was on keeps its
    /// phones (mission-127).
    #[tokio::test]
    async fn phones_an_operator_had_switched_off_end_at_the_first_start() {
        let credential = "a".repeat(64);
        let write_phone = |state: &std::path::Path| {
            let record = json!({
                "id": "p1", "name": "iPhone", "credential_sha256": phones::credential_hash(&credential),
                "paired_at_ms": now_ms(), "last_seen_ms": now_ms(), "origin": "relay",
            });
            std::fs::write(
                store::phones_path(state),
                serde_json::to_vec(&json!({ "phones": [record] })).unwrap(),
            )
            .unwrap();
        };
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        for (enabled, method) in [
            (false, "relay"),
            (false, "tailscale"),
            (true, "relay"),
            (true, "tailscale"),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let state = directory.path().join("state");
            std::fs::create_dir_all(&state).unwrap();
            // Every field main's `MobileSettings` wrote.
            let older = json!({
                "enabled": enabled, "method": method, "last_tailnet": "mac.tailnet.ts.net",
                "relay_keys": null, "push_mode": "always", "serve": null, "vapid_pkcs8": null,
            });
            std::fs::write(
                store::settings_path(&state),
                serde_json::to_vec(&older).unwrap(),
            )
            .unwrap();
            write_phone(&state);
            let mobile = test_mobile(directory.path(), &gate);
            assert_eq!(mobile.authenticate(&credential).is_ok(), enabled, "{older}");
            assert_eq!(mobile.lock().phones.all().count(), usize::from(enabled));
            let saved: Value =
                serde_json::from_slice(&std::fs::read(store::settings_path(&state)).unwrap())
                    .unwrap();
            assert_eq!(saved.get("enabled"), None, "{older}");
            assert_eq!(saved["push_mode"], "always");
            drop(mobile);
            if !enabled {
                write_phone(&state);
                let again = test_mobile(directory.path(), &gate);
                assert!(again.authenticate(&credential).is_ok());
            }
        }
    }

    /// When the settings cannot be written after the switched-off phones end,
    /// the phones still end, and the switch stays off on disk, so the next
    /// start ends them again rather than letting one in.
    #[tokio::test]
    async fn switched_off_phones_end_even_when_the_settings_cannot_be_written() {
        let credential = "a".repeat(64);
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        let older = json!({ "enabled": false, "method": "relay", "push_mode": "always" });
        std::fs::write(
            store::settings_path(&state),
            serde_json::to_vec(&older).unwrap(),
        )
        .unwrap();
        let record = json!({
            "id": "p1", "name": "iPhone", "credential_sha256": phones::credential_hash(&credential),
            "paired_at_ms": now_ms(), "last_seen_ms": now_ms(), "origin": "relay",
        });
        std::fs::write(
            store::phones_path(&state),
            serde_json::to_vec(&json!({ "phones": [record] })).unwrap(),
        )
        .unwrap();
        let _refused =
            RefusedWrites::of(&[store::settings_path(&state), store::phones_path(&state)]);
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = test_mobile(directory.path(), &gate);
        assert!(mobile.authenticate(&credential).is_err());
        assert_eq!(mobile.lock().phones.all().count(), 0);
        let saved: Value =
            serde_json::from_slice(&std::fs::read(store::settings_path(&state)).unwrap()).unwrap();
        assert_eq!(saved["enabled"], false);
    }

    /// Makes store files unwritable on this test's thread until dropped.
    struct RefusedWrites;

    impl RefusedWrites {
        fn of(paths: &[std::path::PathBuf]) -> Self {
            store::REFUSED.with(|refused| refused.borrow_mut().extend_from_slice(paths));
            Self
        }
    }

    impl Drop for RefusedWrites {
        fn drop(&mut self) {
            store::REFUSED.with(|refused| refused.borrow_mut().clear());
        }
    }

    /// When the list without the switched-off phones cannot be written but
    /// the settings can, the old "off" stays on disk through every write of
    /// the settings, so the phone is refused at this start and again at the
    /// next one, which ends it on disk and only then lets the "off" go.
    #[tokio::test]
    async fn switched_off_phones_stay_refused_when_their_list_cannot_be_written() {
        let credential = "a".repeat(64);
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        let older = json!({ "enabled": false, "method": "relay", "push_mode": "always" });
        std::fs::write(
            store::settings_path(&state),
            serde_json::to_vec(&older).unwrap(),
        )
        .unwrap();
        let record = json!({
            "id": "p1", "name": "iPhone", "credential_sha256": phones::credential_hash(&credential),
            "paired_at_ms": now_ms(), "last_seen_ms": now_ms(), "origin": "relay",
        });
        let list = json!({ "phones": [record] });
        let phones_path = store::phones_path(&state);
        std::fs::write(&phones_path, serde_json::to_vec(&list).unwrap()).unwrap();
        let saved = |path: &std::path::Path| -> Value {
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
        };
        let refused = RefusedWrites::of(std::slice::from_ref(&phones_path));
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = test_mobile(directory.path(), &gate);
        let was_refused = mobile.authenticate(&credential).is_err();
        let ended_in_memory = mobile.lock().phones.all().count() == 0;
        // A later write of the settings in the same run keeps the "off".
        let keys_written = mobile.relay_keys().is_ok();
        let after_start = saved(&store::settings_path(&state));
        drop(mobile);
        drop(refused);
        assert!(was_refused);
        assert!(ended_in_memory);
        assert!(keys_written);
        assert_eq!(after_start["enabled"], false);
        assert!(after_start["vapid_pkcs8"].is_string());
        assert!(after_start["relay_keys"].is_object());
        assert_eq!(saved(&phones_path)["phones"].as_array().unwrap().len(), 1);

        let again = test_mobile(directory.path(), &gate);
        assert!(again.authenticate(&credential).is_err());
        assert_eq!(again.lock().phones.all().count(), 0);
        assert_eq!(saved(&phones_path)["phones"], json!([]));
        assert_eq!(saved(&store::settings_path(&state)).get("enabled"), None);
    }

    /// A notice held for the relay link is neither kept nor sent once its
    /// root stops waiting, whether the close comes before the hold, before
    /// the flush, or after the flush took it; a human delivery notice for the
    /// same tag carries no serial and stays through every close.
    #[tokio::test]
    async fn a_held_notice_of_a_closed_wait_is_never_sent_and_a_delivery_notice_stays() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = test_mobile(directory.path(), &gate);
        let (kept, gone) = ("node|w1:p1", "node|w1:p2");
        let kept_serial = mobile.lock().live.stamp(kept.to_owned());
        let gone_serial = mobile.lock().live.stamp(gone.to_owned());
        assert!(mobile.hold("phone", outgoing(tagged(kept), Some(kept_serial))));
        assert!(mobile.hold("phone", outgoing(tagged(gone), Some(gone_serial))));
        assert!(
            mobile.hold("other", outgoing(tagged(gone), None)),
            "a delivery notice"
        );
        // The flush has taken what is held when the root stops waiting.
        mobile.lock().live.close(gone);
        let mut flushed = mobile.flush_held().unwrap().await.unwrap();
        flushed.sort_by_key(|handoff| format!("{handoff:?}"));
        assert_eq!(
            flushed,
            [Handoff::Tried, Handoff::Tried, Handoff::Withdrawn],
            "the waiting notice and the delivery notice tried, the closed one withdrawn"
        );
        // Closed before the hold: not kept.
        assert!(!mobile.hold("phone", outgoing(tagged(gone), Some(gone_serial))));
        // Closed while held: what is held for it goes, the delivery notice stays.
        let again = mobile.lock().live.stamp(gone.to_owned());
        assert!(mobile.hold("phone", outgoing(tagged(gone), Some(again))));
        assert!(mobile.hold("other", outgoing(tagged(gone), None)));
        Mobile::close_waiting(&mut mobile.lock(), &closed(gone));
        let held = |phone: &str| -> Vec<Option<u64>> {
            mobile
                .lock()
                .held
                .get(phone)
                .map_or_else(Vec::new, |queue| {
                    queue.iter().map(|held| held.notice.generation).collect()
                })
        };
        assert_eq!((held("phone"), held("other")), (vec![], vec![None]));
        // The follower ends: every waiting notice goes, a delivery notice stays.
        let third = mobile.lock().live.stamp(kept.to_owned());
        assert!(mobile.hold("phone", outgoing(tagged(kept), Some(third))));
        mobile.withdraw_waiting();
        assert_eq!((held("phone"), held("other")), (vec![], vec![None]));
    }
}

#[cfg(test)]
mod clear_tests;
