//! Mobile: this daemon on the operator's phone (PRD mobile-companion).
//!
//! The daemon keeps listening on loopback only; the transport module
//! (`tailscale.rs`) publishes that port inside the operator's tailnet while
//! 폰에서 Hide 열기 (Settings › Devices) is on. A phone pairs with a five-minute code from the QR,
//! holds a credential of its own, and talks only over `/ws` (`phone.rs`): it
//! sees the agent list (`projection.rs`), reads and answers one pane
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
mod bots;
pub mod calls;
pub mod command;
pub mod conversation;
pub mod html_look;
pub mod looks;
pub mod page_shot;
pub mod pane;
pub mod phone;
pub mod phones;
pub mod projection;
pub mod prs;
pub mod push;
pub mod relay;
pub mod screen_ask;
pub mod start;
pub mod store;
pub mod tailscale;
pub mod uploads;

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use tokio::sync::{Notify, watch};

use crate::core::CoreHandle;
use hide_core::delivery::worker::{HumanNotice, HumanNoticeKind};
use hide_core::engine::EngineHandle;
use hide_relay_protocol::admission::PushOutcome;
use phones::{PairRefusal, Phones};
use projection::{AgentKey, PhoneAutomations, PhoneBots, PhoneMissions, PhonePrs, Projection};
use store::{
    ApnsRegistration, FcmRegistration, Method, MobileSettings, Notifications, PhoneOrigin,
    PhoneRecord, PushMode, PushSubscription, ServeRecord,
};
use tailscale::{Checklist, CliSource, CommandFailure, Ownership, StepState};

fn projection_failed(stage: &str, message: &str) {
    hide_core::diagnostic!(
        json!({"component": "hided", "kind": "mobile.projection_failed", "stage": stage, "message": message})
    );
}

/// The automations the core counts as the operator's turn: those stopped
/// for a person, oldest pause first (`navigator.agent_scope.automation_asks`,
/// PRD automations D-12), and the once ones whose run waits to be opened
/// (`automation_looks`, mission-104 O-4); the core leaves a field out while
/// it names none.
fn automation_asks(rest: &Value) -> (Vec<String>, Vec<String>) {
    let ids = |field: &str| {
        rest.pointer(&format!("/navigator/agent_scope/{field}"))
            .and_then(Value::as_array)
            .map(|ids| {
                ids.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    };
    (ids("automation_asks"), ids("automation_looks"))
}

/// How often the checklist is read again while Settings › Devices is open.
const OBSERVE_INTERVAL: Duration = Duration::from_secs(3);
/// How often the seven-day sweep runs.
const SWEEP_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// How often Mobile is reconciled with no one watching Settings › Devices:
/// while on, to expose once Tailscale is ready and to notice what changed
/// under an exposed entry (a Funnel); while off, to finish a failed removal.
const BACKGROUND_INTERVAL: Duration = Duration::from_secs(60);
/// How many input request ids per phone are remembered to refuse a repeat.
const REMEMBERED_INPUTS: usize = 64;
/// Live connections one phone may hold; a newer one closes the oldest.
const CONNECTIONS_PER_PHONE: usize = 2;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

/// Where the Mac stands with the phone.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Exposure {
    Off,
    Checking,
    Relay,
    /// A checklist step fails; the checklist says which.
    Blocked,
    /// Someone else serves port 443; hide leaves it alone.
    Foreign {
        target: String,
    },
    /// A serve command failed.
    Failed {
        step: &'static str,
        message: String,
    },
    Exposed {
        dns_name: String,
    },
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

    fn is_current(&self, payload: &Value, generation: Option<u64>) -> bool {
        generation.is_none_or(|generation| {
            payload
                .get("tag")
                .and_then(Value::as_str)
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

/// What one follower pass gives the phones ([`judge_pass`]).
#[derive(Debug, PartialEq)]
struct Judged {
    notices: Vec<push::Notice>,
    /// The roots among `notices` that are the phones' by the place rule
    /// though a computer is in use: one a computer was handed and did not
    /// take, or one no computer could be handed (PRD device-connect-iroh
    /// B71). No computer shows such a notice later, so the phones' rest
    /// does not hold it back.
    placed: BTreeSet<AgentKey>,
    /// The roots whose notices close.
    seen: BTreeSet<AgentKey>,
}

/// Withdraws the waiting notices a follower handed out when it ends, on every path (`Mobile::withdraw_waiting`).
struct WithdrawOnExit(Arc<Mobile>);

impl Drop for WithdrawOnExit {
    fn drop(&mut self) {
        self.0.withdraw_waiting();
    }
}

/// A held notice waits at most `HELD_MAX_AGE`: a flush after that drops it instead of sending a stale question.
fn held_expired(at: std::time::Instant, now: std::time::Instant) -> bool {
    now.saturating_duration_since(at) > HELD_MAX_AGE
}

struct Inner {
    settings: MobileSettings,
    phones: Phones,
    exposure: Exposure,
    checklist: Option<Checklist>,
    relay_state: relay::State,
    relay_keys: Option<Arc<relay::Keys>>,
    /// The running relay socket's push path, while it runs; the only way an
    /// iOS app phone's notice reaches Apple (`docs/RELAY_PROTOCOL.md`).
    relay_link: Option<relay::Link>,
    relay_cleanup_failure: Option<String>,
    /// Renderer connections with Settings › Devices open.
    observers: HashSet<u64>,
    /// Closes owned by each phone until transport preparation succeeds (PRD D-21).
    pending_clear: HashMap<String, BTreeSet<AgentKey>>,
    /// Notices for an iOS app phone that found no relay link, kept until one is up (`Held`).
    held: HashMap<String, VecDeque<Held>>,
    /// Which waiting root's notice is current (`LiveNotices`).
    live: LiveNotices,
    phone_notices: push::PhoneNotices,
    /// Input request ids each phone sent, and how each ended (PRD B27).
    inputs: HashMap<String, VecDeque<(String, InputState)>>,
    /// An exposed Mobile's last pass could not read Tailscale; one such miss
    /// keeps the exposure, the next one in a row drops it.
    missed_check: bool,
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
    /// settles by running. A forced pass (the observation clock, Settings
    /// opening) runs whatever is owed, because it asks Tailscale again rather
    /// than act on a change of ours.
    fn take(&mut self, forced: bool) -> bool {
        let run = forced || self.0;
        if run {
            self.0 = false;
        }
        run
    }
}

impl Inner {
    fn relay_desired(&self, network: bool) -> bool {
        self.settings.enabled
            && self.settings.method() == Method::Relay
            && self.settings.serve.is_none()
            && network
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

/// What a phone's input request id allows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reservation {
    /// A new id: write it now.
    Write,
    /// Seen before, in this state: answer from it without writing.
    Seen(InputState),
}

/// A phone on a live connection.
struct LivePhone {
    phone_id: String,
    viewing: Option<AgentKey>,
    close: Arc<Notify>,
    /// When it registered, so a phone's newest connection wins.
    since: u64,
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
    pub cli: CliSource,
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
    /// The store a phone's attached files are uploaded into: the desktop's
    /// uploads' own, with its caps, eviction and release (`uploads.rs`).
    pub attachments: Arc<crate::attachments::Attachments>,
}

pub struct Mobile {
    config: Config,
    inner: Mutex<Inner>,
    /// One reconcile at a time, so a double toggle or two startup passes
    /// converge on one serve entry (`Inner::reconcile_owed` keeps the second
    /// from running at all when the first has read the settings it was asked
    /// about).
    reconcile_lock: tokio::sync::Mutex<()>,
    origin: RwLock<Option<String>>,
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
    /// What the start sheet lists, republished when it changes.
    catalog: watch::Sender<Arc<start::Catalog>>,
    /// The core's answers to start requests, for the requests waiting on them.
    answers: watch::Sender<start::Answers>,
    starts: start::Desk,
    meta: watch::Sender<PhoneMeta>,
    live: Mutex<HashMap<u64, LivePhone>>,
    /// The agents the core was last told the phones have open
    /// (`announce_viewing`); held while the core is told, so two changes
    /// reach it in the order they happened.
    viewing_announced: Mutex<BTreeSet<String>>,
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

fn record_transport_failure(failure: &CommandFailure, step: &str) {
    hide_core::diagnostic!(json!({
        "component": "mobile_transport",
        "kind": "serve.failed",
        "step": step,
        "command": failure.command,
        "exit_code": failure.exit_code,
        "stderr": failure.stderr.chars().take(2000).collect::<String>(),
    }));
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
        settings.method = Some(settings.method());
        if settings.last_tailnet.is_none() {
            settings.last_tailnet = settings.serve.as_ref().map(|serve| serve.dns_name.clone());
        }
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
        let mut phones = Phones::load(
            store::phones_path(&config.state_dir),
            settings.last_tailnet.as_deref(),
        );
        if settings.method() == Method::Relay {
            phones.set_scope(Some(PhoneOrigin::Relay));
        }
        let exposure = if settings.enabled {
            Exposure::Checking
        } else {
            Exposure::Off
        };
        let push_mode = settings.push_mode;
        let starts = start::Desk::new({
            let desktop = Arc::clone(&config.desktop);
            move || desktop.phone_input(std::time::Instant::now())
        });
        let mobile = Arc::new(Self {
            inner: Mutex::new(Inner {
                settings,
                phones,
                exposure,
                checklist: None,
                relay_state: relay::State::Off,
                relay_keys: None,
                relay_link: None,
                relay_cleanup_failure: None,
                observers: HashSet::new(),
                pending_clear: HashMap::new(),
                held: HashMap::new(),
                live: LiveNotices::default(),
                phone_notices: push::PhoneNotices::default(),
                inputs: HashMap::new(),
                missed_check: false,
                reconcile_owed: PassOwed(true),
                paired_code: None,
                paired_notices: VecDeque::new(),
                machines: Vec::new(),
            }),
            config,
            reconcile_lock: tokio::sync::Mutex::new(()),
            origin: RwLock::new(None),
            frame: watch::channel(Arc::new(Value::Null)).0,
            projection: watch::channel(Arc::new(Projection::default())).0,
            missions: watch::channel(Arc::new(PhoneMissions::default())).0,
            prs: watch::channel(Arc::new(PhonePrs::default())).0,
            automations: watch::channel(Arc::new(PhoneAutomations::default())).0,
            bots: watch::channel(Arc::new(PhoneBots::default())).0,
            catalog: watch::channel(Arc::new(start::Catalog::default())).0,
            answers: watch::channel(Arc::new(Vec::new())).0,
            starts,
            meta: watch::channel(PhoneMeta {
                push_mode,
                ..PhoneMeta::default()
            })
            .0,
            live: Mutex::new(HashMap::new()),
            viewing_announced: Mutex::new(BTreeSet::new()),
            vapid,
            wake: Notify::new(),
            stopping: watch::channel(false).0,
            relay_change: watch::channel(0).0,
            relay_task: Mutex::new(None),
            resident_task: Mutex::new(None),
        });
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
            async move {
                tokio::join!(sweeping.sweep_loop(), opened);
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

    /// Makes the relay keys before anything needs them, while the relay is on: a notice's room, a
    /// pairing QR and the relay link all read the one pair. Called wherever Mobile starts using the
    /// relay (a start, the switch, the method), so no delivery is the first caller to make the pair.
    fn prepare_relay_keys(&self) {
        let inner = self.lock();
        if !inner.settings.enabled || inner.settings.method() != Method::Relay {
            return;
        }
        drop(inner);
        // A pair that cannot be made leaves no room for a notice, so the relay line says so
        // (`key_unavailable`, with its retry) instead of a notice failing later on its own.
        if self.relay_keys().is_err() {
            hide_core::diagnostic!(json!({
                "component": "mobile_relay", "kind": "relay.keys_unprepared",
            }));
            self.relay_state(relay::State::KeyUnavailable);
        }
    }

    fn relay_keys(&self) -> Result<Arc<relay::Keys>, ()> {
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

    fn relay_desired(&self) -> bool {
        self.lock().relay_desired(self.config.network)
    }

    fn relay_state(&self, state: relay::State) {
        let mut inner = self.lock();
        if !inner.relay_desired(self.config.network) || inner.relay_state == state {
            return;
        }
        inner.exposure = if state == relay::State::Connected {
            Exposure::Relay
        } else {
            Exposure::Checking
        };
        if state != relay::State::Connected {
            inner.phones.clear_code();
        }
        inner.relay_state = state;
        drop(inner);
        self.publish();
    }

    fn relay_changed(&self) {
        self.relay_change
            .send_modify(|generation| *generation = generation.wrapping_add(1));
    }

    /// The mac's name on the phone: its tailnet name, else the system's.
    pub fn mac_name(&self) -> Option<String> {
        let inner = self.lock();
        inner
            .checklist
            .as_ref()
            .and_then(|checklist| checklist.host_name.clone())
            .or_else(|| self.config.host_name.clone())
    }

    /// Whether a WebSocket Origin is this Mac's tailnet address while it is
    /// exposed. Only phone handshakes are accepted from it.
    pub fn origin_allowed(&self, origin: Option<&str>) -> bool {
        let Some(origin) = origin else {
            return false;
        };
        self.origin
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_deref()
            == Some(origin)
    }

    /// Mobile on with a phone paired keeps the daemon from its idle exit (D-10).
    pub fn keep_alive(&self) -> bool {
        let inner = self.lock();
        inner.settings.enabled && !inner.phones.is_empty()
    }

    /// The follower reads the core for the phones while Mobile is on with a
    /// phone paired, and for the computers while one could show a notice (a
    /// desktop window has notifications on, or a computer that may open
    /// this machine is connected), so they share one snapshot read per burst.
    fn follower_active(&self) -> bool {
        self.keep_alive() || self.config.desktop.judging()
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

    /// The bots and threads a phone may name in a request now.
    pub fn bots(&self) -> Arc<PhoneBots> {
        Arc::clone(&self.bots.borrow())
    }

    pub fn subscribe_catalog(&self) -> watch::Receiver<Arc<start::Catalog>> {
        self.catalog.subscribe()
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
        let step = |state: StepState| match state {
            StepState::Ok => "ok",
            StepState::Failed => "failed",
            StepState::Waiting => "waiting",
        };
        let checklist = inner.checklist.as_ref().map(|checklist| {
            json!({
                "installed": step(checklist.installed),
                "logged_in": step(checklist.logged_in),
                "https": step(checklist.https),
                "host_name": checklist.host_name,
            })
        });
        let (exposure, foreign, failure, dns) = match &inner.exposure {
            Exposure::Off => ("off", None, None, None),
            Exposure::Checking => ("checking", None, None, None),
            Exposure::Relay => ("exposed", None, None, None),
            Exposure::Blocked => ("blocked", None, None, None),
            Exposure::Foreign { target } => ("foreign", Some(target.clone()), None, None),
            Exposure::Failed { step, message } => (
                "failed",
                None,
                Some(json!({"step": step, "message": message})),
                None,
            ),
            Exposure::Exposed { dns_name } => ("exposed", None, None, Some(dns_name.clone())),
        };
        let code = matches!(inner.exposure, Exposure::Exposed { .. } | Exposure::Relay)
            .then(|| inner.phones.code())
            .flatten()
            .filter(|(_, expiry)| now_ms() < *expiry);
        let qr = if inner.settings.method() == Method::Relay {
            code.and_then(|(code, _)| {
                inner.relay_keys.as_ref().and_then(|keys| {
                    keys.qr(code, self.config.host_name.as_deref().unwrap_or("Hide"))
                        .ok()
                })
            })
        } else {
            match (&dns, code) {
                (Some(dns), Some((code, _))) => {
                    let endpoint = format!("https://{dns}");
                    let pair = URL_SAFE_NO_PAD
                        .encode(json!({"v": 1, "endpoint": endpoint, "code": code}).to_string());
                    Some(format!("{endpoint}/m/#pair={pair}"))
                }
                _ => None,
            }
        };
        let live: HashSet<String> = self
            .live()
            .values()
            .map(|phone| phone.phone_id.clone())
            .collect();
        let phones: Vec<Value> = inner
            .phones
            .current()
            .map(|phone| {
                json!({
                    "id": phone.id,
                    "name": phone.shown_name(),
                    // The name it was paired under, once the operator chose
                    // another, which a rename's empty field takes it back to.
                    "own_name": phone.chosen_name.as_ref().map(|_| phone.name.as_str()),
                    "last_seen_ms": phone.last_seen_ms,
                    "connected": live.contains(&phone.id),
                    "notifications": match (phone.notifications, phone.reachable()) {
                        (_, true) => "on",
                        (Notifications::Off, false) => "off",
                        _ => "unasked",
                    },
                    "revoke_at_ms": phone.last_seen_ms + phones::INACTIVE_REVOKE_MS,
                })
            })
            .collect();
        json!({
            "enabled": inner.settings.enabled,
            "method": inner.settings.method(),
            "relay": inner.relay_state.value(),
            "exposure": exposure,
            "checklist": checklist,
            "download_url": tailscale::DOWNLOAD_URL,
            "admin_url": tailscale::ADMIN_DNS_URL,
            "foreign_target": foreign,
            "failure": failure.or_else(|| inner.relay_cleanup_failure.as_ref().map(|message| json!({"step":"remove", "message":message}))),
            "url": if inner.settings.method() == Method::Relay { Some(hide_relay_protocol::qr::APP_URL.to_owned()) }
                else { dns.as_ref().map(|dns| format!("https://{dns}")) },
            "qr": qr,
            "code_expires_at_ms": code.map(|(_, expires)| expires),
            "phones": phones,
            "max_phones": phones::MAX_PHONES,
            "push_mode": inner.settings.push_mode.as_str(),
            "now_ms": now_ms(),
        })
    }

    fn set_origin(&self, dns_name: Option<&str>) {
        if let Some(dns_name) = dns_name {
            let mut inner = self.lock();
            if inner.settings.method() != Method::Tailscale {
                return;
            }
            inner.phones.set_origin(dns_name);
            if inner.settings.last_tailnet.as_deref() != Some(dns_name) {
                inner.settings.last_tailnet = Some(dns_name.to_owned());
                self.save_settings(&inner);
            }
        }
        *self
            .origin
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            dns_name.map(|dns| format!("https://{dns}"));
    }

    /// Brings the serve entry in line with the switch (PRD D-06, D-07):
    /// on, the Mac's three checks pass and port 443 holds hide's own entry
    /// for this port; off, hide's recorded entry is gone. Runs one at a time.
    pub async fn reconcile(&self) {
        self.pass(true).await;
    }

    /// A change of this daemon's own settings asks for a pass: it runs one
    /// unless a pass that read those settings already ran.
    fn owe_pass(self: &Arc<Self>) {
        self.lock().reconcile_owed.owe();
        let mobile = Arc::clone(self);
        tokio::spawn(async move { mobile.reconcile_if_owed().await });
    }

    async fn reconcile_if_owed(&self) {
        self.pass(false).await;
    }

    async fn pass(&self, forced: bool) {
        let _running = self.reconcile_lock.lock().await;
        // Once the daemon is stopping, shutdown owns the serve entry.
        if *self.stopping.borrow() || !self.config.network {
            return;
        }
        let (enabled, method, record) = {
            let mut inner = self.lock();
            if !inner.reconcile_owed.take(forced) {
                return;
            }
            (
                inner.settings.enabled,
                inner.settings.method(),
                inner.settings.serve.clone(),
            )
        };
        let record_was_present = record.is_some();
        let program = self.config.cli.resolve();
        if !enabled || method == Method::Relay {
            self.set_origin(None);
            if !enabled {
                self.close_phones("mobile_off");
            }
            let removal = match (record, program.as_deref()) {
                (Some(record), Some(program)) => self.remove_recorded(program, &record).await,
                (Some(_), None) => {
                    let message =
                        "the tailscale CLI is gone; hide's serve entry may remain".to_owned();
                    self.set_record(None);
                    self.lock().relay_cleanup_failure = Some(message.clone());
                    Err(("remove", message))
                }
                (None, _) => Ok(()),
            };
            let mut inner = self.lock();
            if !inner.settings.enabled || inner.settings.method() == Method::Relay {
                // A removal that failed stays on screen while the switch is
                // off, and the background pass tries it again (PRD B6).
                inner.exposure = match removal {
                    Ok(()) if inner.settings.enabled => {
                        if inner.relay_state == relay::State::Connected {
                            Exposure::Relay
                        } else {
                            Exposure::Checking
                        }
                    }
                    Ok(()) => Exposure::Off,
                    Err((step, message)) => Exposure::Failed { step, message },
                };
                if !matches!(inner.exposure, Exposure::Relay) {
                    inner.phones.clear_code();
                }
            }
            drop(inner);
            self.publish();
            // Wake only when removing an old Serve entry made relay eligible.
            if method == Method::Relay && record_was_present {
                self.relay_changed();
            }
            return;
        }
        let Some(program) = program else {
            self.settle(Exposure::Blocked, Some(Checklist::not_installed()));
            return;
        };
        let status = match tailscale::status(&program).await {
            Ok(status) => status,
            Err(failure) => {
                record_transport_failure(&failure, "status");
                if self.tolerate_missed_check() {
                    return;
                }
                self.set_origin(None);
                // A CLI that cannot answer reads as not logged in: the
                // Tailscale app is not running or not signed in.
                self.settle(
                    Exposure::Blocked,
                    Some(Checklist::from_status(&tailscale::Status::default())),
                );
                return;
            }
        };
        let checklist = Checklist::from_status(&status);
        let Some(dns_name) = checklist.dns_name.clone().filter(|_| checklist.passed()) else {
            self.set_origin(None);
            self.settle(Exposure::Blocked, Some(checklist));
            return;
        };
        let port = self.config.port;
        let exposure = match self
            .expose(&program, &dns_name, record.as_ref(), port)
            .await
        {
            Ok(()) => Exposure::Exposed {
                dns_name: dns_name.clone(),
            },
            Err(exposure) => exposure,
        };
        if matches!(exposure, Exposure::Failed { step: "check", .. })
            && self.tolerate_missed_check()
        {
            return;
        }
        let exposed = matches!(exposure, Exposure::Exposed { .. });
        self.set_origin(exposed.then_some(dns_name.as_str()));
        if matches!(exposure, Exposure::Failed { step: "funnel", .. }) {
            // Funnel publishes whatever serves this name to the internet:
            // hide's own entry comes down and every phone is closed until
            // the operator turns Funnel off (PRD D-16).
            self.close_phones("mobile_off");
            let record = self.lock().settings.serve.clone();
            if let Some(record) = record
                && let Err((step, message)) = self.remove_recorded(&program, &record).await
            {
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.funnel_withdraw_failed",
                    "step": step, "message": message,
                }));
            }
        }
        {
            let mut inner = self.lock();
            // A code is minted only by `mobile_show_code`; a pass here only
            // lets an expired one go, so the frame never offers a QR no
            // phone can pair with.
            if inner
                .phones
                .code()
                .is_some_and(|(_, expires)| expires <= now_ms())
            {
                inner.phones.clear_code();
            }
        }
        self.settle(exposure, Some(checklist));
    }

    /// A read of Tailscale failed: an exposed Mobile stays exposed through
    /// one such miss, so a single slow `tailscale` call does not refuse
    /// phones until the next pass. True when this miss is tolerated.
    fn tolerate_missed_check(&self) -> bool {
        let mut inner = self.lock();
        let exposed = matches!(inner.exposure, Exposure::Exposed { .. } | Exposure::Relay);
        let tolerated = exposed && !inner.missed_check;
        inner.missed_check = tolerated;
        tolerated
    }

    fn settle(&self, exposure: Exposure, checklist: Option<Checklist>) {
        {
            let mut inner = self.lock();
            if !inner.settings.enabled || inner.settings.method() != Method::Tailscale {
                return;
            }
            if !matches!(exposure, Exposure::Exposed { .. }) {
                inner.phones.clear_code();
            }
            // A pass that reached an answer ends any run of missed checks.
            inner.missed_check = false;
            inner.exposure = exposure;
            inner.checklist = checklist;
        }
        self.publish();
        self.wake.notify_one();
    }

    fn set_record(&self, record: Option<ServeRecord>) {
        let mut inner = self.lock();
        inner.settings.serve = record;
        self.save_settings(&inner);
    }

    /// Removes hide's recorded entry; the error names the step and why.
    async fn remove_recorded(
        &self,
        program: &std::path::Path,
        record: &ServeRecord,
    ) -> Result<(), (&'static str, String)> {
        let serve = match tailscale::serve_status(program).await {
            Ok(serve) => serve,
            Err(failure) => {
                record_transport_failure(&failure, "check");
                return Err(("check", failure.message()));
            }
        };
        match tailscale::ownership(&serve, &record.dns_name, Some(record)) {
            Ok(Ownership::Ours { .. }) | Ok(Ownership::Foreign { ours_too: true, .. }) => {
                match tailscale::serve_remove(program).await {
                    Ok(()) => {
                        hide_core::diagnostic!(json!({
                            "component": "mobile_transport", "kind": "serve.removed",
                            "dns_name": record.dns_name, "port": record.port,
                        }));
                        self.set_record(None);
                        Ok(())
                    }
                    Err(failure) => {
                        record_transport_failure(&failure, "remove");
                        Err(("remove", failure.message()))
                    }
                }
            }
            // Gone already, or someone else's now: nothing of hide's is left.
            Ok(_) => {
                self.set_record(None);
                Ok(())
            }
            Err(message) => {
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.unreadable", "message": message,
                }));
                Err(("check", message))
            }
        }
    }

    /// Adds, keeps or replaces hide's entry, then confirms it with a fresh
    /// `serve status` read before the QR may show.
    async fn expose(
        &self,
        program: &std::path::Path,
        dns_name: &str,
        record: Option<&ServeRecord>,
        port: u16,
    ) -> Result<(), Exposure> {
        let failed = |step: &'static str, failure: &CommandFailure| {
            record_transport_failure(failure, step);
            Exposure::Failed {
                step,
                message: failure.message(),
            }
        };
        let funnel = |serve: &Value| {
            let on = tailscale::funnel_on(serve, dns_name);
            if on {
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.funnel_on", "dns_name": dns_name,
                }));
            }
            on
        };
        let serve = tailscale::serve_status(program)
            .await
            .map_err(|failure| failed("check", &failure))?;
        if funnel(&serve) {
            return Err(Exposure::Failed {
                step: "funnel",
                message: tailscale::FUNNEL_MESSAGE.to_owned(),
            });
        }
        let owned =
            tailscale::ownership(&serve, dns_name, record).map_err(|message| Exposure::Failed {
                step: "check",
                message,
            })?;
        match owned {
            Ownership::Foreign { target, ours_too } => {
                if ours_too {
                    match tailscale::serve_remove(program).await {
                        Ok(()) => self.set_record(None),
                        Err(failure) => record_transport_failure(&failure, "remove"),
                    }
                }
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.foreign", "target": target,
                }));
                return Err(Exposure::Foreign { target });
            }
            Ownership::Ours { port: current } if current == port => {}
            Ownership::Ours { .. } => {
                tailscale::serve_remove(program)
                    .await
                    .map_err(|failure| failed("remove", &failure))?;
                self.set_record(None);
                self.add(program, dns_name, port)
                    .await
                    .map_err(|failure| failed("add", &failure))?;
            }
            Ownership::Free => {
                self.add(program, dns_name, port)
                    .await
                    .map_err(|failure| failed("add", &failure))?;
            }
        }
        let record = ServeRecord {
            dns_name: dns_name.to_owned(),
            port,
            added_at: now_ms() / 1000,
        };
        let confirmed = tailscale::serve_status(program)
            .await
            .map_err(|failure| failed("check", &failure))?;
        if funnel(&confirmed) {
            return Err(Exposure::Failed {
                step: "funnel",
                message: tailscale::FUNNEL_MESSAGE.to_owned(),
            });
        }
        match tailscale::ownership(&confirmed, dns_name, Some(&record)) {
            Ok(Ownership::Ours { port: current }) if current == port => Ok(()),
            Ok(other) => {
                let failure = CommandFailure {
                    command: "tailscale serve status --json".to_owned(),
                    stderr: format!("hide's entry is not there after adding it ({other:?})"),
                    exit_code: Some(0),
                };
                Err(failed("check", &failure))
            }
            Err(message) => Err(Exposure::Failed {
                step: "check",
                message,
            }),
        }
    }

    async fn add(
        &self,
        program: &std::path::Path,
        dns_name: &str,
        port: u16,
    ) -> Result<(), CommandFailure> {
        // Recorded before the command runs: a `serve --bg` that applies the
        // entry and then times out or fails must still leave hide owning it,
        // or the next pass would read hide's own entry as someone else's.
        let record = ServeRecord {
            dns_name: dns_name.to_owned(),
            port,
            added_at: now_ms() / 1000,
        };
        self.set_record(Some(record.clone()));
        if let Err(failure) = tailscale::serve_add(program, port).await {
            // Cleared only when a fresh read shows the entry absent; a record
            // with no entry behind it reads as Free on the next pass.
            let absent = tailscale::serve_status(program).await.is_ok_and(|serve| {
                !matches!(
                    tailscale::ownership(&serve, dns_name, Some(&record)),
                    Ok(Ownership::Ours { port: current }) if current == port
                )
            });
            if absent {
                self.set_record(None);
            }
            return Err(failure);
        }
        hide_core::diagnostic!(json!({
            "component": "mobile_transport", "kind": "serve.added", "dns_name": dns_name, "port": port,
        }));
        Ok(())
    }

    /// Removes hide's serve entry as the daemon stops (a graceful exit);
    /// a crash leaves it to the next start's reconcile.
    pub async fn shutdown(&self) {
        self.stopping.send_replace(true);
        self.close_phones("mobile_off");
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
        // After any reconcile in flight: an add it finishes is recorded, so
        // the record read here is the entry actually there.
        let _running = self.reconcile_lock.lock().await;
        if !self.config.network {
            return;
        }
        let record = self.lock().settings.serve.clone();
        let (Some(record), Some(program)) = (record, self.config.cli.resolve()) else {
            return;
        };
        let _ = self.remove_recorded(&program, &record).await;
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

    /// Rechecks every three seconds while Settings › Devices is open, and
    /// once a minute otherwise when Mobile is on but not exposed (Tailscale
    /// may come up after hided) or a removal is still owed after switching off.
    async fn observe_loop(self: Arc<Self>) {
        let mut stopping = self.stopping.subscribe();
        let mut since_background = Duration::ZERO;
        let mut since_delivery = BACKGROUND_INTERVAL;
        let mut pending_delivery: Option<tokio::task::JoinHandle<()>> = None;
        let mut pending_paired: Option<tokio::task::JoinHandle<()>> = None;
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
                        mobile.deliver_delivery()
                    }));
                }
            }
            let (observed, owed) = {
                let inner = self.lock();
                let observed = inner.settings.enabled
                    && inner.settings.method() == Method::Tailscale
                    && !inner.observers.is_empty();
                // While on, the minute pass also catches what changed under an
                // exposed entry (a Funnel turned on, the entry removed by hand).
                let owed = (inner.settings.enabled && inner.settings.method() == Method::Tailscale)
                    || inner.settings.serve.is_some();
                (observed, owed)
            };
            if observed || (owed && since_background >= BACKGROUND_INTERVAL) {
                since_background = Duration::ZERO;
                self.reconcile().await;
            }
        }
        for pending in [pending_delivery, pending_paired].into_iter().flatten() {
            // The stop flag prevents another channel call, and this owner
            // joins the one already started before releasing its resources.
            let _ = pending.await;
        }
    }

    fn deliver_delivery(&self) {
        if *self.stopping.borrow() {
            return;
        }
        let notices = match self
            .config
            .core
            .prepare_delivery_human()
            .and_then(|prepared| prepared.run(Duration::from_secs(5)))
        {
            Ok(notices) => notices,
            Err(code) => {
                hide_core::diagnostic!(
                    json!({"component":"delivery","kind":"human.claim_failed","code":code})
                );
                return;
            }
        };
        for notice in notices {
            if *self.stopping.borrow() {
                return;
            }
            let Err(push) = self.push_delivery(&notice) else {
                continue;
            };
            if *self.stopping.borrow() {
                return;
            }
            // Its ledger claim remains consumed when the phone could not be
            // reached. A restart never becomes an external resend. The record
            // names the notice and the reason, never its text.
            hide_core::diagnostic!(json!({
                "component": "delivery", "kind": "human.channels_failed",
                "notice": notice.kind.code(), "letter_id": notice.id, "push": push,
            }));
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
        // One lock and one clone on the path every notice takes: the pair is made when the relay
        // is turned on (`prepare_relay_keys`), and this reads what that left. A delivery that still
        // finds none makes it rather than dropping the notice over its room, because the notice
        // carries the closes: a start whose key write failed, or a method change racing a delivery,
        // would otherwise lose both. That one write is the price of not losing the notice, and
        // only a daemon that never made its pair pays it.
        let prepared = {
            let inner = self.lock();
            (inner.settings.method() == Method::Relay).then(|| inner.relay_keys.clone())
        };
        if let Some(prepared) = prepared {
            let keys = match prepared {
                Some(keys) => keys,
                None => self.relay_keys().map_err(|()| "relay_key_unavailable")?,
            };
            payload["room"] = json!(keys.room());
        }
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

    fn push_delivery(&self, notice: &HumanNotice) -> Result<(), &'static str> {
        let (targets, subject) = {
            let inner = self.lock();
            let targets = Self::routes(&inner, None);
            push::notice_route(
                inner.settings.push_mode,
                inner.settings.enabled,
                self.config.desktop.rests_phone(),
                targets.len(),
            )?;
            (targets, Self::push_subject(&inner))
        };
        let payload = self.push_payload(
            &push::Notice {
                key: AgentKey {
                    device_id: notice.actor.device_id.clone(),
                    pane_id: notice.actor.pane_id.clone(),
                },
                // A delivery notice names the agent that has not answered,
                // and the phone words the cause from its state key. A
                // mission notice is the mission's turn for the operator: its
                // title, then the node that waits.
                title: notice.recipient.clone(),
                status_code: None,
                detail: (notice.kind == HumanNoticeKind::MissionAttention)
                    .then(|| notice.about.clone()),
                subject: None,
                state: match notice.kind {
                    HumanNoticeKind::ObserverUnconfirmed => push::NoticeState::ObserverUnconfirmed,
                    HumanNoticeKind::MissionAttention => push::NoticeState::NeedsYou,
                },
                place: match notice.kind {
                    HumanNoticeKind::ObserverUnconfirmed => notice.about.clone(),
                    HumanNoticeKind::MissionAttention => String::new(),
                },
            },
            &BTreeSet::new(),
        )?;
        self.send_notice(targets, &subject, &payload)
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
            if !inner.settings.enabled {
                return;
            }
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
        let revoked = {
            let mut inner = self.lock();
            inner.phones.sweep(now_ms(), &connected)
        };
        for phone in &revoked {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phone.revoked", "phone_id": phone.id,
                "reason": "inactive_7_days", "had_subscription": phone.reachable(),
            }));
        }
        if !revoked.is_empty() {
            self.publish();
        }
    }

    /// Handles one `mobile_*` event from a renderer.
    pub fn handle_event(self: &Arc<Self>, connection: u64, event: &Value) -> Result<(), String> {
        let kind = event.get("kind").and_then(Value::as_str).unwrap_or("");
        let payload = event.get("payload").cloned().unwrap_or(Value::Null);
        match kind {
            "mobile_enable" => {
                let enabled = payload
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .ok_or("mobile_enable.enabled must be a boolean")?;
                {
                    let mut inner = self.lock();
                    if !enabled {
                        // No phone may pair from here on, before the serve
                        // entry is even gone.
                        inner.phones.clear_code();
                    }
                    if inner.settings.enabled != enabled {
                        inner.settings.enabled = enabled;
                        inner.exposure = if enabled {
                            Exposure::Checking
                        } else {
                            Exposure::Off
                        };
                        inner.relay_state = if enabled {
                            relay::State::Connecting
                        } else {
                            relay::State::Off
                        };
                        self.save_settings(&inner);
                        self.relay_changed();
                    }
                }
                if !enabled {
                    self.close_phones("mobile_off");
                }
                // Switching the relay on means a notice can now need its room.
                self.prepare_relay_keys();
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "mobile.switched", "enabled": enabled,
                }));
                self.publish();
                self.owe_pass();
            }
            "mobile_method" => {
                let method = match payload.get("method").and_then(Value::as_str) {
                    Some("relay") => Method::Relay,
                    Some("tailscale") => Method::Tailscale,
                    _ => return Err("mobile_method.method must be relay or tailscale".to_owned()),
                };
                {
                    let mut inner = self.lock();
                    if inner.settings.method() == method {
                        return Ok(());
                    }
                    inner.settings.method = Some(method);
                    let scope = match method {
                        Method::Relay => Some(PhoneOrigin::Relay),
                        Method::Tailscale => inner
                            .settings
                            .last_tailnet
                            .as_ref()
                            .map(|name| PhoneOrigin::Paired(name.clone())),
                    };
                    inner.phones.set_scope(scope);
                    inner.checklist = None;
                    inner.relay_cleanup_failure = None;
                    inner.exposure = if inner.settings.enabled {
                        Exposure::Checking
                    } else {
                        Exposure::Off
                    };
                    inner.relay_state = if method == Method::Relay && inner.settings.enabled {
                        relay::State::Connecting
                    } else {
                        relay::State::Off
                    };
                    self.save_settings(&inner);
                }
                // The new method's first notice needs the room the relay keys name.
                self.prepare_relay_keys();
                self.set_origin(None);
                self.close_phones("method_changed");
                self.relay_changed();
                self.publish();
                self.owe_pass();
            }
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
                let reread = {
                    let mut inner = self.lock();
                    if observing {
                        // Opening Settings › Devices issues no code and voids
                        // none (B58); only `mobile_show_code` does.
                        inner.observers.insert(connection);
                        inner.settings.enabled
                    } else {
                        inner.observers.remove(&connection);
                        // The last Mobile page closing takes the QR with it.
                        if inner.observers.is_empty() {
                            inner.phones.clear_code();
                        }
                        false
                    }
                };
                self.publish();
                if reread {
                    let mobile = Arc::clone(self);
                    tokio::spawn(async move { mobile.reconcile().await });
                }
            }
            "mobile_show_code" => {
                {
                    let mut inner = self.lock();
                    if !matches!(inner.exposure, Exposure::Exposed { .. } | Exposure::Relay) {
                        return Err("a pairing code needs Mobile exposed".to_owned());
                    }
                    inner.phones.new_code(now_ms());
                }
                self.publish();
            }
            "mobile_hide_code" => {
                self.lock().phones.clear_code();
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

    /// A renderer connection closed: it no longer watches Settings › Devices.
    pub fn release(&self, connection: u64) {
        let removed = {
            let mut inner = self.lock();
            let removed = inner.observers.remove(&connection);
            if removed && inner.observers.is_empty() {
                inner.phones.clear_code();
            }
            removed
        };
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
            inner.pending_clear.remove(phone_id);
            inner.inputs.remove(phone_id);
            inner.held.remove(phone_id);
            inner.phones.revoke(phone_id)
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
                live.close.notify_one();
            }
        }
        self.publish();
        self.wake.notify_one();
    }

    fn close_phones(&self, reason: &str) {
        let live = self.live();
        if !live.is_empty() {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phones.closed", "reason": reason, "count": live.len(),
            }));
        }
        for phone in live.values() {
            phone.close.notify_one();
        }
    }

    /// Pairs a phone with the live code (the phone's `pair` handshake). A
    /// code exists only while Mobile is exposed.
    pub fn pair(
        self: &Arc<Self>,
        code: &str,
        user_agent: &str,
    ) -> Result<(PhoneRecord, String), PairRefusal> {
        let (result, route) = {
            use hide_core::product_analytics::PhoneRoute;
            let mut inner = self.lock();
            let route = match inner.exposure {
                Exposure::Exposed { .. } => Some(PhoneRoute::Tailnet),
                Exposure::Relay => Some(PhoneRoute::Relay),
                _ => None,
            };
            let spent = inner.phones.code().map(|(code, _)| command::code_id(code));
            let result = match route {
                Some(_) if inner.settings.enabled => inner.phones.pair(code, user_agent, now_ms()),
                _ => Err(PairRefusal::CodeExpired),
            };
            if let (Ok((phone, _)), Some(spent)) = (&result, spent) {
                inner.paired_code = Some((spent, phone.name.clone()));
            }
            // The code is spent; the next phone needs `mobile_show_code`.
            (result, route)
        };
        match &result {
            Ok((phone, _)) => {
                hide_core::diagnostic!(json!({
                    "component": "mobile_pairing", "kind": "phone.paired", "phone_id": phone.id, "name": phone.name,
                }));
                if let Some(route) = route {
                    self.config.core.capture_product_event(
                        hide_core::product_analytics::Event::PhonePaired { route },
                    );
                }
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

    /// The phone a credential belongs to. `mobile_off` while the switch is
    /// off (the phone stays paired); `revoked` for a credential no phone
    /// holds, which is what a revoked phone's credential is.
    pub fn authenticate(&self, credential: &str) -> Result<PhoneRecord, &'static str> {
        let mut inner = self.lock();
        // A phone paired where the core ran before a move stays paired and
        // reads the core as unreachable until it pairs here (B17).
        let phone =
            inner.phones.authenticate(credential).cloned().map_err(
                |unadmitted| match unadmitted {
                    phones::Unadmitted::Unknown => "revoked",
                    phones::Unadmitted::Elsewhere => "mobile_off",
                },
            )?;
        // The seven-day rule holds at the door too, not only at the hourly
        // sweep, whose timer does not run while the Mac sleeps.
        if now_ms().saturating_sub(phone.last_seen_ms) >= phones::INACTIVE_REVOKE_MS {
            drop(inner);
            self.revoke(&phone.id, "inactive_7_days");
            return Err("revoked");
        }
        if !inner.settings.enabled {
            return Err("mobile_off");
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
        if inner.phones.get(phone_id).is_none() {
            Err("revoked")
        } else if !inner.settings.enabled
            || !inner.phones.current().any(|phone| phone.id == phone_id)
        {
            Err("mobile_off")
        } else {
            Ok(())
        }
    }

    pub fn phone(&self, id: &str) -> Option<PhoneRecord> {
        self.lock().phones.get(id).cloned()
    }

    pub fn register(&self, connection: u64, phone_id: &str) -> Arc<Notify> {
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
                    phone.close.notify_one();
                }
            }
            live.insert(
                connection,
                LivePhone {
                    phone_id: phone_id.to_owned(),
                    viewing: None,
                    close: Arc::clone(&close),
                    since: now_ms(),
                },
            );
        }
        hide_core::diagnostic!(json!({
            "component": "mobile_phone", "kind": "phone.connected", "phone_id": phone_id,
        }));
        self.publish();
        self.wake.notify_one();
        close
    }

    pub fn unregister(&self, connection: u64) {
        self.set_start_sheet(connection, false);
        // The files a phone uploaded that no reply committed go with its
        // connection, as a desktop window's do.
        self.config.attachments.release(connection);
        let removed = self.live().remove(&connection);
        if removed
            .as_ref()
            .is_some_and(|phone| phone.viewing.is_some())
        {
            self.announce_viewing();
        }
        if let Some(phone) = removed {
            self.lock().phones.touch(&phone.phone_id, now_ms());
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phone.disconnected", "phone_id": phone.phone_id,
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
    /// answered once the core says how it went (PRD D-24, D-25).
    pub async fn start_agent(&self, phone_id: &str, message: &Value) -> Value {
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
        let model = match message.get("model") {
            None | Some(Value::Null) => None,
            Some(Value::String(model)) => Some(model.as_str()),
            Some(_) => return refused("invalid_request"),
        };
        let catalog = Arc::clone(&self.catalog.borrow());
        let core = Arc::clone(&self.config.core);
        self.starts
            .start(
                phone_id,
                start::Request {
                    request_id,
                    text: prompt,
                    target,
                    kind,
                    model,
                },
                &catalog,
                self.answers.subscribe(),
                start::ANSWER_LIMIT,
                move |event| core.dispatch(event),
            )
            .await
    }

    /// One `delegate_pr` frame (PRD mobile-companion-ui D-13, B44): the
    /// desktop PR card's hand-over for a listed pull request that a checkout
    /// holds, started through the same claim and answered the same way as a
    /// start from the sheet.
    pub async fn delegate_pr(&self, phone_id: &str, message: &Value) -> Value {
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
        let core = Arc::clone(&self.config.core);
        self.starts
            .start_event(
                phone_id,
                request_id,
                event,
                self.answers.subscribe(),
                start::ANSWER_LIMIT,
                move |event| core.dispatch(event),
            )
            .await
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

    /// Tells the core every agent the phones have open now, when that
    /// changed (`phone_viewing`). The list is read and sent under
    /// `viewing_announced`, so whichever change is told last tells the
    /// latest list; a list the core did not take is told again with the
    /// next change.
    fn announce_viewing(&self) {
        let mut announced = self
            .viewing_announced
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let viewing = self
            .live()
            .values()
            .filter_map(|phone| phone.viewing.as_ref())
            .map(|key| key.pane_id.clone())
            .collect::<BTreeSet<_>>();
        if *announced == viewing {
            return;
        }
        let event = json!({
            "schema_version": hide_core::SCHEMA_VERSION, "kind": "phone_viewing",
            "payload": {"pane_ids": viewing},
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
    fn viewing_announced(&self) -> BTreeSet<String> {
        self.viewing_announced.lock().unwrap().clone()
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
            .iter()
            .find(|(id, _)| id == request_id)
            .map(|(_, state)| *state)
    }

    /// Claims an input request id before it is written, in one step, so a
    /// repeat on this or another socket of the phone never writes it twice.
    pub fn reserve_input(&self, phone_id: &str, request_id: &str) -> Reservation {
        let mut inner = self.lock();
        let seen = inner.inputs.entry(phone_id.to_owned()).or_default();
        if let Some((_, state)) = seen.iter().find(|(id, _)| id == request_id) {
            return Reservation::Seen(*state);
        }
        if seen.len() >= REMEMBERED_INPUTS {
            seen.pop_front();
        }
        seen.push_back((request_id.to_owned(), InputState::InFlight));
        Reservation::Write
    }

    /// Settles a reserved id; `None` forgets it (nothing was written, so the
    /// phone may send it again).
    pub fn settle_input(&self, phone_id: &str, request_id: &str, state: Option<InputState>) {
        let mut inner = self.lock();
        let Some(seen) = inner.inputs.get_mut(phone_id) else {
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

    pub fn set_subscription(
        &self,
        phone_id: &str,
        push: PushSubscription,
        opens_own: bool,
    ) -> bool {
        if !push::subscription_valid(&push) {
            hide_core::diagnostic!(json!({
                "component": "mobile_push", "kind": "subscription.refused", "phone_id": phone_id,
            }));
            return false;
        }
        let changed =
            self.lock()
                .phones
                .set_registration(phone_id, phones::Way::Web(push), opens_own);
        if changed {
            hide_core::diagnostic!(json!({
                "component": "mobile_push", "kind": "subscription.stored", "phone_id": phone_id,
                "opens_own": opens_own,
            }));
            self.publish();
        }
        true
    }

    /// Stores an iOS app phone's APNs registration, given inside its
    /// encrypted session; `false` when its shape is wrong. Neither the token
    /// nor the key reaches a log.
    pub fn set_apns(
        &self,
        phone_id: &str,
        registration: ApnsRegistration,
        opens_own: bool,
    ) -> bool {
        let valid = push::registration_valid(&registration);
        self.set_app(
            phone_id,
            "apns",
            valid,
            phones::Way::Apns(registration),
            opens_own,
        )
    }

    /// Stores an Android app phone's FCM registration, as `set_apns` stores
    /// an iOS app's.
    pub fn set_fcm(&self, phone_id: &str, registration: FcmRegistration, opens_own: bool) -> bool {
        let valid = push::fcm_registration_valid(&registration);
        self.set_app(
            phone_id,
            "fcm",
            valid,
            phones::Way::Fcm(registration),
            opens_own,
        )
    }

    /// `opens_own`: the app opens a notice of a line that is no agent's, as
    /// the registration said (PRD Hide Bot 2 B37); stored with the way.
    fn set_app(
        &self,
        phone_id: &str,
        service: &str,
        valid: bool,
        way: phones::Way,
        opens_own: bool,
    ) -> bool {
        if !valid {
            hide_core::diagnostic!(json!({
                "component": "mobile_push", "kind": "registration.refused", "phone_id": phone_id,
                "service": service,
            }));
            return false;
        }
        let changed = self
            .lock()
            .phones
            .set_registration(phone_id, way, opens_own);
        if changed {
            hide_core::diagnostic!(json!({
                "component": "mobile_push", "kind": "registration.stored", "phone_id": phone_id,
                "service": service, "opens_own": opens_own,
            }));
            self.publish();
        }
        true
    }

    /// Reserve a phone's closes only while preparing a transport request. Jobs
    /// and holds own no closes. Crypto/signing runs outside the lock; failure
    /// restores this subset alongside closes recorded by concurrent senders.
    fn prepare_with_clear<T, E>(
        &self,
        phone_id: &str,
        payload: &Value,
        prepare: impl FnOnce(&Value) -> Result<T, E>,
    ) -> Result<T, E> {
        let clear = self
            .lock()
            .pending_clear
            .remove(phone_id)
            .unwrap_or_default();
        if clear.is_empty() {
            return prepare(payload);
        }
        let mut outgoing = payload.clone();
        let mut tags = payload
            .get("clear")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        tags.extend(clear.iter().map(|key| json!(key.tag())));
        outgoing["clear"] = json!(tags);
        let prepared = prepare(&outgoing);
        if prepared.is_err() {
            let mut inner = self.lock();
            // Revocation owns removal of the phone's state, even if it raced
            // preparation. Do not resurrect it on a later failure.
            if inner.phones.get(phone_id).is_some() {
                inner
                    .pending_clear
                    .entry(phone_id.to_owned())
                    .or_default()
                    .extend(clear);
            }
        }
        prepared
    }

    fn send_web(
        &self,
        phone_id: &str,
        vapid: &push::Vapid,
        subject: &str,
        subscription: &PushSubscription,
        payload: &Value,
    ) -> push::SendOutcome {
        match self.prepare_with_clear(phone_id, payload, |payload| {
            push::prepare(vapid, subject, subscription, payload, now_ms() / 1000)
        }) {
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
        let (registration, link) = {
            let inner = self.lock();
            let phone = inner.phones.current().find(|phone| phone.id == phone_id);
            // Judged with the registration it goes by: a phone that registered
            // again from an older app since the notice was made is not sent a
            // line that is no agent's.
            if push::payload_is_own(payload) && !phone.is_some_and(|phone| phone.opens_own) {
                return Err("not_opened");
            }
            let registration = phone
                .and_then(|phone| {
                    (phone.apns.clone().map(AppRegistration::Apns))
                        .or_else(|| phone.fcm.clone().map(AppRegistration::Fcm))
                })
                .ok_or("no_registration")?;
            let link = inner.relay_link.clone().ok_or("relay_unavailable")?;
            (registration, link)
        };
        // The token the answer is about, the service for the diagnostic, and
        // Apple's environment, which says which build a refused token is for.
        let (token, service, environment) = match &registration {
            AppRegistration::Apns(apns) => (apns.token.clone(), "apns", Some(apns.environment)),
            AppRegistration::Fcm(fcm) => (fcm.token.clone(), "fcm", None),
        };
        let request =
            self.prepare_with_clear(phone_id, payload, |payload| match &registration {
                AppRegistration::Apns(apns) => {
                    push::app_request(apns, payload).map(relay::AppRequest::Apns)
                }
                AppRegistration::Fcm(fcm) => {
                    push::fcm_request(fcm, payload).map(relay::AppRequest::Fcm)
                }
            })?;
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
    fn hold(&self, phone_id: &str, notice: Outgoing) -> bool {
        let mut inner = self.lock();
        if !inner.live.is_current(&notice.payload, notice.generation) {
            return false;
        }
        let held = inner.held.entry(phone_id.to_owned()).or_default();
        hold_in(held, notice, std::time::Instant::now());
        true
    }

    /// Whether a notice is still worth sending: always for a human delivery notice, and for a waiting root's only
    /// while its serial is current. Asked right before each send, under the lock a close takes.
    fn is_current(&self, notice: &Outgoing) -> bool {
        self.lock()
            .live
            .is_current(&notice.payload, notice.generation)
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
            queue.retain(|held| live.is_current(&held.notice.payload, held.notice.generation));
        }
    }

    /// The follower stopped tracking the phones' notices (Mobile off, no phone, or the follower ended): no waiting
    /// notice it handed out is sent or held any longer. Human delivery notices stay.
    fn withdraw_waiting(&self) {
        let mut inner = self.lock();
        inner.live.current.clear();
        inner.phone_notices.reset();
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
        // The core's automations section as last sent and its asks as last
        // read from `rest`: the list is projected again only when either moves.
        let mut automations: Option<Arc<hide_core::automations::AutomationsSnapshot>> = None;
        let mut asks: (Vec<String>, Vec<String>) = Default::default();
        // Hide Bot's two sections as last sent: the bots are projected again
        // only when either moves.
        let mut desk = None;
        let mut desk_threads = None;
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
                asks = Default::default();
                desk = None;
                desk_threads = None;
                self.withdraw_waiting();
                self.catalog
                    .send_replace(Arc::new(start::Catalog::default()));
                self.answers.send_replace(Arc::new(Vec::new()));
                self.projection.send_if_modified(|current| {
                    if current.groups.is_empty() {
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
                tokio::select! {
                    _ = self.wake.notified() => continue,
                    _ = self.config.desktop.judge_wanted() => continue,
                    _ = stopping.changed() => return,
                }
            }
            let mut changed = false;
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
            let asks_moved = matches!(rest_moved, Ok(true)) && {
                let now = automation_asks(&rest);
                let moved = now != asks;
                asks = now;
                moved
            };
            if section_moved || asks_moved {
                self.publish_automations(PhoneAutomations::project(
                    automations.as_deref(),
                    &asks.0,
                    &asks.1,
                ));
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
            match rest_moved {
                Err(error) => {
                    projection_failed("inputs", &error.to_string());
                    return;
                }
                Ok(true) => {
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
                    changed = self.projection.send_if_modified(|current| {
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
            let phone_on = self.keep_alive();
            if !phone_on {
                self.withdraw_waiting();
            }
            let own = push::OwnLines::of(&self.bots(), &self.missions(), &self.automations());
            let judged = {
                let mut inner = self.lock();
                let phone_mode = phone_on.then_some(inner.settings.push_mode);
                judge_pass(
                    &mut inner.phone_notices,
                    phone_mode,
                    &self.config.desktop,
                    push::TurnLines {
                        agents: &current,
                        own: &own,
                    },
                    changed,
                    cursor != 0,
                    std::time::Instant::now(),
                )
            };
            if let Some(judged) = judged {
                self.deliver(judged.notices, &judged.placed, judged.seen, &current);
            }
            // A phone notice waiting out its moment, or a notice another
            // computer was handed and has not answered, wakes the follower
            // when it is due. A change already there goes first, so the
            // snapshot is read and judged before any deadline (whose notice
            // that pass also sends); a deadline alone reads no core and runs
            // the judging pass on the projection this follower already holds.
            loop {
                let settle = [
                    self.lock().phone_notices.next_due(),
                    self.config.desktop.next_due(),
                ]
                .into_iter()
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
                        let phone_on = self.keep_alive();
                        let own = push::OwnLines::of(&self.bots(), &self.missions(), &self.automations());
                        let judged = {
                            let mut inner = self.lock();
                            let phone_mode = phone_on.then_some(inner.settings.push_mode);
                            judge_pass(
                                &mut inner.phone_notices,
                                phone_mode,
                                &self.config.desktop,
                                push::TurnLines { agents: &current, own: &own },
                                false,
                                false,
                                std::time::Instant::now(),
                            )
                        };
                        if let Some(judged) = judged {
                            self.deliver(judged.notices, &judged.placed, judged.seen, &current);
                        }
                    }
                }
            }
        }
    }

    /// Sends each notice to every subscribed phone the mode allows, on a
    /// blocking thread: a push service's latency never holds the follower.
    /// `placed` are the roots among them the place rule gave the phones
    /// ([`Judged::placed`]). `seen` are the roots whose notices close: they
    /// ride as tags to close on each phone's next push, and none of their
    /// notices is sent or held from now on (`LiveNotices`).
    fn deliver(
        self: &Arc<Self>,
        notices: Vec<push::Notice>,
        placed: &BTreeSet<AgentKey>,
        seen: BTreeSet<AgentKey>,
        projection: &Projection,
    ) {
        let (targets, subject) = {
            let mut inner = self.lock();
            let ids: Vec<String> = inner
                .phones
                .current()
                .map(|phone| phone.id.clone())
                .collect();
            if !seen.is_empty() {
                for id in &ids {
                    inner
                        .pending_clear
                        .entry(id.clone())
                        .or_default()
                        .extend(seen.iter().cloned());
                }
                Self::close_waiting(&mut inner, &seen);
            }
            // A line that is no agent's goes only to a phone whose app opens
            // it; an older app would open it as an agent's.
            let targets: Vec<(String, Route, bool)> = inner
                .phones
                .current()
                .filter_map(|phone| {
                    Route::of(phone).map(|route| (phone.id.clone(), route, phone.opens_own))
                })
                .collect();
            let subject = inner
                .settings
                .serve
                .as_ref()
                .map(|serve| format!("https://{}", serve.dns_name))
                .unwrap_or_else(|| "mailto:hide@localhost".to_owned());
            (targets, subject)
        };
        let mut jobs = Vec::new();
        for notice in notices {
            if self.viewed(&notice.key, projection) {
                hide_core::diagnostic!(json!({
                    "component": "mobile_push", "kind": "push.skipped", "reason": "viewing",
                }));
                continue;
            }
            let generation = self.lock().live.stamp(notice.key.tag());
            let own = push::is_own(&notice.key);
            for (phone_id, route, opens_own) in &targets {
                if own && !opens_own {
                    continue;
                }
                // A withdrawable job or held notice must never own a close.
                match self.push_payload(&notice, &BTreeSet::new()) {
                    Ok(mut payload) => {
                        if let Some(agent) = projection.find(&notice.key) {
                            push::with_ask(&mut payload, agent);
                        }
                        jobs.push(Job {
                            phone_id: phone_id.clone(),
                            route: route.clone(),
                            notice: Outgoing {
                                payload,
                                generation: Some(generation),
                                placed: placed.contains(&notice.key),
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
        tokio::task::spawn_blocking(move || mobile.send_jobs(jobs, &subject));
    }

    /// Sends the jobs of one burst in order, on a blocking thread. Each is
    /// checked right before it goes: one whose root stopped waiting since
    /// `deliver` made it is withdrawn, not sent or held.
    fn send_jobs(&self, jobs: Vec<Job>, subject: &str) -> Vec<Handoff> {
        let mut outcomes = Vec::new();
        for Job {
            phone_id,
            route,
            notice,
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
                        && phone.opens_own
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

/// One follower pass's judgement of the projection `current` for each side
/// that wants it: the phones' push transitions while Mobile keeps the
/// follower (`phone_on`), the computers' while one could show a notice (B38,
/// `DesktopNotices::judging`). A projection that `changed` is observed by
/// each side on; once `read`, a side that is on but unseeded is seeded from
/// what this follower last read, so a wait that began while that side was off
/// is never announced late (B33). The phones' notices due `at`, the ones no
/// computer took, and the agents whose notices to close are returned; a
/// computer's go out as a frame here or on its stream.
fn judge_pass(
    phone: &mut push::PhoneNotices,
    phone_mode: Option<PushMode>,
    desktop: &crate::desktop_notices::DesktopNotices,
    lines: push::TurnLines<'_>,
    changed: bool,
    read: bool,
    at: std::time::Instant,
) -> Option<Judged> {
    let (current, own) = (lines.agents, lines.own);
    let phone_on = phone_mode.is_some();
    let (mut notices, mut seen, mut placed) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
    // What another computer was handed and did not take by now goes to its
    // next place first (B71), so the phones' rest is read as it stands then.
    let mut fallen = desktop.expire(at);
    let resting = || phone_mode.is_some_and(|mode| !push::mode_allows(mode, desktop.rests_phone()));
    // The lines of 내 차례 that are no agent's come from the phones' own
    // frames, so they are judged when they moved though no agent did.
    if phone_on && (changed || phone.own_moved(own)) {
        (notices, seen) = phone.observe_with_rest(current, own, at, resting(), changed);
    }
    if changed && desktop.judging() {
        fallen.extend(desktop.observe(current, at));
    }
    if !phone_on {
        phone.reset();
    } else if read && !phone.seeded() {
        phone.seed(current, own, at);
    }
    if read && desktop.seed_pending() {
        desktop.observe(current, at);
    }
    if phone_on {
        notices.extend(phone.due(current, at));
        if resting() {
            notices.clear();
        }
        // The phones are the place of a notice no computer took, or could
        // be handed: it goes though a computer is in use.
        let theirs = phone.fall(&fallen, current);
        placed.extend(theirs.iter().map(|notice| notice.key.clone()));
        notices.extend(theirs);
    }
    (!notices.is_empty() || !seen.is_empty()).then_some(Judged {
        notices,
        placed,
        seen,
    })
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
    Mobile::start(Config {
        state_dir: directory.join("state"),
        home: directory.to_path_buf(),
        port: 0,
        relay_url: crate::env::RELAY_URL.to_owned(),
        cli: tailscale::CliSource {
            pinned: None,
            search_path: None,
        },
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
        browser_control: Arc::default(),
        attachments: Arc::new(crate::attachments::Attachments::new(
            &directory.join("state"),
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop_notices::DesktopNotices;
    use hide_core::agent_state::phone::project;

    /// The automations and missions the core counts as the operator's turn
    /// reach the phone's frames through the rest the phone loop keeps: a
    /// stopped automation as `asks`, a once one whose run ended as `looks`, a
    /// mission as the missions frame's `asks`; a count elsewhere in the scope
    /// moves nothing (mission-104).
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

    #[test]
    fn the_cores_needs_you_lines_reach_the_phones_frames_through_the_rest() {
        use hide_core::automations::{
            AgentChoice, AutomationSnapshot, AutomationsSnapshot, Folder,
        };
        let options: hide_core::CoreOptions = serde_json::from_value(json!({
            "schema_version": 2, "node_id": "test-node", "app_state_path": ""
        }))
        .unwrap();
        let mut snapshot = hide_core::Snapshot::initial(&options);
        snapshot.navigator.agent_scope.automation_asks = vec!["stopped".into()];
        snapshot.navigator.agent_scope.automation_looks = vec!["once".into()];
        snapshot.navigator.agent_scope.mission_asks = vec!["m1".into()];
        // Hide Bot's asks stay on the desktop (PRD hide-bot-threads D-29).
        snapshot.navigator.agent_scope.desk_asks = vec![3];
        let first = hide_core::RestSections::capture(&snapshot, None, 1);
        let mut kept = Value::Null;
        assert!(projection::update_inputs(&mut kept, &first, 0).unwrap());
        assert_eq!(kept["navigator"]["agent_scope"].get("desk_asks"), None);
        // The missions section as the core writes one waiting mission.
        kept["missions"] = json!({"items": [{
            "id": "m1", "title": "Ship", "device_id": "test-node", "status": "running",
            "conductor": {"pane_id": "w1:p1", "name": "Conductor", "agent_kind": "claude",
                          "present": true, "takes_answers": true},
            "created_at_unix_ms": 1,
        }]});
        let missions = PhoneMissions::project(&kept, "test-node", &project(&kept, "test-node"));
        assert_eq!(missions.asks, ["m1"]);
        let (asks, looks) = automation_asks(&kept);
        assert_eq!(
            (asks.as_slice(), looks.as_slice()),
            (&["stopped".to_owned()][..], &["once".to_owned()][..])
        );

        let item = |id: &str| AutomationSnapshot {
            id: id.into(),
            name: id.into(),
            task: "Look".into(),
            schedule: serde_json::from_value(json!({"kind": "daily", "time": "09:00"})).unwrap(),
            reads_as: serde_json::from_value(json!({"kind": "daily", "time": "09:00"})).unwrap(),
            next_run_at_unix_ms: None,
            agent: AgentChoice {
                kind: "claude".into(),
                profile: None,
                model: None,
                effort: None,
            },
            folder: Folder {
                path: "/srv/notes".into(),
                default: true,
                worktree: false,
            },
            paused: None,
            running: false,
            done: id == "once",
            look_run: (id == "once").then_some(1),
            unseen: 0,
            recent_spend: None,
            records: Vec::new(),
        };
        let section = AutomationsSnapshot {
            items: vec![item("stopped"), item("once"), item("other")],
            ..AutomationsSnapshot::default()
        };
        let frame =
            phone::automations_frame(&PhoneAutomations::project(Some(&section), &asks, &looks));
        assert_eq!(
            (&frame["asks"], &frame["looks"]),
            (&json!(["stopped"]), &json!(["once"]))
        );

        snapshot.navigator.agent_scope.overview_needs_you = 7;
        let counted = hide_core::RestSections::capture(&snapshot, Some(&first), 2);
        assert!(
            !projection::update_inputs(&mut kept, &counted, 1).unwrap(),
            "a count moves no phone input"
        );
        snapshot.navigator.agent_scope.automation_looks.clear();
        let opened = hide_core::RestSections::capture(&snapshot, Some(&counted), 3);
        assert!(projection::update_inputs(&mut kept, &opened, 2).unwrap());
        assert_eq!(automation_asks(&kept).1, Vec::<String>::new());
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

    /// What one pass hands each side, the phones' after their notices'
    /// moment is up: the phones' notice count, and whether a desktop frame
    /// went out.
    fn pass(
        phone: &mut push::PhoneNotices,
        phone_on: bool,
        desktop: &DesktopNotices,
        current: &Projection,
    ) -> (usize, bool) {
        let mut frames = desktop.subscribe();
        let at = std::time::Instant::now();
        let phones = [(true, at), (false, at + push::SETTLE)]
            .into_iter()
            .filter_map(|(changed, at)| {
                judge_pass(
                    phone,
                    phone_on.then_some(PushMode::AppClosed),
                    desktop,
                    push::TurnLines {
                        agents: current,
                        own: &push::OwnLines::default(),
                    },
                    changed,
                    true,
                    at,
                )
            })
            .map(|judged| judged.notices.len())
            .sum();
        (phones, frames.try_recv().is_ok())
    }

    /// PRD device-connect-iroh B71: while another computer is the place the
    /// phones rest, and a wait that computer did not take in time is the
    /// phones' at once, on the timer alone.
    #[test]
    fn a_wait_the_other_computer_did_not_take_reaches_the_phones() {
        struct Taking;
        impl crate::desktop_notices::Computers for Taking {
            fn tell(&self, _: &str, _: hide_peer::protocol::core::CoreMessage) -> bool {
                true
            }
        }
        let mut phone = push::PhoneNotices::default();
        let desktop = DesktopNotices::new();
        desktop.set_computers(Arc::new(Taking));
        desktop.peer_seat(
            "macbook",
            hide_core::notice_place::Seat {
                input: Some(std::time::Duration::ZERO),
                shows: true,
                phone: None,
            },
        );
        let at = std::time::Instant::now();
        let mut judge = |current: &Projection, changed, at| {
            judge_pass(
                &mut phone,
                Some(PushMode::AppClosed),
                &desktop,
                push::TurnLines {
                    agents: current,
                    own: &push::OwnLines::default(),
                },
                changed,
                true,
                at,
            )
            .map(|judged| judged.notices.len())
        };
        assert_eq!(judge(&projected("working", "none"), true, at), None);
        let waiting = projected("needs_you", "approval");
        assert_eq!(judge(&waiting, true, at), None);
        assert_eq!(
            judge(&waiting, false, at + push::SETTLE),
            None,
            "the computer has the notice"
        );
        let late = at + hide_core::notice_place::TAKEN_WITHIN;
        assert_eq!(desktop.next_due(), Some(late));
        assert_eq!(judge(&waiting, false, late), Some(1));
        assert_eq!(judge(&waiting, false, late), None, "sent once");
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
    /// one more wait is the phones' and is sent once though the phones
    /// rest; a wait of the ordinary kind is still held back there.
    #[tokio::test]
    async fn a_wait_no_computer_can_be_handed_reaches_the_phones_though_one_is_in_use() {
        use crate::desktop_notices::MAX_HANDED;
        struct Taking;
        impl crate::desktop_notices::Computers for Taking {
            fn tell(&self, _: &str, _: hide_peer::protocol::core::CoreMessage) -> bool {
                true
            }
        }
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = test_mobile_with(directory.path(), &gate, Arc::new(DesktopNotices::new()));
        let desktop = &mobile.config.desktop;
        desktop.set_computers(Arc::new(Taking));
        desktop.peer_seat(
            "macbook",
            hide_core::notice_place::Seat {
                input: Some(std::time::Duration::ZERO),
                shows: true,
                phone: None,
            },
        );
        let at = std::time::Instant::now();
        let judge = |current: &Projection| {
            let mut inner = mobile.lock();
            judge_pass(
                &mut inner.phone_notices,
                Some(PushMode::AppClosed),
                desktop,
                push::TurnLines {
                    agents: current,
                    own: &push::OwnLines::default(),
                },
                true,
                true,
                at,
            )
        };
        assert_eq!(judge(&roots(MAX_HANDED + 1, 0)), None);
        assert_eq!(
            judge(&roots(MAX_HANDED + 1, MAX_HANDED)),
            None,
            "the computer has them all"
        );
        let over = roots(MAX_HANDED + 1, MAX_HANDED + 1);
        let judged = judge(&over).expect("one more wait");
        assert!(desktop.rests_phone(), "the computer is still in use");
        assert_eq!(judged.notices.len(), 1);
        let notice = &judged.notices[0];
        assert_eq!(notice.key.pane_id, format!("w1:p{MAX_HANDED}"));
        assert_eq!(judged.placed, BTreeSet::from([notice.key.clone()]));
        assert_eq!(judge(&over), None, "sent once");

        // The send boundary, where the phones' rest is asked again: the
        // placed notice goes, and one of the ordinary kind does not.
        let job = |placed| Job {
            phone_id: "phone".to_owned(),
            route: Route::App,
            notice: Outgoing {
                payload: tagged(&notice.key.tag()),
                generation: Some(mobile.lock().live.stamp(notice.key.tag())),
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

    /// PRD device-connect-iroh B59, where two Hides can connect: a new wait
    /// is announced in one place, the computer while someone uses it and its
    /// window shows notices, and the phones otherwise.
    #[test]
    fn where_hides_connect_a_new_wait_is_announced_in_one_place() {
        for (phone_on, desktop_on, in_use) in [
            (true, true, true),
            (true, true, false),
            (true, false, true),
            (false, true, true),
            (false, true, false),
            (false, false, false),
        ] {
            let label = format!("phone {phone_on}, desktop {desktop_on}, in use {in_use}");
            let mut phone = push::PhoneNotices::default();
            let desktop = DesktopNotices::new();
            desktop.set(1, desktop_on);
            desktop.set_waiting(1, desktop_on);
            desktop.activity(1, in_use);
            assert_eq!(
                pass(
                    &mut phone,
                    phone_on,
                    &desktop,
                    &projected("working", "none")
                ),
                (0, false),
                "{label}: the first read only seeds"
            );
            assert_eq!(
                pass(
                    &mut phone,
                    phone_on,
                    &desktop,
                    &projected("needs_you", "approval")
                ),
                if desktop_on && in_use {
                    (0, true)
                } else {
                    (usize::from(phone_on), false)
                },
                "{label}: a new wait is announced in one place"
            );
        }

        // Only Done notices are on in the window of a computer in use: the
        // phones do not rest for a wait the computer does not show, and the
        // window itself leaves the frame's wait out.
        let mut phone = push::PhoneNotices::default();
        let desktop = DesktopNotices::new();
        desktop.set(1, true);
        desktop.activity(1, true);
        pass(&mut phone, true, &desktop, &projected("working", "none"));
        assert_eq!(
            pass(
                &mut phone,
                true,
                &desktop,
                &projected("needs_you", "approval")
            ),
            (1, true)
        );
    }

    /// B38, B33, with the computer in use and its window showing no waits,
    /// so the phones do not rest: each side judges the shared projection only
    /// while it is on, a side turned on later is seeded by what was already
    /// waiting, and the other side's switch never changes what a side
    /// announces.
    #[test]
    fn each_side_announces_only_while_on_and_a_late_side_is_seeded_not_told() {
        for (phone_on, desktop_on) in [(true, true), (true, false), (false, true), (false, false)] {
            let label = format!("phone {phone_on}, desktop {desktop_on}");
            let mut phone = push::PhoneNotices::default();
            let desktop = DesktopNotices::default();
            desktop.set(1, desktop_on);
            // The computer is in use, so a notice may reach its window.
            desktop.activity(1, true);
            assert_eq!(
                pass(
                    &mut phone,
                    phone_on,
                    &desktop,
                    &projected("working", "none")
                ),
                (0, false),
                "{label}: the first read only seeds"
            );
            assert_eq!(
                pass(
                    &mut phone,
                    phone_on,
                    &desktop,
                    &projected("needs_you", "approval")
                ),
                (usize::from(phone_on), desktop_on),
                "{label}: a new wait is announced by each side that is on"
            );
        }

        // A side turned on while an agent already waits is seeded, not told,
        // and the other side keeps announcing as before.
        let mut phone = push::PhoneNotices::default();
        let desktop = DesktopNotices::default();
        let waiting = projected("needs_you", "approval");
        assert_eq!(
            pass(&mut phone, true, &desktop, &projected("working", "none")),
            (0, false)
        );
        assert_eq!(pass(&mut phone, true, &desktop, &waiting), (1, false));
        desktop.set(1, true);
        // The computer is in use, so a notice may reach its window.
        desktop.activity(1, true);
        let mut frames = desktop.subscribe();
        assert!(
            judge_pass(
                &mut phone,
                Some(PushMode::AppClosed),
                &desktop,
                push::TurnLines {
                    agents: &waiting,
                    own: &push::OwnLines::default()
                },
                false,
                true,
                std::time::Instant::now()
            )
            .is_none()
        );
        assert!(
            frames.try_recv().is_err(),
            "the desktop is seeded with the wait that was there"
        );
        assert!(
            pass(&mut phone, true, &desktop, &projected("seen", "none")).1,
            "and clears it once seen"
        );

        let mut phone = push::PhoneNotices::default();
        let desktop = DesktopNotices::default();
        desktop.set(1, true);
        // The computer is in use, so a notice may reach its window.
        desktop.activity(1, true);
        assert_eq!(
            pass(&mut phone, false, &desktop, &projected("working", "none")),
            (0, false)
        );
        assert_eq!(pass(&mut phone, false, &desktop, &waiting), (0, true));
        assert!(
            judge_pass(
                &mut phone,
                Some(PushMode::AppClosed),
                &desktop,
                push::TurnLines {
                    agents: &waiting,
                    own: &push::OwnLines::default()
                },
                false,
                true,
                std::time::Instant::now()
            )
            .is_none(),
            "Mobile turned on later is seeded with the wait, not told"
        );
        assert_eq!(
            pass(&mut phone, true, &desktop, &projected("working", "none")),
            (0, false)
        );
        assert_eq!(pass(&mut phone, true, &desktop, &waiting), (1, true));
    }
    fn tagged(tag: &str) -> Value {
        json!({"tag": tag, "state": "needs_you", "title": tag})
    }

    /// A notice on its way that the place rule did not give the phones.
    fn outgoing(payload: Value, generation: Option<u64>) -> Outgoing {
        Outgoing {
            payload,
            generation,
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
