//! One phone's encrypted session (PRD D-04, D-13, D-16, D-17), whichever
//! road it came by: a relay `peer_joined` (`relay.rs`) or the direct door on
//! the tailnet (`direct.rs`) hand the same Noise session here.
//!
//! The first frame names it: `{client_kind: "phone", token}` for a paired
//! phone, `{client_kind: "phone", pair, name}` to pair with the live code.
//! After that the phone may only: open one agent's detail, choose its
//! conversation or its terminal, ask for older messages or more rows, close
//! it, send that pane a reply, one key or its interrupt, open the start sheet and start an
//! agent from it, wake a sleeping agent in its pane, wake or inspect a listed
//! sleeping conversation, answer the decision a listed mission waits on
//! (`answer_mission`), read, merge or hand to an agent a listed pull request
//! (`read_pr`, `read_pr_file`, `merge_pr`, `read_pr_feedback`, `delegate_pr`), press on the
//! open detail's waiting words (`queue`), register or
//! report its push subscription, ask whether hided still answers (`ping`),
//! confirm what it has read (`ack`), and look at one View an agent of its
//! open detail opened (`look_open`, `look_ack`, `look_seen`), a kept picture
//! of a done mission step its mission frame lists, or a picture Hide kept as
//! a sent file, by that file's name (`still_open`). Anything else is refused
//! and recorded.
//! It never receives a path, a setting or the core's snapshot, and a file
//! only as the content of a View that is open now, asked for by its id, or
//! as a listed picture or a sent one, asked for by its name (`looks.rs`); the
//! one setting is the interface language, which rides each `agents` frame so
//! the phone speaks the language the operator chose.
//!
//! Every frame to the phone goes through `encode` and then the session's
//! Noise encryption, on both roads, and waits for the phone's room in the
//! connection's one ledger first (`pace.rs`): the relay refuses a phone it
//! holds more than eight envelopes for (`outbound_queue`).

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::Message;
use hide_core::agent_state::phone::{DormantPhase, FRAME_LIMIT, SleepId, wire_len};
use hide_holder_protocol::{MAX_COLS, MAX_READ_BYTES, styled};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::ask;
use super::calls::Calls;
use super::conversation::{self, Form, Tail, Transcript};
use super::looks;
use super::pace::{self, Pace};
use super::pane::{self, PaneError};
use super::projection::{
    AgentKey, PhoneAutomations, PhoneMissions, PhoneNotices, PhonePrs, PhoneUsage, Projection,
};
use super::prs;
use super::store::{ApnsRegistration, FcmRegistration, Notifications, PushSubscription};
use super::{InputState, Mobile, PhoneMeta, Reservation, Road};
use hide_core::operator_input::{self, Typed};
use hide_session::thread::HideCall;

/// How often an open detail reads its pane again.
const DETAIL_INTERVAL: Duration = Duration::from_secs(1);
/// The largest frame a phone may send.
pub(super) const MAX_FRAME: usize = 16 * 1024;
/// How often this loop checks the phone's silence.
const PING_INTERVAL: Duration = Duration::from_secs(20);
/// A phone that sent nothing for this long is gone: a socket can stay
/// half-open for minutes, holding a "viewing" that would hold back its push
/// (B33). The phone keeps it alive with its own JSON ping.
const SILENT_LIMIT: Duration = Duration::from_secs(45);
/// How long one frame may take to leave: a send into a half-open socket
/// whose buffer is full would otherwise block the loop, and with it the
/// ping, the silent limit and a close for eviction or revoke.
const SEND_LIMIT: Duration = Duration::from_secs(10);
// The list frames' budget is the relay's message limit (hide-core names it
// without linking the relay crate).
const _: () = assert!(FRAME_LIMIT == hide_relay_protocol::noise::MAX_MESSAGE);

/// Why a phone's connection ended, by the first that knew: its own loop, the
/// one that asked it to close (`LivePhone::end`), or the carrier (`relay.rs`,
/// `direct.rs`) that stops the loop's task and leaves it no moment to say so
/// itself. `phone.disconnected` records it.
#[derive(Clone, Default)]
pub(super) struct Ended(Arc<std::sync::OnceLock<&'static str>>);

impl Ended {
    pub(super) fn because(&self, reason: &'static str) {
        let _ = self.0.set(reason);
    }

    /// The carrier itself ended when nobody said more: the relay's link was
    /// lost, or Hide stopped.
    pub(super) fn reason(&self) -> &'static str {
        self.0.get().copied().unwrap_or("link_ended")
    }
}

/// Sends one message; false when the socket failed or stalled past
/// `SEND_LIMIT`, and the connection should end.
async fn send(socket: &mut Socket, message: Message, phone_id: &str) -> bool {
    match tokio::time::timeout(SEND_LIMIT, socket.send(message)).await {
        Ok(Ok(())) => true,
        Ok(Err(())) => {
            socket.ended.because("send_failed");
            hide_core::diagnostic!(
                json!({"component":"mobile_phone", "kind":"phone.send_failed", "phone_id":phone_id})
            );
            false
        }
        Err(_) => {
            socket.ended.because("stalled");
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phone.stalled", "phone_id": phone_id,
            }));
            false
        }
    }
}

/// The one function every application frame to a phone passes through: it
/// leaves this boundary only as authenticated ciphertext, on either road.
fn encode(
    text: String,
    session: &mut hide_relay_protocol::noise::Session,
) -> Result<Vec<Message>, hide_relay_protocol::Error> {
    Ok(session
        .send_message(text.as_bytes())?
        .into_iter()
        .map(|bytes| Message::Binary(bytes.into()))
        .collect())
}

/// The text that goes to the phone for `frame`. A frame past
/// [`FRAME_LIMIT`] is never handed to the relay, which would close the
/// session over it and the phone would reconnect into the same frame: it is
/// logged and the connection stays, and when its kind has a failure the
/// phone already reads ([`over_limit_answer`]) that is sent in its place, so
/// the request it answers is not left waiting; else nothing is sent.
fn wire_text(frame: &Value, phone_id: &str) -> Option<String> {
    let text = frame.to_string();
    if text.len() <= FRAME_LIMIT {
        return Some(text);
    }
    let answer = over_limit_answer(frame);
    hide_core::diagnostic!(json!({
        "component": "mobile_phone", "kind": "phone.frame_too_large", "phone_id": phone_id,
        "frame": frame.get("type"), "bytes": text.len(), "limit": FRAME_LIMIT,
        "answered": answer.as_ref().and_then(|answer| answer.get("type")),
    }));
    answer.map(|answer| answer.to_string())
}

/// Sends one frame at once, past the ledger; false when the connection
/// should end. Only the `refused` that ends a connection goes this way, the
/// one message the ledger leaves room for (`pace::WINDOW`).
async fn send_frame(socket: &mut Socket, frame: &Value, phone_id: &str) -> bool {
    match wire_text(frame, phone_id) {
        Some(text) => send_text(socket, text, phone_id).await,
        None => true,
    }
}

/// Messages waiting for the phone's room past which the phone is taken to be
/// not reading what it asks for. A list never waits twice, since the loop
/// reads a list's newest value only once nothing waits; the first lists (ten
/// with `paired`) and the answers to the phone's requests do, and those
/// cannot be dropped, each answering a request. The phone has at most eight
/// requests unread here at a time (`relay::INBOUND_QUEUE`), so only one that
/// keeps asking past sixty-four answers it has not read gets here: its
/// connection ends (`phone.behind`), and it reconnects to fresh lists.
const WAITING: usize = 64;

/// What the socket loop is to send the phone, oldest first: every frame
/// passes here and leaves as the connection's ledger has room for it.
#[derive(Default)]
struct Outbox(std::collections::VecDeque<Waiting>);

struct Waiting {
    text: String,
    /// It carries a View's content (`looks::is_content`).
    content: bool,
}

impl Outbox {
    fn queue(&mut self, frame: &Value, phone_id: &str) {
        if let Some(text) = wire_text(frame, phone_id) {
            let content = looks::is_content(frame);
            self.0.push_back(Waiting { text, content });
        }
    }

    /// Whether nothing waits, so the loop may read the next list or detail
    /// frame; while something does, a list that changes again is read later,
    /// as its newest value.
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Sends what the phone has room for, in order, and charges a View's
    /// content to the Views' share of the relay's day; false when the
    /// connection should end.
    async fn flush(
        &mut self,
        socket: &mut Socket,
        pace: &Pace,
        mobile: &Arc<Mobile>,
        phone_id: &str,
    ) -> bool {
        while let Some(next) = self.0.front() {
            if !pace.take(pace::envelopes(next.text.len())) {
                break;
            }
            let Some(next) = self.0.pop_front() else {
                break;
            };
            let before = socket.sent;
            if !send_text(socket, next.text, phone_id).await {
                return false;
            }
            if next.content && socket.road == Road::Relay {
                mobile.charge_look(socket.sent - before);
            }
        }
        if self.0.len() > WAITING {
            socket.ended.because("behind");
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "phone.behind", "phone_id": phone_id,
                "waiting": self.0.len(),
            }));
            return false;
        }
        true
    }
}

/// What a phone registration reads: lines beyond an agent row (`own`),
/// batches (`list`), and the standing tags (`notice_state`).
fn opens(message: &Value) -> super::store::Opens {
    let says = |word: &str| {
        message
            .get("opens")
            .and_then(Value::as_array)
            .is_some_and(|opens| opens.iter().any(|one| one == word))
    };
    super::store::Opens {
        own: says("own"),
        list: says("list"),
        notice_state: says("notice_state"),
    }
}

/// The failure a phone already reads for the request a frame past the limit
/// answers, or none when that kind has none to give: `rows` (an open or a
/// `more`) reads `unavailable`, `look_changes` (a `look_open`) reads the
/// View as `too_large`, and a `bot_thread_result` is refused `too_large`
/// under its request id, which the phone reads as a failed read or send. Every other frame is bounded where it is built, or
/// its kind has no failure the phone knows, and is only logged.
fn over_limit_answer(frame: &Value) -> Option<Value> {
    match frame.get("type").and_then(Value::as_str)? {
        "rows" => Some(json!({
            "type": "rows", "device_id": frame.get("device_id"), "pane_id": frame.get("pane_id"),
            "state": PaneError::Unavailable(String::new()).reason(),
        })),
        "look_changes" => Some(json!({
            "type": "look_result", "request_id": frame.get("request_id"),
            "view_id": frame.get("view_id"), "state": "too_large",
        })),
        "bot_thread_result" => Some(json!({
            "type": "bot_thread_result", "request_id": frame.get("request_id"),
            "ok": false, "code": "too_large",
        })),
        _ => None,
    }
}

async fn send_text(socket: &mut Socket, text: String, phone_id: &str) -> bool {
    let messages = match encode(text, &mut socket.session) {
        Ok(messages) => messages,
        Err(reason) => {
            socket.ended.because("encode_failed");
            hide_core::diagnostic!(
                json!({"component":"mobile_phone", "kind":"phone.encode_failed", "phone_id":phone_id, "reason":reason.to_string()})
            );
            return false;
        }
    };
    for message in messages {
        if !send(socket, message, phone_id).await {
            return false;
        }
    }
    true
}

/// One phone's end-to-end encrypted session over a stream of envelopes: the
/// relay's routed frames or the direct door's own socket, which `road`
/// names. Both carry the same Noise session; only the carrier differs.
pub(super) struct Socket {
    session: hide_relay_protocol::noise::Session,
    incoming: mpsc::Receiver<Vec<u8>>,
    outgoing: mpsc::Sender<super::relay::Output>,
    clock: tokio::time::Instant,
    timer: tokio::time::Interval,
    connection: u32,
    road: Road,
    /// Bytes of the envelopes handed to the carrier, which the relay counts
    /// as they are.
    sent: u64,
    pub(super) ended: Ended,
}
impl Socket {
    pub(super) fn new(
        session: hide_relay_protocol::noise::Session,
        incoming: mpsc::Receiver<Vec<u8>>,
        outgoing: mpsc::Sender<super::relay::Output>,
        connection: u32,
        road: Road,
    ) -> Self {
        let mut timer = tokio::time::interval(Duration::from_secs(1));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        Self {
            session,
            incoming,
            outgoing,
            clock: tokio::time::Instant::now(),
            timer,
            connection,
            road,
            sent: 0,
            ended: Ended::default(),
        }
    }
    /// Queues one envelope on the carrier, waiting for a place in its queue,
    /// which the caller bounds (`SEND_LIMIT`): a burst waits there rather
    /// than failing the connection.
    async fn send(&mut self, message: Message) -> Result<(), ()> {
        match message {
            Message::Binary(bytes) => {
                self.sent += bytes.len() as u64;
                self.outgoing
                    .send(super::relay::Output::Frame {
                        connection: self.connection,
                        bytes: bytes.to_vec(),
                    })
                    .await
                    .map_err(|_| ())
            }
            // Liveness uses the phone protocol's JSON ping. Closing the
            // serving task tells the carrier to close the phone's socket.
            Message::Ping(_) | Message::Close(_) => Ok(()),
            _ => Err(()),
        }
    }
    /// Encrypts `text` as one Noise application message and queues every
    /// resulting envelope on the carrier channel within `SEND_LIMIT`.
    pub(super) async fn send_encrypted_text(&mut self, text: &str) -> bool {
        let Ok(frames) = self.session.send_message(text.as_bytes()) else {
            return false;
        };
        for bytes in frames {
            let sent = tokio::time::timeout(
                SEND_LIMIT,
                self.outgoing.send(super::relay::Output::Frame {
                    connection: self.connection,
                    bytes,
                }),
            )
            .await;
            if !matches!(sent, Ok(Ok(()))) {
                return false;
            }
        }
        true
    }
    pub(super) async fn recv(&mut self) -> Option<Result<Message, ()>> {
        loop {
            let result = tokio::select! {
                incoming = self.incoming.recv() => {
                    let bytes = incoming?;
                    self.session.recv_message(&bytes, self.clock.elapsed().as_millis() as u64)
                },
                _ = self.timer.tick() => {
                    self.session.check_timeout(self.clock.elapsed().as_millis() as u64).map(|()| None)
                },
            };
            match result {
                Ok(Some(bytes)) => {
                    return Some(
                        String::from_utf8(bytes)
                            .map(|text| Message::Text(text.into()))
                            .map_err(|_| ()),
                    );
                }
                Ok(None) => {}
                Err(reason) => {
                    self.ended.because("cipher_refused");
                    hide_core::diagnostic!(
                        json!({"component":"mobile_relay", "kind":"phone.cipher_refused",
                        "connection":self.connection, "road": self.road.as_str(), "reason":reason.to_string()})
                    );
                    return Some(Err(()));
                }
            }
        }
    }
}

pub(super) fn refusal_logged(kind: &str, phone_id: Option<&str>, reason: &str) {
    hide_core::diagnostic!(json!({
        "component": "mobile_phone", "kind": kind, "phone_id": phone_id, "reason": reason,
    }));
}

/// How long a refused phone has to say it read why before its connection is
/// closed. The relay's routing close goes ahead of what it still holds for
/// the phone (`hide-relay/src/server.rs`), so closing at once can cut the
/// refusal off.
const REFUSAL_READ_LIMIT: Duration = Duration::from_secs(3);

/// Tells the phone why it is refused, the message after the `before` this
/// connection was sent, and waits for the phone to confirm it (`ack`, by
/// count): true only then. A socket that closed proves nothing, since a
/// network that drops closes it too, and a phone of an older bundle that
/// confirms no refusal is given the whole wait. Whatever else the phone still
/// says is read past, since it is let in no more.
async fn refuse(socket: &mut Socket, reason: &str, before: u64) -> bool {
    let refusal = json!({"type": "refused", "reason": reason});
    let sent = tokio::time::timeout(SEND_LIMIT, send_frame(socket, &refusal, "unadmitted")).await;
    if !matches!(sent, Ok(true)) {
        return false;
    }
    tokio::time::timeout(REFUSAL_READ_LIMIT, async {
        while let Some(Ok(message)) = socket.recv().await {
            if let Message::Text(text) = message
                && text.len() <= MAX_FRAME
                && let Ok(said) = serde_json::from_str::<Value>(&text)
                && said["type"] == "ack"
                && said["received"].as_u64() == Some(before + 1)
            {
                return true;
            }
        }
        false
    })
    .await
    .unwrap_or(false)
}

/// Whether a first frame is a phone's.
pub fn is_phone(first: &Value) -> bool {
    first.get("client_kind").and_then(Value::as_str) == Some("phone")
}

/// The list frame and how many agents it left out to fit one relay message
/// (`Projection::wire`), which the phone shows as a line under the list.
fn agents_frame(projection: &Projection) -> (Value, usize) {
    let wire = projection.wire();
    let frame = json!({
        "type": "agents",
        "groups": wire.groups,
        "omitted": wire.omitted,
        // The Mac and the devices it reaches, for the header and the device sheet.
        "devices": projection.devices,
        // The core's language as stored, or null to follow the phone's own.
        "interface_language": projection.interface_language,
        // The operator's palette; the phone keeps its own light or dark.
        "color_theme": projection.color_theme,
        // The operator's copies of built-in agents, which name their rows.
        "agent_copies": projection.agent_copies,
    });
    (frame, wire.omitted)
}

/// Records when a connection's list first leaves agents out, not on every
/// change while it stays over (the count is in the frame).
fn note_agents_omitted(phone_id: &str, before: &mut usize, omitted: usize) {
    if omitted > 0 && *before == 0 {
        hide_core::diagnostic!(json!({
            "component": "mobile_phone", "kind": "agents.capped", "phone_id": phone_id,
            "omitted": omitted, "budget": hide_core::agent_state::phone::LIST_BUDGET,
        }));
    }
    *before = omitted;
}

/// The missions the phone lists (PRD mobile-companion-ui B28, B31-B36): the
/// record's trimmed projection, republished when it changes; which of them
/// stand in 내 차례 is the `notices` frame's.
fn missions_frame(missions: &PhoneMissions) -> Value {
    json!({
        "type": "missions", "items": missions.items, "failed": missions.failed,
        "omitted": missions.omitted,
    })
}

/// The core's one notice list as the phone reads it (mission-135 phone,
/// `PhoneNotices`): where each mission, automation and Hide Bot thread
/// stands, and the 내 차례 count its 에이전트 tab and its icon show.
pub(super) fn notices_frame(notices: &PhoneNotices) -> Value {
    json!({
        "type": "notices", "items": notices.items, "omitted": notices.omitted,
        "needs_you": notices.needs_you,
    })
}

/// The missions frame to send next and the kept pictures it names, from one
/// read of the projection: the connection lets the phone read those pictures
/// once the frame is sent (`Open::sent_stills`), so a picture published after
/// the frame this connection sent is never read before its own frame.
fn next_missions(
    missions: &mut tokio::sync::watch::Receiver<Arc<PhoneMissions>>,
) -> (Value, std::collections::HashSet<String>) {
    let current = missions.borrow_and_update();
    (missions_frame(&current), looks::picture_names(&current))
}

/// The pull requests the phone lists (PRD mobile-companion-ui B37-B45): the
/// projection's trimmed list with the cards the core holds, republished when
/// it changes.
fn prs_frame(prs: &PhonePrs) -> Value {
    json!({
        "type": "prs", "projects": prs.projects, "items": prs.items,
        "feedback": prs.feedback, "omitted": prs.omitted,
    })
}

/// The automations the phone lists (PRD automations B34, B35): the core's
/// section trimmed to the list and each one's records, republished when it
/// changes; which of them stand in 내 차례 or 읽을 것 is the `notices`
/// frame's.
pub(super) fn automations_frame(automations: &PhoneAutomations) -> Value {
    json!({
        "type": "automations", "items": automations.items, "omitted": automations.omitted,
        "zone": automations.zone, "unreadable": automations.unreadable,
    })
}

/// The agents' usage for a phone that shows it (`PhoneUsage`); none for one
/// that did not ask, and none before the core was read.
fn usage_frame(usage: &PhoneUsage, asked: bool) -> Option<Value> {
    (asked && !usage.agents.is_empty()).then(|| {
        json!({
            "type": "usage", "preferences": usage.preferences, "agents": usage.agents,
        })
    })
}

fn meta_frame(meta: &PhoneMeta) -> Value {
    let mut frame = json!({
        "type": "meta",
        "push_mode": meta.push_mode.as_str(),
        // Other phones on a live connection, for "폰 n대 더 연결됨".
        "other_phones": meta.live_phones.saturating_sub(1),
    });
    // An addition (PRD device-connect-iroh B56): only a computer that opens
    // another names it, and an older bundle ignores the field.
    if !meta.machines.is_empty() {
        frame["machines"] = json!(meta.machines);
    }
    frame
}

/// Which half of a detail the phone shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum View {
    Conversation,
    Terminal,
}

impl View {
    fn of(message: &Value) -> Option<Self> {
        match message.get("view").and_then(Value::as_str) {
            Some("conversation") | None => Some(Self::Conversation),
            Some("terminal") => Some(Self::Terminal),
            Some(_) => None,
        }
    }
}

/// What the phone asked of its open detail.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Ask {
    view: View,
    lines: u32,
    /// How many times the phone came back to the conversation, each of which
    /// is answered: a return right after the terminal was shown leaves the
    /// view as the detail last read it.
    returns: u64,
}

impl Ask {
    /// The phone shows `view` now; whether that is anything to answer.
    fn show(&mut self, view: View) -> bool {
        let changed = self.view != view;
        self.view = view;
        if view == View::Conversation {
            self.returns += 1;
        }
        changed || view == View::Conversation
    }
}

/// What a phone has open: at most one agent's detail, the start sheet, at
/// most one start waiting for the core's answer, and at most one input being
/// written.
struct Open {
    detail: Option<Detail>,
    /// The sheet gets the catalog as it changes.
    sheet: bool,
    /// Not aborted when the connection ends: the start already reached the
    /// core, and settling its request id lets a reconnecting phone's repeat
    /// read the answer. `start::ANSWER_LIMIT` bounds it.
    start: Option<tokio::task::JoinHandle<()>>,
    /// A reply or key being written, which can take a device pane's whole
    /// connection time. Not aborted when the connection ends, for the same
    /// reason as a start: the write may already be on its way and its request
    /// id must be settled. The pane call's own limits bound it.
    input: Option<tokio::task::JoinHandle<()>>,
    /// The question about a message being answered (`known`), which reads
    /// alone; a phone asks one at a time.
    known: Option<tokio::task::JoinHandle<()>>,
    /// Hide Bot calls the core has not answered, at most
    /// [`super::bots::CALLS_MAX`]; past it the next is answered `busy`. Not
    /// aborted when the connection ends, for the same reason as `input`: a
    /// send's request id is settled by its own call, which ends with the
    /// core's answer.
    bot_calls: Vec<tokio::task::JoinHandle<()>>,
    /// The one-time list of the Views of a pane the agent list does not hold.
    /// The next one replaces it, and it ends with the connection.
    unlisted: Option<Unlisted>,
    /// The content of the one View the phone is looking at, sent as the
    /// phone confirms it. It ends with the detail or with the next request:
    /// it only reads, so nothing is owed to a request id.
    look: Option<looks::Transfer>,
    /// Where that content goes, and what holds it. Its ledger is the
    /// connection's, of what was sent and the phone has not confirmed, every
    /// transfer's included: it outlives `look`, since a transfer that ended
    /// leaves its frames in the relay's queue ahead of the next one's.
    outlet: looks::Outlet,
    /// What this phone's bundle draws of a View.
    reads: looks::Reads,
    /// The change list it was sent last, whose files it may ask the lines of.
    lists: looks::Lists,
    /// The kept pictures the mission frame this connection last sent names:
    /// a `still_open` reads only one of them (`looks::picture_names`).
    sent_stills: std::collections::HashSet<String>,
    /// The upload whose refusal was recorded last: the frames of it already
    /// on their way are refused after it, and say nothing new.
    refused_stage: Option<String>,
}

impl Open {
    /// Records why an upload was refused, by the code its frame was
    /// `answer`ed, once for each upload: never its name or a byte of it.
    fn upload_refused(&mut self, phone_id: &str, kind: &str, answer: &Value) {
        let (Some(stage), Some(reason)) = (answer["stage"].as_str(), answer["failed"].as_str())
        else {
            return;
        };
        if self.refused_stage.as_deref() == Some(stage) {
            return;
        }
        self.refused_stage = Some(stage.to_owned());
        hide_core::diagnostic!(json!({
            "component": "mobile_phone", "kind": "phone.upload_refused", "phone_id": phone_id,
            "frame": kind, "reason": reason,
        }));
    }

    fn new(reads: looks::Reads, outlet: looks::Outlet) -> Self {
        Self {
            detail: None,
            sheet: false,
            start: None,
            input: None,
            known: None,
            bot_calls: Vec::new(),
            unlisted: None,
            look: None,
            outlet,
            reads,
            lists: looks::Lists::default(),
            sent_stills: std::collections::HashSet::new(),
            refused_stage: None,
        }
    }
}

/// Runs one slow piece of a phone's work beside the socket loop, so the loop
/// keeps answering `ping`, evictions and revokes while it waits, and sends its
/// answer as a frame. One piece per slot: while it runs, the next is answered
/// with `busy` and does not start.
fn spawn_beside_loop(
    slot: &mut Option<tokio::task::JoinHandle<()>>,
    frames: &mpsc::Sender<Value>,
    busy: Value,
    work: impl Future<Output = Value> + Send + 'static,
) -> Option<Value> {
    if slot.as_ref().is_some_and(|task| !task.is_finished()) {
        return Some(busy);
    }
    let frames = frames.clone();
    *slot = Some(tokio::spawn(async move {
        let _ = frames.send(work.await).await;
    }));
    None
}

struct Unlisted(tokio::task::JoinHandle<()>);

impl Drop for Unlisted {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Detail {
    key: AgentKey,
    ask: tokio::sync::watch::Sender<Ask>,
    /// The agent's ask as the phone was last shown it, which a choice is
    /// checked against before its keys are typed.
    shown: tokio::sync::watch::Receiver<Option<ask::Shown>>,
    /// The cursors of older conversation pages the phone pulled for.
    older: mpsc::Sender<u64>,
    /// The find in its conversation, as the phone last asked it.
    find: tokio::sync::watch::Sender<FindAsk>,
    task: tokio::task::JoinHandle<()>,
}

/// What a phone asks of the find in the open conversation, the last word
/// alone: it asks for a hit only once it was told how many there are.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
enum FindAsk {
    /// None: the conversation stays where a hit took it.
    #[default]
    Over,
    /// The conversation's newest page again, after a hit took it elsewhere.
    Latest,
    Search(String),
    /// The hit counted from the newest, 1 first, of the last search, whose
    /// conversation takes the place of what the phone holds.
    Show(usize),
}

impl FindAsk {
    fn of(message: &Value) -> Option<Self> {
        if message.get("latest") == Some(&Value::Bool(true)) {
            return Some(Self::Latest);
        }
        match (message.get("term"), message.get("show")) {
            (Some(term), None) => term.as_str().map(|term| match term.trim() {
                "" => Self::Over,
                _ => Self::Search(term.to_owned()),
            }),
            (None, Some(show)) => show
                .as_u64()
                .and_then(|at| usize::try_from(at).ok())
                .filter(|at| *at > 0)
                .map(Self::Show),
            _ => None,
        }
    }
}

/// A search of the open conversation, which stops reading once dropped.
struct Search {
    term: String,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    /// None once it was answered with `hits`.
    walk: Option<tokio::task::JoinHandle<Option<hide_core::FoundWords<hide_core::RecordHit>>>>,
    hits: Vec<hide_core::RecordHit>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Search {
    fn start(mobile: &Arc<Mobile>, key: &AgentKey, term: String) -> Self {
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let walk = tokio::task::spawn_blocking({
            let (mobile, cancel) = (Arc::clone(mobile), Arc::clone(&cancel));
            let (pane_id, term) = (key.engine_pane_id().to_owned(), term.clone());
            move || {
                let (source, account) = conversation_source(&mobile, &pane_id).ok()??;
                Transcript::find(
                    &mobile.session_accounts(),
                    &account,
                    &source,
                    &term,
                    &cancel,
                )
                .ok()
            }
        });
        Self {
            term,
            cancel,
            walk: Some(walk),
            hits: Vec::new(),
        }
    }

    /// Waits for the answer and tells it, how many hits there are and never
    /// where; pends once it was told.
    async fn told(&mut self, key: &AgentKey) -> Value {
        let Some(walk) = self.walk.as_mut() else {
            return std::future::pending().await;
        };
        let found = walk.await.ok().flatten();
        self.walk = None;
        let mut frame = json!({
            "type": "found", "device_id": key.device_id, "pane_id": key.pane_id,
            "term": self.term, "total": 0, "truncated": false,
        });
        match found {
            Some(found) => {
                frame["total"] = json!(found.hits.len());
                frame["truncated"] = json!(found.truncated);
                if let Some(reason) = found.unavailable {
                    frame["unavailable"] = json!(reason);
                }
                self.hits = found.hits;
            }
            None => frame["unavailable"] = json!("unavailable"),
        }
        frame
    }
}

impl Drop for Detail {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// What the phone asks of its open detail, at the ends [`Detail`] sends to.
struct DetailAsks {
    ask: tokio::sync::watch::Receiver<Ask>,
    older: mpsc::Receiver<u64>,
    find: tokio::sync::watch::Receiver<FindAsk>,
}

/// Serves the open detail once a second: the conversation while the phone
/// shows it and the pane has one, the pane's rows otherwise, so a pane
/// without a transcript still shows its terminal.
fn spawn_detail(
    mobile: Arc<Mobile>,
    key: AgentKey,
    (form, reads): (Form, looks::Reads),
    frames: mpsc::Sender<Value>,
    DetailAsks {
        ask: mut asks,
        mut older,
        find: mut finds,
    }: DetailAsks,
    shown: tokio::sync::watch::Sender<Option<ask::Shown>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut rows = RowsReader::default();
        let mut transcript: Option<Transcript> = None;
        let mut calls: Option<Calls> = None;
        // Whether the phone was last told the pane has a conversation.
        let mut told: Option<bool> = None;
        // The Views the phone was last told the agent has open.
        let mut told_looks: Option<hide_core::LookViews> = None;
        // The agent's ask and running command the phone was last told.
        let mut told_ask: Option<Value> = None;
        let mut told_running = Value::Null;
        // What the agent asked in the last `ask` frame.
        let mut told_asks: Option<String> = None;
        // The pane's waiting words the phone was last told.
        let mut told_queue: Option<Value> = None;
        // The words the pane's terminal input holds the phone was last told.
        let mut told_leftover: Option<Value> = None;
        let mut search: Option<Search> = None;
        // The phone's returns to the conversation answered so far.
        let mut returns = 0;
        loop {
            let ask = *asks.borrow_and_update();
            // The conversation was not read while the terminal stood: the
            // phone that comes back to it is always answered, with nothing
            // when nothing was said, so it tells what came meanwhile from
            // what is said before the person's eyes.
            let back = ask.view == View::Conversation && ask.returns != returns;
            let mut outgoing = Vec::new();
            outgoing.extend(looks_step(&mobile, &key, reads, &mut told_looks).await);
            outgoing.extend(queue_step(&mobile, &key, &mut told_queue).await);
            outgoing.extend(leftover_step(&mobile, &key, &mut told_leftover).await);
            if ask.view == View::Conversation {
                let follow = follows_calls(&mobile, &key);
                let (next, next_calls, frame) =
                    conversation_step(&mobile, &key, form, transcript.take(), calls.take(), follow)
                        .await;
                transcript = next;
                calls = next_calls;
                returns = ask.returns;
                let running = running(&mobile, &key, calls.as_ref());
                let stand = transcript
                    .as_ref()
                    .and_then(|open| super::projection::conversation_stand(&open.said()?));
                match frame {
                    Some(mut frame) => {
                        frame["running"] = running.clone();
                        told_running = running;
                        // With the words it is of, in the one frame.
                        frame["stand"] = json!(stand);
                        outgoing.push(frame);
                    }
                    // A command started or ended with no message, or the
                    // phone came back to the conversation: it is told its
                    // running line alone.
                    None if transcript.is_some() && (back || running != told_running) => {
                        let mut frame = conversation_frame(
                            &key,
                            "append",
                            &conversation::Page::default(),
                            form,
                            Value::Null,
                        );
                        frame["running"] = running.clone();
                        frame["stand"] = json!(stand);
                        outgoing.push(frame);
                        told_running = running;
                    }
                    None => {}
                }
                if transcript.is_none() && told != Some(false) {
                    outgoing.push(json!({
                        "type": "conversation", "device_id": key.device_id, "pane_id": key.pane_id, "state": "none",
                    }));
                }
                told = Some(transcript.is_some());
            }
            if ask.view == View::Terminal || transcript.is_none() {
                outgoing.extend(rows.read(&mobile, &key, ask.lines).await);
            }
            let current = asked(&mobile, &key, calls.as_ref());
            let frame = current
                .as_ref()
                .map_or(Value::Null, |current| current.frame.clone());
            // Before the frame leaves, so a choice made on it is checked
            // against it.
            shown.send_replace(current);
            let asking = asks_of(&mobile, &key);
            if told_ask.as_ref() != Some(&frame) || told_asks.as_ref() != Some(&asking) {
                // `asks` is an addition an older bundle reads past.
                outgoing.push(json!({
                    "type": "ask", "device_id": key.device_id, "pane_id": key.pane_id, "ask": frame,
                    "asks": asking,
                }));
                told_ask = Some(frame);
                told_asks = Some(asking);
            }
            for frame in outgoing {
                if frames.send(frame).await.is_err() {
                    return;
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(DETAIL_INTERVAL) => {}
                changed = asks.changed() => if changed.is_err() { return },
                frame = async { search.as_mut().unwrap().told(&key).await }, if search.is_some() => {
                    if frames.send(frame).await.is_err() { return; }
                }
                changed = finds.changed() => {
                    if changed.is_err() { return; }
                    let asked = finds.borrow_and_update().clone();
                    match asked {
                        FindAsk::Over => search = None,
                        // The next pass opens the newest page.
                        FindAsk::Latest => transcript = transcript.filter(|open| !open.apart()),
                        FindAsk::Search(term) => search = Some(Search::start(&mobile, &key, term)),
                        FindAsk::Show(index) => {
                            let hit = search.as_ref().and_then(|search| search.hits.get(index - 1));
                            let Some(hit) = hit.cloned() else { continue };
                            let Some((open, mut frame)) = show_hit(&mobile, &key, form, hit).await else {
                                // The record changed under the search: the
                                // phone is told, and searches it again.
                                let term = search.take().map(|search| search.term.clone());
                                let frame = json!({
                                    "type": "found", "device_id": key.device_id, "pane_id": key.pane_id,
                                    "term": term, "total": 0, "truncated": false, "unavailable": "record_changed",
                                });
                                if frames.send(frame).await.is_err() { return; }
                                continue;
                            };
                            frame["found"]["index"] = json!(index);
                            transcript = Some(open);
                            if frames.send(frame).await.is_err() { return; }
                        }
                    }
                }
                Some(cursor) = older.recv() => {
                    let Some((pager, session)) = transcript.as_ref().map(|open| (open.pager(), open.source().session())) else { continue };
                    let reader = Arc::clone(&mobile);
                    let read = tokio::task::spawn_blocking(move || {
                        pager.before(cursor).map(|mut page| {
                            let sessions = sessions_of(&reader, &session, &mut page, form);
                            (page, sessions)
                        })
                    });
                    match read.await {
                        Ok(Ok((page, sessions))) => {
                            if let Some(open) = transcript.as_mut() {
                                open.remember_replies(&page);
                            }
                            let mut frame = conversation_frame(&key, "older", &page, form, sessions);
                            frame["before"] = json!(page.before);
                            if frames.send(frame).await.is_err() { return; }
                        }
                        Ok(Err(error)) => conversation_failed(&error.to_string()),
                        Err(error) => conversation_failed(&error.to_string()),
                    }
                }
            }
        }
    })
}

/// The conversation around one hit of a find, in place of what the phone
/// holds: a `reset` of its own that says which update was found.
async fn show_hit(
    mobile: &Arc<Mobile>,
    key: &AgentKey,
    form: Form,
    hit: hide_core::RecordHit,
) -> Option<(Transcript, Value)> {
    let (reader, pane_id) = (Arc::clone(mobile), key.engine_pane_id().to_owned());
    let opened = tokio::task::spawn_blocking(move || {
        let (source, account) = conversation_source(&reader, &pane_id).ok()??;
        let session = source.session();
        let (open, mut page, found) =
            Transcript::open_at(&reader.session_accounts(), &account, source, form, &hit)
                .map_err(|error| conversation_failed(&format!("find: {error}")))
                .ok()?;
        let sessions = sessions_of(&reader, &session, &mut page, form);
        Some((open, page, sessions, found))
    })
    .await
    .ok()
    .flatten()?;
    let (open, page, sessions, found) = opened;
    let mut frame = conversation_frame(key, "reset", &page, form, sessions);
    frame["before"] = json!(page.before);
    frame["session"] = json!(open.source().name());
    frame["found"] = json!({"id": found});
    Some((open, frame))
}

/// The Views the agent in the pane `key` names has open, asked of the core on
/// a blocking thread: its owner thread answers, and no worker of the runtime
/// waits for it. Every look path reads the phone's pane id here first, so the
/// id has one spelling past this point: this machine's pane by the engine's
/// id, a device's by its device address, as the phone list spells them. A
/// `remote:<this node>` address names no device's pane (no device is
/// registered under the node's own id, `PaneAddress::named`), and a guest's
/// or another core's pane is none the phone was shown, so each reads nothing;
/// the catalog, the agent row, the tool gate and the registrations the core
/// asks then all see the id as it was listed. A key that names a pane under
/// another device than the pane's own reads nothing either.
async fn agent_looks(
    mobile: &Arc<Mobile>,
    key: &AgentKey,
) -> Result<Option<hide_core::LookViews>, String> {
    let node = mobile.node();
    let device = match hide_core::address::PaneAddress::parse(&key.pane_id) {
        Ok(hide_core::address::PaneAddress::Node(_)) => node.as_str(),
        Ok(hide_core::address::PaneAddress::Device { device, .. }) if device != node.as_str() => {
            device
        }
        _ => return Ok(None),
    };
    if key.device_id != device {
        return Ok(None);
    }
    let (core, pane_id) = (Arc::clone(mobile.core()), key.pane_id.clone());
    tokio::task::spawn_blocking(move || core.agent_looks(&pane_id))
        .await
        .map_err(|error| error.to_string())?
}

/// The Views of what Hide Bot thread `thread`'s sessions and bot made that
/// are open now (mission-135, `Core::thread_looks`), asked on a blocking
/// thread as an agent's are; none while Hide Bot is off or for a thread it
/// does not hold.
async fn thread_looks(
    mobile: &Arc<Mobile>,
    thread: u64,
) -> Result<Option<hide_core::LookViews>, String> {
    if mobile.bots().bots.is_empty() {
        return Ok(None);
    }
    let core = Arc::clone(mobile.core());
    tokio::task::spawn_blocking(move || core.thread_looks(thread))
        .await
        .map_err(|error| error.to_string())?
}

/// The Views `scope` reads.
async fn scope_looks(
    mobile: &Arc<Mobile>,
    scope: &looks::Scope,
) -> Result<Option<hide_core::LookViews>, String> {
    match scope {
        looks::Scope::Agent(key) => agent_looks(mobile, key).await,
        looks::Scope::Thread(thread) => thread_looks(mobile, *thread).await,
    }
}

/// A phone's `thread_looks`: the 볼 것 list of the Hide Bot thread whose
/// head it pressed `뷰 N` on, sent once; the phone asks again when the
/// thread's row says its Views moved. A thread it may read none of is
/// answered `refused`, recorded as `scope.refused`.
async fn thread_looks_frame(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    reads: looks::Reads,
) -> Value {
    let Some(thread) = message.get("thread").and_then(Value::as_u64) else {
        refusal_logged("scope.refused", Some(phone_id), "thread_looks");
        return json!({"type": "looks", "thread": message.get("thread"), "views": [], "omitted": 0, "refused": true});
    };
    let scope = looks::Scope::Thread(thread);
    let refused = || {
        let mut frame = looks::list_frame(&scope, &hide_core::LookViews::default(), reads);
        frame["refused"] = json!(true);
        frame
    };
    if mobile.still_admitted(phone_id).is_err() {
        return refused();
    }
    match thread_looks(mobile, thread).await {
        Ok(Some(looks)) => looks::list_frame(&scope, &looks, reads),
        Ok(None) => {
            refusal_logged("scope.refused", Some(phone_id), "thread_not_readable");
            refused()
        }
        Err(message) => {
            looks_failed(&message);
            refused()
        }
    }
}

/// The list of Views the agent has open, when it differs from the last one
/// sent: a View opened, closed or looked at moves it. A pane the phone may
/// read nothing of lists none.
async fn looks_step(
    mobile: &Arc<Mobile>,
    key: &AgentKey,
    reads: looks::Reads,
    told: &mut Option<hide_core::LookViews>,
) -> Option<Value> {
    let looks = match agent_looks(mobile, key).await {
        Ok(looks) => looks.unwrap_or_default(),
        Err(message) => {
            looks_failed(&message);
            return None;
        }
    };
    if told.as_ref() == Some(&looks) {
        return None;
    }
    let frame = looks::list_frame(&looks::Scope::Agent(key.clone()), &looks, reads);
    *told = Some(looks);
    Some(frame)
}

/// A press on the open detail's waiting words (PRD desk-queue D-11): ✕ on
/// a line (`remove`), a paused line's `보내기` (`send`), `▶ 이어 보내기`
/// (`resume`), `모두 지우기` (`clear`) and `되돌리기` (`restore`), handed to the
/// core as a window's press is; answered `queue_result` once it was handed.
async fn queue_request(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    projection: &Projection,
) -> Value {
    let request_id = message.get("request_id").cloned().unwrap_or(Value::Null);
    let answer = |ok: bool, reason: Option<&str>| json!({"type": "queue_result", "request_id": request_id, "ok": ok, "reason": reason});
    let Some(key) = key_of(message).filter(|key| projection.find(key).is_some()) else {
        refusal_logged("scope.refused", Some(phone_id), "queue_not_an_agent");
        return answer(false, Some("gone"));
    };
    let action = message.get("action").and_then(Value::as_str);
    let (kind, line) = match action {
        Some("remove") => ("input_queue_remove", true),
        Some("send") => ("input_queue_send", true),
        Some("resume") => ("input_queue_resume", false),
        Some("clear") => ("input_queue_clear", false),
        Some("restore") => ("input_queue_restore", false),
        _ => return answer(false, Some("invalid_request")),
    };
    let mut payload = json!({"pane_id": key.pane_id});
    if line {
        let Some(id) = message.get("id").and_then(Value::as_u64) else {
            return answer(false, Some("invalid_request"));
        };
        payload["id"] = json!(id);
    }
    let event = json!({"schema_version": 2, "kind": kind, "payload": payload});
    let core = Arc::clone(mobile.core());
    let handed = tokio::task::spawn_blocking(move || {
        core.dispatch(serde_json::to_vec(&event).unwrap_or_default())
    })
    .await;
    match handed {
        Ok(Ok(())) => answer(true, None),
        Ok(Err(message)) => {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "queue.dispatch_failed", "message": message,
            }));
            answer(false, Some("unavailable"))
        }
        Err(_) => answer(false, Some("unavailable")),
    }
}

/// The pane's waiting words (PRD desk-queue D-11), when they differ from
/// what the phone was last told: a `queue` frame, which an older bundle
/// ignores (docs/ARCHITECTURE.md, The mobile companion).
async fn queue_step(
    mobile: &Arc<Mobile>,
    key: &AgentKey,
    told: &mut Option<Value>,
) -> Option<Value> {
    pane_step(
        mobile,
        key,
        told,
        "queue",
        crate::core::CoreHandle::input_queue,
    )
    .await
}

/// The words the pane's terminal input holds, which the strip above the
/// reply shows (`docs/delivery.md`, Words left in the terminal's input),
/// when they differ from what the phone was last told: a `leftover` frame,
/// which an older bundle ignores.
async fn leftover_step(
    mobile: &Arc<Mobile>,
    key: &AgentKey,
    told: &mut Option<Value>,
) -> Option<Value> {
    pane_step(
        mobile,
        key,
        told,
        "leftover",
        crate::core::CoreHandle::leftover,
    )
    .await
}

/// One of the open pane's values the core keeps, read off the async loop:
/// a frame of type `kind` carrying it under the same name, only when it
/// differs from what the phone was last told; null while there is none.
async fn pane_step(
    mobile: &Arc<Mobile>,
    key: &AgentKey,
    told: &mut Option<Value>,
    kind: &'static str,
    read: fn(&crate::core::CoreHandle, &str) -> Result<Option<Value>, String>,
) -> Option<Value> {
    let (core, pane_id) = (Arc::clone(mobile.core()), key.pane_id.clone());
    let value = match tokio::task::spawn_blocking(move || read(&core, &pane_id)).await {
        Ok(Ok(value)) => value.unwrap_or(Value::Null),
        Ok(Err(message)) => {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": format!("{kind}.read_failed"), "message": message,
            }));
            return None;
        }
        Err(error) => {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": format!("{kind}.read_failed"), "message": error.to_string(),
            }));
            return None;
        }
    };
    if told.as_ref() == Some(&value) {
        return None;
    }
    *told = Some(value.clone());
    let mut frame = json!({"type": kind, "device_id": key.device_id, "pane_id": key.pane_id});
    frame[kind] = value;
    Some(frame)
}

fn looks_failed(message: &str) {
    hide_core::diagnostic!(json!({
        "component": "mobile_phone", "kind": "looks.read_failed", "message": message,
    }));
}

fn conversation_failed(message: &str) {
    hide_core::diagnostic!(json!({
        "component": "mobile_phone", "kind": "conversation.read_failed", "message": message,
    }));
}

/// Whether the detail follows the agent's open calls: while it works, for
/// its running line, and while a tool call waits for permission, for the
/// command it waits on; an idle agent's session is not read for them.
fn follows_calls(mobile: &Mobile, key: &AgentKey) -> bool {
    let projection = mobile.projection_now();
    projection.find(key).is_some_and(|agent| {
        agent.working || ask::kind_of(agent) == Some(hide_core::operator_input::Ask::Permission)
    })
}

/// The running line the conversation carries (Doop 02): the kind of what
/// runs and since when, never what it runs; `null` while nothing does, and
/// `unknown` while calls past those kept may run one.
fn running(mobile: &Mobile, key: &AgentKey, calls: Option<&Calls>) -> Value {
    let projection = mobile.projection_now();
    let Some(agent) = projection.find(key) else {
        return Value::Null;
    };
    if !agent.working {
        return Value::Null;
    }
    let Some(calls) = calls else {
        return Value::Null;
    };
    match calls.command() {
        // Allowed after waiting, it runs from when the agent went on.
        Some(open) => json!({
            "kind": "command",
            "since_ms": open.since_ms.max(agent.changed_at_unix_ms),
        }),
        // Past the open calls kept, one not kept may run a command.
        None if calls.full() => json!({"kind": "unknown", "since_ms": null}),
        None => Value::Null,
    }
}

/// What the agent asks, as the detail shows it.
fn asked(mobile: &Mobile, key: &AgentKey, calls: Option<&Calls>) -> Option<ask::Shown> {
    let projection = mobile.projection_now();
    let pending = calls.map(Calls::pending);
    projection
        .find(key)
        .and_then(|agent| ask::of(agent, pending.as_ref()))
}

/// What `key`'s agent asks now, by the ask's kind and when it began, a
/// prompt read off its screen alone too, and each question it put to the
/// operator; empty while it asks nothing. The `ask` frame says it with the
/// card it draws, and a phone keeps it with words said with no link.
fn asks_of(mobile: &Mobile, key: &AgentKey) -> String {
    let projection = mobile.projection_now();
    let Some(agent) = projection.find(key) else {
        return String::new();
    };
    let mut asks: Vec<String> = agent.open_asks.iter().map(|ask| ask.id.clone()).collect();
    if matches!(agent.demand.as_str(), "question" | "approval") {
        let since = agent.request_since_unix_ms.or(agent.changed_at_unix_ms);
        asks.push(format!("{}:{}", agent.demand, since.unwrap_or_default()));
    }
    asks.join(",")
}

/// The answer to a phone that asks about a message whose answer it lost, or
/// that it said with no link (`known`, mission-186): `ok` when this phone's
/// request is claimed, else `not_known`, with whether the agent has said
/// (`stand`) and asks (`asks`) what the phone had drawn. It is no input: nothing is
/// claimed or typed, whatever else the question carries.
async fn known(mobile: &Arc<Mobile>, phone_id: &str, message: &Value) -> Value {
    let Some(request_id) = request_id_of(message) else {
        return json!({"type": "input_result", "ok": false, "reason": "invalid_request"});
    };
    let answer = |ok: bool, reason: Option<&str>| json!({"type": "input_result", "request_id": request_id, "ok": ok, "reason": reason});
    if let Some(state) = mobile.claimed_input(phone_id, request_id) {
        return claim_answer(&answer, state);
    }
    let mut unknown = answer(false, Some("not_known"));
    let says = |field: &str| message.get(field)?.as_str().map(str::to_owned);
    let (Some(key), Some(stood), Some(asked)) = (key_of(message), says("stand"), says("asks"))
    else {
        return unknown;
    };
    let reader = Arc::clone(mobile);
    let holds = tokio::task::spawn_blocking(move || {
        // An SSH device's records are on that device.
        if key.device_id != reader.node().as_str() {
            return false;
        }
        let said = conversation_source(&reader, key.engine_pane_id())
            .map_err(|error| error.reason().to_owned())
            .and_then(|found| {
                let Some((source, account)) = found else {
                    return Ok(None);
                };
                Transcript::said_last(&reader.session_accounts(), &account, &source)
                    .map_err(|error| error.to_string())
            });
        match said {
            // What it asks is read after its words, so a question that came
            // between them counts.
            Ok(said) => {
                said.and_then(|said| super::projection::conversation_stand(&said)) == Some(stood)
                    && asks_of(&reader, &key) == asked
            }
            Err(reason) => {
                conversation_failed(&format!("stand: {reason}"));
                false
            }
        }
    })
    .await
    .unwrap_or(false);
    unknown["stands"] = json!(holds);
    unknown
}

/// One pass over the pane's conversation: open its thread and send the
/// newest page, or send what the agent appended. The transcript comes back
/// `None` when the pane has no conversation to show. A failed pane read
/// keeps an open transcript, so a slow answer does not flip the phone to
/// the terminal.
async fn conversation_step(
    mobile: &Arc<Mobile>,
    key: &AgentKey,
    form: Form,
    transcript: Option<Transcript>,
    calls: Option<Calls>,
    follow: bool,
) -> (Option<Transcript>, Option<Calls>, Option<Value>) {
    // An SSH device's records are on that device.
    if key.device_id != mobile.node().as_str() {
        return (None, None, None);
    }
    let reader = Arc::clone(mobile);
    let pane_id = key.engine_pane_id().to_owned();
    let (transcript, calls, page) = tokio::task::spawn_blocking(move || {
        let (source, account) = match conversation_source(&reader, &pane_id) {
            Ok(Some(found)) => found,
            Ok(None) | Err(PaneError::Gone) => return (None, None, None),
            Err(error) => {
                if let PaneError::Unavailable(message) = &error {
                    conversation_failed(message);
                }
                return (transcript, calls, None);
            }
        };
        let calls = follow_calls(&reader, &source, &account, calls, follow);
        let session = source.session();
        let held = transcript.filter(|open| open.source() == &source && open.form() == form);
        if let Some(mut open) = held {
            match open.poll() {
                Ok(Tail::Entries(page)) if page.entries.is_empty() && page.drop_from.is_none() => {
                    return (Some(open), calls, None);
                }
                Ok(Tail::Entries(mut page)) => {
                    let sessions = sessions_of(&reader, &session, &mut page, form);
                    return (Some(open), calls, Some((page, sessions, "append")));
                }
                Ok(Tail::Reset) => {}
                Err(error) => conversation_failed(&error.to_string()),
            }
        }
        match Transcript::open(&reader.session_accounts(), &account, source, form) {
            Ok((open, mut page)) => {
                let sessions = sessions_of(&reader, &session, &mut page, form);
                (Some(open), calls, Some((page, sessions, "reset")))
            }
            // Reported, and nothing written yet.
            Err(conversation::ReadError::Empty) => (None, calls, None),
            Err(error) => {
                conversation_failed(&error.to_string());
                (None, calls, None)
            }
        }
    })
    .await
    .unwrap_or_else(|error| {
        conversation_failed(&error.to_string());
        (None, None, None)
    });
    let frame = page.map(|(page, sessions, mode)| {
        let mut frame = conversation_frame(key, mode, &page, form, sessions);
        if mode == "reset" {
            frame["before"] = json!(page.before);
            frame["session"] = json!(transcript.as_ref().and_then(|open| open.source().name()));
        }
        frame
    });
    (transcript, calls, frame)
}

/// The session pane `pane_id`'s conversation is read from and the account its
/// agent runs in, as the core says them: `None` while the pane has no
/// conversation to read.
fn conversation_source(
    mobile: &Mobile,
    pane_id: &str,
) -> Result<Option<(conversation::Source, hide_agent_adapter::AccountKey)>, PaneError> {
    let source = mobile
        .engine(mobile.node().as_str())
        .and_then(|engine| conversation::source(&engine, pane_id))?;
    // The core says which account the pane's agent runs in and where its
    // conversation went on; until a row shows the agent, there is nothing
    // to open yet.
    Ok(source
        .zip(mobile.core().pane_conversation(pane_id))
        .map(|(source, of)| (source.read_in(of.continued_in), of.account)))
}

/// The picture a message of pane `pane_id`'s conversation was sent as `name`.
pub(super) fn picture(mobile: &Mobile, pane_id: &str, name: &str) -> Option<Vec<u8>> {
    let read = conversation_source(mobile, pane_id)
        .map_err(|error| error.reason().to_owned())
        .and_then(|found| {
            let Some((source, account)) = found else {
                return Ok(None);
            };
            Transcript::picture(&mobile.session_accounts(), &account, &source, name)
                .map_err(|error| error.to_string())
        });
    read.unwrap_or_else(|reason| {
        conversation_failed(&format!("picture: {reason}"));
        None
    })
}

/// Where the sessions a page names run, for a phone that reads the thread:
/// the core places them as it places the desktop's, and addresses each reply
/// whose answer the record does not hold as the desktop's page reader does
/// (`Core::thread_sessions`), so `page` takes the parts it addressed. A
/// reply is addressed only by a letter `session`, the conversation's own
/// native session, sent.
fn sessions_of(mobile: &Mobile, session: &str, page: &mut conversation::Page, form: Form) -> Value {
    placed(page, form, |letters, parts| {
        mobile
            .core()
            .thread_sessions(session.to_owned(), letters, parts)
    })
}

/// `sessions_of` with the core's answer as `place`.
fn placed(
    page: &mut conversation::Page,
    form: Form,
    place: impl FnOnce(Vec<Value>, BTreeMap<String, HideCall>) -> crate::core::ThreadPlaces,
) -> Value {
    if form == Form::Messages {
        return Value::Null;
    }
    let (letters, parts) = conversation::named_sessions(page);
    if letters.is_empty() && parts.is_empty() {
        return json!({});
    }
    let (addressed, sessions) = place(letters, parts);
    page.parts.extend(addressed);
    conversation::wire_sessions(sessions)
}

/// A `conversation` frame carrying `page` in the phone's `form`.
fn conversation_frame(
    key: &AgentKey,
    mode: &str,
    page: &conversation::Page,
    form: Form,
    sessions: Value,
) -> Value {
    let mut frame = json!({
        "type": "conversation", "device_id": key.device_id, "pane_id": key.pane_id,
        "state": "ok", "mode": mode,
    });
    let sessions = if sessions.is_null() {
        json!({})
    } else {
        sessions
    };
    for (name, value) in conversation::fields(page, form, sessions) {
        frame[name] = value;
    }
    frame
}

/// The open calls of the session `source` names, read on if `follow`; kept
/// as they were read last otherwise, and started anew for another session.
pub(super) fn follow_calls(
    reader: &Mobile,
    source: &conversation::Source,
    account: &hide_agent_adapter::AccountKey,
    calls: Option<Calls>,
    follow: bool,
) -> Option<Calls> {
    let request = source.thread_request(account.clone());
    let mut calls = match calls.filter(|calls| calls.follows(&request)) {
        Some(calls) => calls,
        None => Calls::new(request),
    };
    if follow && let Some(reason) = calls.follow(&reader.session_accounts()) {
        conversation_failed(&format!("calls: {reason}"));
    }
    Some(calls)
}

/// Reads the open pane's rows and answers only when the rows or the asked
/// line count changed. The engine's read `revision` counts pane state, not output,
/// so it cannot say that new rows arrived.
#[derive(Default)]
struct RowsReader {
    last: Option<(pane::Rows, u32)>,
    last_error: Option<&'static str>,
}

impl RowsReader {
    async fn read(&mut self, mobile: &Arc<Mobile>, key: &AgentKey, asked: u32) -> Option<Value> {
        let pane_id = key.engine_pane_id().to_owned();
        let device_id = key.device_id.clone();
        let reader = Arc::clone(mobile);
        // Resolving a device's connection waits on the core owner thread,
        // so it runs on the blocking pool with the read itself.
        let read = tokio::task::spawn_blocking(move || {
            reader
                .engine(&device_id)
                .and_then(|engine| pane::read(&engine, &pane_id, asked))
        })
        .await
        .unwrap_or_else(|error| Err(PaneError::Unavailable(error.to_string())));
        match read {
            Ok(rows) => {
                self.last_error = None;
                if self
                    .last
                    .as_ref()
                    .is_some_and(|(previous, lines)| *lines == asked && *previous == rows)
                {
                    return None;
                }
                let frame = rows_frame(
                    key,
                    &rows.text,
                    rows.truncated,
                    asked,
                    rows.alternate_screen,
                );
                self.last = Some((rows, asked));
                Some(frame)
            }
            Err(error) => {
                self.last = None;
                if self.last_error == Some(error.reason()) {
                    return None;
                }
                self.last_error = Some(error.reason());
                if let PaneError::Unavailable(message) = &error {
                    hide_core::diagnostic!(json!({
                        "component": "mobile_phone", "kind": "pane.read_failed", "message": message,
                    }));
                }
                Some(json!({
                    "type": "rows", "device_id": key.device_id, "pane_id": key.pane_id,
                    "state": error.reason(),
                }))
            }
        }
    }
}

/// Keys the open detail's pane did not take, as the desktop's input-lost
/// notice says them by their kind; none for another pane's. An older bundle
/// passes the frame by.
fn input_lost_frame(lost: &super::KeysLost, open: &Detail) -> Option<Value> {
    (lost.pane_id == open.key.pane_id).then(|| {
        json!({
            "type": "input_lost", "device_id": open.key.device_id,
            "pane_id": open.key.pane_id, "kind": lost.kind,
        })
    })
}

/// The `rows` frame of a read, within [`FRAME_LIMIT`]: what the text takes
/// as JSON (an escape byte takes six) is measured against what the frame's
/// other fields leave, and whole lines are kept newest first
/// ([`styled::newest_lines`]); only a line that alone takes more than all of
/// it keeps its newest part. `more` offers older rows only when the engine
/// cut some (`truncated`), the cap is not reached and nothing was left out
/// here, so a phone at the budget or the cap asks for nothing more
/// (engineering #15). A holder that cut its read to its own byte bound
/// answers more than this frame holds (`HOLDER_CUT_KEEPS`), so that read is
/// always cut here too and offers nothing more.
fn rows_frame(
    key: &AgentKey,
    text: &str,
    truncated: bool,
    asked: u32,
    alternate_screen: bool,
) -> Value {
    // Measured with `false`, the longer of the two values `more` takes.
    let mut frame = json!({
        "type": "rows", "device_id": key.device_id, "pane_id": key.pane_id,
        "state": "ok", "text": "", "lines": asked, "more": false,
    });
    if alternate_screen {
        frame["alternate_screen"] = Value::Bool(true);
    }
    let room = FRAME_LIMIT.saturating_sub(wire_len(&frame));
    // A string's JSON is its escaped bytes between two quotes; escaping is
    // per character, so the pieces' lengths add up.
    let (kept, cut) = styled::newest_lines(text, room, &|piece| wire_len(piece) - 2);
    frame["text"] = Value::String(kept);
    frame["more"] = Value::Bool(!cut && truncated && asked < pane::MAX_LINES);
    frame
}

/// The fewest bytes a holder's read of the last rows keeps when it cut them
/// to its bound: this build's holder keeps the newest bytes, less than
/// `CUT_SLACK` short of the bound; a holder built before it cut at a row's
/// start, giving up at most one row, 1024 columns of a 65-code-point cell
/// (260 bytes) in its longest style (`STYLE_MAX`) and the row's end.
const HOLDER_CUT_KEEPS: usize = {
    let older =
        MAX_READ_BYTES - (MAX_COLS as usize * (260 + styled::STYLE_MAX) + styled::STYLE_MAX + 2);
    let current = MAX_READ_BYTES - styled::CUT_SLACK;
    if older < current { older } else { current }
};
// JSON takes at least the text's bytes, so a holder's cut read never fits a
// phone frame.
const _: () = assert!(HOLDER_CUT_KEEPS > FRAME_LIMIT);

pub(super) fn key_of(message: &Value) -> Option<AgentKey> {
    let device_id = message.get("device_id").and_then(Value::as_str)?;
    let pane_id = message.get("pane_id").and_then(Value::as_str)?;
    (!device_id.is_empty() && device_id.len() <= 256 && !pane_id.is_empty() && pane_id.len() <= 512)
        .then(|| AgentKey {
            device_id: device_id.to_owned(),
            pane_id: pane_id.to_owned(),
        })
}

pub(super) fn request_id_of(message: &Value) -> Option<&str> {
    message
        .get("request_id")
        .and_then(Value::as_str)
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 64
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

pub(super) async fn serve_socket(
    mut socket: Socket,
    first: Value,
    mobile: Arc<Mobile>,
    connection: u64,
    user_agent: String,
) {
    let (phone, paired) = if let Some(code) = first.get("pair").and_then(Value::as_str) {
        let hint = first
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| name.len() <= 200)
            .map(str::to_owned)
            .unwrap_or(user_agent);
        match mobile.pair(code, &hint) {
            Ok((phone, credential)) => {
                let paired = json!({
                    "type": "paired", "credential": credential, "phone_id": phone.id, "name": phone.name,
                });
                (phone, Some(paired))
            }
            Err(refusal) => {
                refuse(&mut socket, refusal.reason(), 0).await;
                return;
            }
        }
    } else if let Some(token) = first.get("token").and_then(Value::as_str) {
        match mobile.authenticate(token) {
            Ok(phone) => (phone, None),
            Err(reason) => {
                refusal_logged("phone.refused", None, reason);
                if refuse(&mut socket, reason, 0).await {
                    mobile.credential_heard_goodbye(token);
                }
                return;
            }
        }
    } else {
        refusal_logged("phone.refused", None, "no_credential");
        refuse(&mut socket, "revoked", 0).await;
        return;
    };
    // Registered before anything is sent, then checked again: a revoke or a
    // switch-off that lands in between closes this socket like any other.
    let close = mobile.register(connection, &phone.id, socket.road, socket.ended.clone());
    struct Registration(Arc<Mobile>, u64);
    impl Drop for Registration {
        fn drop(&mut self) {
            self.0.unregister(self.1);
        }
    }
    let _registration = Registration(Arc::clone(&mobile), connection);
    if let Err(reason) = mobile.still_admitted(&phone.id) {
        socket.ended.because(reason);
        if refuse(&mut socket, reason, 0).await {
            mobile.phone_heard_goodbye(&phone.id);
        }
        return;
    }
    let asked = Asked::of(&first);
    if asked.usage {
        mobile.set_shows_usage(connection);
    }
    run(
        &mut socket,
        &mobile,
        connection,
        &phone.id,
        close,
        asked,
        paired,
    )
    .await;
}

/// What a phone's first frame says its bundle does beyond an older one's, so
/// an older one is sent nothing it would misread. Each is an addition: an
/// older computer ignores the field.
#[derive(Clone, Copy)]
struct Asked {
    /// It confirms every message it reads, and this connection then paces
    /// every message by it (`pace.rs`).
    acks: bool,
    reads: looks::Reads,
    /// It shows the agents' usage: it is sent it, and the core reads it for
    /// as long as the phone is connected.
    usage: bool,
}

impl Asked {
    fn of(first: &Value) -> Self {
        let says = |field: &str| first.get(field) == Some(&Value::Bool(true));
        Self {
            acks: says("acks"),
            reads: looks::Reads { pdf: says("pdf") },
            usage: says("usage"),
        }
    }
}

async fn run(
    socket: &mut Socket,
    mobile: &Arc<Mobile>,
    connection: u64,
    phone_id: &str,
    close: Arc<tokio::sync::Notify>,
    asked: Asked,
    paired: Option<Value>,
) {
    let pace = Arc::new(Pace::new(asked.acks));
    let mut projection = mobile.subscribe_projection();
    let mut missions = mobile.subscribe_missions();
    let mut prs = mobile.subscribe_prs();
    let mut automations = mobile.subscribe_automations();
    let mut bots = mobile.subscribe_bots();
    let mut bot_turns = mobile.subscribe_bot_turns();
    // One raised before this phone connected was about no screen of its.
    let mut keys_lost = mobile.subscribe_keys_lost();
    let mut notices = mobile.subscribe_notices();
    let mut meta = mobile.subscribe_meta();
    let mut usage = mobile.subscribe_usage();
    let mut notice_moves = mobile.subscribe_notice_moves();
    notice_moves.mark_changed();
    let (frames_tx, mut frames) = mpsc::channel::<Value>(8);
    // A View's content comes on a channel of its own, read only while no
    // other frame is there to send: a conversation waits for what the window
    // already holds and never for the rest of a large View.
    let (looks_tx, mut look_frames) = mpsc::channel::<Value>(8);
    let outlet = looks::Outlet {
        frames: looks_tx,
        pace: Arc::clone(&pace),
        budget: (socket.road == Road::Relay).then(|| Arc::clone(mobile.look_budget())),
    };
    let mut open = Open::new(asked.reads, outlet);
    // The phone's dictation, whose session goes with this loop.
    let mut voice = mobile.dictation();
    let mut catalog = mobile.subscribe_catalog();
    let mut ping = tokio::time::interval(PING_INTERVAL);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut heard = tokio::time::Instant::now();
    let record = mobile.phone(phone_id);
    let mut hello = json!({
        "type": "hello",
        "mac_name": mobile.mac_name(),
        "phone_id": phone_id,
        "name": record.as_ref().map(|phone| phone.name.clone()),
        "vapid_public_key": mobile.vapid_public_key(),
        "notifications": match record.as_ref().map(|phone| (phone.notifications, phone.reachable())) {
            Some((_, true)) => "on",
            Some((Notifications::Off, false)) => "off",
            _ => "unasked",
        },
    });
    // An addition (docs/ARCHITECTURE.md, The mobile companion): a bundle
    // sends a reply of several lines, draws the open detail's question card
    // and running line and picks a choice only on a computer that says it
    // answers them; an older bundle ignores the field.
    hello["answer"] = json!(true);
    // An addition (docs/ARCHITECTURE.md, The mobile companion): a bundle
    // offers to attach files to a reply (`uploads.rs`) only on a computer
    // that says it takes them; an older bundle ignores the field.
    hello["attachments"] = json!(true);
    // An addition (docs/adr/0059-mobile-companion/frames-and-push.md): a
    // bundle offers a Hide Bot box's `+` (`bot_thread` sends with `stages`)
    // and reads a sent picture back by the name Hide gave it (`still_open`
    // with `sent`) only on a computer that says it does; an older bundle
    // ignores the field.
    hello["sent_files"] = json!(true);
    // An addition (mission-163): a bundle unlocks a Hide Bot thread's agent
    // in its bar (`bot_select` with `thread` and `agent`) and offers
    // `새 주제로 시작` (`bot_thread` `topic`) only on a computer that takes
    // them; an older bundle ignores the field.
    hello["switch"] = json!(true);
    // An addition (mission-167): a bundle marks talk mode's turn spoken
    // (`bot_thread` `send.spoken`) only for a computer that keeps the mark;
    // to one before it the turn goes unmarked, since it refuses the field.
    hello["spoken"] = json!(true);
    // It turns a phone's sound into text (`dictation.rs`); to an older one
    // the phone sends none and keeps its own words.
    hello["dictation"] = json!(true);
    // It folds a thread's question card in the core (`bot_ask_fold`), so a
    // fold stands on every screen; to an older one the phone shows no `×`.
    hello["ask_fold"] = json!(true);
    // It folds several in one message (`bot_ask_fold` with `ids`); to an
    // older one the phone sends one message for each.
    hello["ask_fold_many"] = json!(true);
    // It puts a question an agent's session asked away (`session_ask_fold`);
    // to an older one the phone shows no `×` over an agent's reply bar.
    hello["session_ask_fold"] = json!(true);
    // It takes a person's `@` of bots and `3번 더` (`to`, `talk_more`; PRD
    // bot-to-bot-talk), which a computer before it refuses.
    hello["bot_talk"] = json!(true);
    // How many bots a thread takes, its lead among them, and so a message's
    // `to`; one before it takes two in a thread and one in a room.
    hello["thread_bots"] = json!(hide_core::DESK_THREAD_BOTS_MAX);
    // It is told that a thread's question was answered in its bot's main
    // conversation (`bot_thread` `send.from_conversation`), which a computer
    // before it refuses; there the answer goes without it.
    hello["from_conversation"] = json!(true);
    // It answers a Hide Bot thread's approval card from the phone
    // (`bot_thread` `approval`) and sends a waiting card's options with it;
    // from an older one the phone shows the card alone.
    hello["bot_approval"] = json!(true);
    // It takes ■ on a Hide Bot turn from the phone (`bot_thread` `stop`,
    // `stop_taken`) and says which rows it stands on (`answering`); to an
    // older one a bot's box shows no ■.
    hello["bot_stop"] = json!(true);
    // An addition (docs/ARCHITECTURE.md, The mobile companion): a bundle
    // shows the gathered view only for a computer that says it offers
    // connections between two Hides, which every computer from this build
    // on does; an older bundle ignores the field.
    hello["device_connect"] = json!(true);
    // An addition (docs/ARCHITECTURE.md, The mobile companion): a bundle
    // draws the open detail's waiting words (`queue` frames, `queue`
    // requests) and the reply bar's ■ (`input` with `interrupt`) only on a
    // computer that says it holds them (PRD desk-queue D-11); an older
    // bundle ignores the field.
    hello["queue"] = json!(true);
    // An addition (docs/adr/0059-mobile-companion/files-and-input.md): a
    // bundle draws Tab, Shift+Tab, Left and Right (`pane::engine_key`) only
    // for a computer that says it takes them; an older bundle ignores the
    // field.
    hello["terminal_keys"] = json!(true);
    // An addition: it takes a key with Ctrl, Alt or Shift, and Home, End and
    // their like (`hide_core::engine::keys::chord_bytes`), so a bundle draws
    // those keys and lets the person choose the row; to an older computer
    // the phone shows the keys it takes.
    hello["terminal_chords"] = json!(true);
    // An addition: it finds words in the open detail's whole conversation
    // (`find`) and in a Hide Bot thread's (`bot_thread` `find`); from an
    // older computer the phone shows no way to a find.
    hello["find"] = json!(true);
    // An addition (docs/ARCHITECTURE.md, The mobile companion): a bundle
    // holds the automations tab's place for a computer that says it sends
    // the `automations` frame, before that frame comes; an older bundle
    // ignores the field.
    hello["automations"] = json!(true);
    // This computer reads the Hide Bot thread the phone says it has open
    // (`bot_viewing`), as it reads an open agent; to an older one the phone
    // keeps marking the replies it shows (`bot_seen`). An addition.
    hello["thread_look"] = json!(true);
    // It sends the changed lines of a file of a change list (`look_code`,
    // docs/adr/0059-mobile-companion/files-and-input.md); a list from an
    // older one is its names and counts alone. An addition.
    hello["look_code"] = json!(true);
    // It sends the changed lines of a file of a pull request
    // (`read_pr_file`); a pull request of an older one lists its files'
    // names and counts alone. An addition.
    hello["pr_files"] = json!(true);
    // This computer's product device id, which another computer's
    // `machines` names it by, so the phone knows which of those it has.
    hello["machine"] = json!(mobile.node().as_str());
    // An addition (docs/adr/0059-mobile-companion/files-and-input.md): on
    // either road this loop hears only the phone's own frames, and ends a
    // connection silent for `SILENT_LIMIT`; a phone back from the background
    // that sent nothing for that long replaces its socket at once instead of
    // pinging one this loop may have ended. An older bundle ignores it.
    hello["silent_limit_ms"] = json!(SILENT_LIMIT.as_millis() as u64);
    // An addition (mission-186): the name of what this computer remembers of
    // this phone's input request ids (`Mobile::input_memory`). A message the
    // phone sent as its link was lost is asked about by its id only while the
    // name is the same; under another, or on a computer that says none, the
    // person decides whether it goes again. An older bundle ignores it.
    if let Some(memory) = mobile.input_memory(phone_id) {
        hello["inputs"] = json!(memory);
    }
    // An addition (mission-127, the direct road): where this computer's
    // direct door answers on the tailnet, while it does; the phone app tries
    // it before the relay on its next connect, and forgets it when a hello
    // comes without it. An older bundle ignores it, so `PHONE_PROTOCOL`
    // stays.
    if let Some(host) = mobile.direct_host() {
        hello["direct"] = json!({"host": host});
    }
    // An addition (docs/relay-protocol/routing.md, Who paces what): to a
    // bundle whose first frame said it confirms what it reads, this computer
    // says it paces every message by those confirmations, which the phone
    // then sends (`ack`), counting from `paired`; an older bundle never said
    // so and is told nothing.
    if pace.confirms_every() {
        hello["acks"] = json!(true);
    }
    let mut agents_omitted = 0;
    let (agents, omitted) = agents_frame(&projection.borrow_and_update());
    note_agents_omitted(phone_id, &mut agents_omitted, omitted);
    // A phone that reads `notice_state` gets this computer's set before any
    // list (mission-126): a list that comes with no set before it is then a
    // computer's that sends none, and the app closes by its lists only there.
    let mut last_notice_state = mobile.phone_notice_state(phone_id);
    let (missions_first, stills_first) = next_missions(&mut missions);
    let first = [
        paired,
        Some(hello),
        last_notice_state.clone(),
        Some(meta_frame(&meta.borrow_and_update())),
        Some(agents),
        Some(missions_first),
        Some(prs_frame(&prs.borrow_and_update())),
        Some(automations_frame(&automations.borrow_and_update())),
        // An addition: an older bundle passes an unknown frame by, and draws
        // no bot tab (PRD Hide Bot 2 B35).
        Some(super::bots::bots_frame(&bots.borrow_and_update())),
        Some(super::bots::turns_frame(&bot_turns.borrow_and_update())),
        // After the lists it names, so the phone finds each item's words.
        Some(notices_frame(&notices.borrow_and_update())),
        usage_frame(&usage.borrow_and_update(), asked.usage),
    ];
    // The first lists wait for the phone's room like any message: a phone
    // that confirms what it reads is sent them as it reads them.
    let mut outbox = Outbox::default();
    for frame in first.iter().flatten() {
        outbox.queue(frame, phone_id);
    }
    open.sent_stills = stills_first;
    loop {
        if !outbox.flush(socket, &pace, mobile, phone_id).await {
            return;
        }
        // While something waits for the phone's room, a list that changes is
        // left in its watch, which keeps its newest value, and the detail and
        // View frames wait in `frames` and `look_frames`, which hold their
        // producers back. The arms are asked in order: what the phone says,
        // which makes room, then every list and detail frame, then a View's.
        let idle = outbox.is_empty();
        tokio::select! {
            biased;
            _ = close.notified() => {
                // What the phone had open stops with its admission.
                drop(open);
                mobile.stop_viewing(connection);
                let revoked = mobile.phone(phone_id).is_none();
                let reason = if revoked { "revoked" } else { "mobile_off" };
                if refuse(socket, reason, pace.messages()).await && revoked {
                    mobile.phone_heard_goodbye(phone_id);
                }
                return;
            }
            incoming = socket.recv() => {
                heard = tokio::time::Instant::now();
                let text = match incoming {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                    Some(Ok(Message::Pong(_) | Message::Ping(_))) => continue,
                    Some(Ok(_)) => {
                        refusal_logged("scope.refused", Some(phone_id), "binary");
                        continue;
                    }
                };
                if text.len() > MAX_FRAME {
                    refusal_logged("scope.refused", Some(phone_id), "too_large");
                    continue;
                }
                let Ok(message) = serde_json::from_str::<Value>(&text) else {
                    refusal_logged("scope.refused", Some(phone_id), "not_json");
                    continue;
                };
                let kind = message.get("type").and_then(Value::as_str).unwrap_or("");
                if super::dictation::takes(kind) {
                    if kind == "voice_start" {
                        mobile.note_phone_active(connection);
                    }
                    for frame in super::dictation::handle(&mut voice, kind, &message) {
                        outbox.queue(&frame, phone_id);
                    }
                    continue;
                }
                // A clone of the current list: a watch borrow must not be held across an await.
                let current = Arc::clone(&projection.borrow());
                let reply = handle(mobile, connection, phone_id, &message, &mut open, &frames_tx, &current).await;
                if let Some(reply) = reply {
                    outbox.queue(&reply, phone_id);
                }
            }
            changed = notice_moves.changed(), if idle => {
                if changed.is_err() { return; }
                let state = mobile.phone_notice_state(phone_id);
                if state != last_notice_state {
                    if let Some(frame) = &state {
                        outbox.queue(frame, phone_id);
                    }
                    last_notice_state = state;
                }
            }
            changed = projection.changed(), if idle => {
                if changed.is_err() { return; }
                let (frame, omitted) = agents_frame(&projection.borrow_and_update());
                note_agents_omitted(phone_id, &mut agents_omitted, omitted);
                outbox.queue(&frame, phone_id);
            }
            changed = missions.changed(), if idle => {
                if changed.is_err() { return; }
                let (frame, stills) = next_missions(&mut missions);
                outbox.queue(&frame, phone_id);
                open.sent_stills = stills;
            }
            changed = prs.changed(), if idle => {
                if changed.is_err() { return; }
                outbox.queue(&prs_frame(&prs.borrow_and_update()), phone_id);
            }
            changed = automations.changed(), if idle => {
                if changed.is_err() { return; }
                outbox.queue(&automations_frame(&automations.borrow_and_update()), phone_id);
            }
            changed = bots.changed(), if idle => {
                if changed.is_err() { return; }
                outbox.queue(&super::bots::bots_frame(&bots.borrow_and_update()), phone_id);
            }
            changed = keys_lost.changed(), if idle => {
                if changed.is_err() { return; }
                let lost = keys_lost.borrow_and_update().clone();
                if let Some(frame) = lost.and_then(|lost| input_lost_frame(&lost, open.detail.as_ref()?)) {
                    outbox.queue(&frame, phone_id);
                }
            }
            changed = bot_turns.changed(), if idle => {
                if changed.is_err() { return; }
                outbox.queue(&super::bots::turns_frame(&bot_turns.borrow_and_update()), phone_id);
            }
            changed = notices.changed(), if idle => {
                if changed.is_err() { return; }
                outbox.queue(&notices_frame(&notices.borrow_and_update()), phone_id);
            }
            changed = meta.changed(), if idle => {
                if changed.is_err() { return; }
                outbox.queue(&meta_frame(&meta.borrow_and_update()), phone_id);
            }
            changed = catalog.changed(), if idle => {
                if changed.is_err() { return; }
                let frame = catalog.borrow_and_update().frame();
                if open.sheet {
                    outbox.queue(&frame, phone_id);
                }
            }
            changed = usage.changed(), if idle && asked.usage => {
                if changed.is_err() { return; }
                if let Some(frame) = usage_frame(&usage.borrow_and_update(), true) {
                    outbox.queue(&frame, phone_id);
                }
            }
            text = voice.next(), if idle => {
                if let Some(frame) = super::dictation::frame(&text) {
                    outbox.queue(&frame, phone_id);
                }
            }
            Some(frame) = frames.recv(), if idle => outbox.queue(&frame, phone_id),
            _ = ping.tick() => {
                if heard.elapsed() >= SILENT_LIMIT {
                    socket.ended.because("silent");
                    hide_core::diagnostic!(json!({
                        "component": "mobile_phone", "kind": "phone.silent", "phone_id": phone_id,
                    }));
                    return;
                }
                if !send(socket, Message::Ping(Default::default()), phone_id).await { return; }
            }
            Some(frame) = look_frames.recv(), if idle => {
                if !pace.stale(&frame) {
                    outbox.queue(&frame, phone_id);
                }
            }
        }
    }
}

/// One phone message. The phone's whole vocabulary is here.
async fn handle(
    mobile: &Arc<Mobile>,
    connection: u64,
    phone_id: &str,
    message: &Value,
    open: &mut Open,
    frames: &mpsc::Sender<Value>,
    projection: &Arc<Projection>,
) -> Option<Value> {
    let kind = message.get("type").and_then(Value::as_str).unwrap_or("");
    if operator_action(kind) {
        mobile.note_phone_active(connection);
    }
    match kind {
        "open" => {
            let asked = key_of(message);
            let Some(key) = asked.clone().filter(|key| projection.find(key).is_some()) else {
                refusal_logged("scope.refused", Some(phone_id), "not_an_agent");
                // The agent left the list but the Views its pane opened may
                // still be open: the phone is told them once, so its 볼 것
                // list and a read of one agree (`look_target`). Sent beside
                // the loop, which is what empties `frames`. The phone left
                // the detail it had open.
                if let Some(key) = asked {
                    open.detail = None;
                    open.look = None;
                    mobile.set_viewing(connection, None);
                    if mobile.still_admitted(phone_id).is_ok() {
                        let (mobile, frames) = (Arc::clone(mobile), frames.clone());
                        let reads = open.reads;
                        open.unlisted = Some(Unlisted(tokio::spawn(async move {
                            if let Some(frame) = looks_step(&mobile, &key, reads, &mut None).await {
                                let _ = frames.send(frame).await;
                            }
                        })));
                    }
                }
                return Some(
                    json!({"type": "rows", "device_id": message.get("device_id"), "pane_id": message.get("pane_id"), "state": "gone"}),
                );
            };
            let Some(view) = View::of(message) else {
                refusal_logged("scope.refused", Some(phone_id), "view");
                return None;
            };
            let (ask, asks) = tokio::sync::watch::channel(Ask {
                view,
                lines: pane::FIRST_LINES,
                returns: 0,
            });
            let (older, older_asks) = mpsc::channel(1);
            let (told, shown) = tokio::sync::watch::channel(None);
            let (find, finds) = tokio::sync::watch::channel(FindAsk::default());
            // Opening it is a look: the core reads it as the desktop's focus
            // would while it stays open, and wakes nothing.
            mobile.set_viewing(connection, Some(key.clone()));
            open.look = None;
            // A bundle that draws the thread with the desktop's rows says so;
            // an older one is sent the words alone.
            let form = Form::of(message);
            let task = spawn_detail(
                Arc::clone(mobile),
                key.clone(),
                (form, open.reads),
                frames.clone(),
                DetailAsks {
                    ask: asks,
                    older: older_asks,
                    find: finds,
                },
                told,
            );
            open.detail = Some(Detail {
                key,
                ask,
                shown,
                older,
                find,
                task,
            });
            None
        }
        "view" => {
            match (open.detail.as_ref(), View::of(message)) {
                (Some(detail), Some(view)) => detail.ask.send_if_modified(|ask| ask.show(view)),
                (_, None) => {
                    refusal_logged("scope.refused", Some(phone_id), "view");
                    false
                }
                (None, Some(_)) => false,
            };
            None
        }
        "more" => {
            if let Some(detail) = open.detail.as_ref() {
                detail.ask.send_modify(|ask| {
                    ask.lines = (ask.lines + pane::MORE_LINES).min(pane::MAX_LINES);
                });
            }
            None
        }
        "older" => {
            match (
                open.detail.as_ref(),
                message.get("before").and_then(Value::as_u64),
            ) {
                // A pull while the last one is still being read is the same pull.
                (Some(detail), Some(cursor)) => {
                    let _ = detail.older.try_send(cursor);
                }
                (_, None) => refusal_logged("scope.refused", Some(phone_id), "older"),
                (None, Some(_)) => {}
            }
            None
        }
        "find" => {
            match (open.detail.as_ref(), FindAsk::of(message)) {
                (Some(detail), Some(ask)) => {
                    detail.find.send_replace(ask);
                }
                (_, None) => refusal_logged("scope.refused", Some(phone_id), "find"),
                (None, Some(_)) => {}
            }
            None
        }
        "close" => {
            open.detail = None;
            open.look = None;
            mobile.set_viewing(connection, None);
            None
        }
        "look_open" => look_open(mobile, phone_id, message, open).await,
        "look_code" => look_code(mobile, phone_id, message, open).await,
        "thread_looks" => Some(thread_looks_frame(mobile, phone_id, message, open.reads).await),
        "still_open" => still_open(mobile, phone_id, message, open),
        "look_ack" => {
            match (
                message.get("request_id").and_then(Value::as_str),
                message.get("seq").and_then(Value::as_u64),
            ) {
                (Some(request_id), Some(seq)) => open.outlet.pace.look_ack(request_id, seq),
                _ => refusal_logged("scope.refused", Some(phone_id), "look_ack"),
            }
            None
        }
        // The phone has read this many of the connection's messages, which
        // makes room for the next (`pace.rs`).
        "ack" => {
            let read = message.get("received").and_then(Value::as_u64);
            match read.map(|received| open.outlet.pace.ack(received)) {
                Some(Ok(())) => {}
                Some(Err(reason)) => refusal_logged("scope.refused", Some(phone_id), reason),
                None => refusal_logged("scope.refused", Some(phone_id), "ack"),
            }
            None
        }
        "look_seen" => {
            look_seen(mobile, phone_id, message).await;
            None
        }
        "wake_agent" => Some(wake_agent(mobile, phone_id, message, projection).await),
        "human_turn_done" => Some(human_turn_done(mobile, phone_id, message, projection).await),
        "answer_mission" => Some(answer_mission(mobile, phone_id, message).await),
        "ask_mission_material" => Some(ask_mission_material(mobile, phone_id, message).await),
        "settle_mission_net" => Some(settle_mission_net(mobile, phone_id, message).await),
        "reopen_mission_view" => Some(reopen_mission_view(mobile, phone_id, message).await),
        "read_pr" | "merge_pr" | "read_pr_feedback" => {
            Some(pr_request(mobile, phone_id, kind, message).await)
        }
        "read_pr_file" => read_pr_file(mobile, phone_id, message, open),
        "automation" => Some(automation_request(mobile, phone_id, message).await),
        "queue" => Some(queue_request(mobile, phone_id, message, projection).await),
        "bot_thread" => {
            if message.pointer("/call/send").is_some()
                || message.pointer("/call/approval").is_some()
            {
                mobile.note_phone_active(connection);
            }
            super::bots::bot_thread(mobile, phone_id, message, frames, &mut open.bot_calls)
        }
        // The thread whose page the phone shows, or none once it leaves it.
        "bot_viewing" => {
            match message.get("thread") {
                Some(Value::Null) => mobile.set_viewing_thread(connection, None),
                Some(thread) if thread.as_u64().is_some() => {
                    mobile.set_viewing_thread(connection, thread.as_u64());
                }
                _ => refusal_logged("scope.refused", Some(phone_id), "bot_viewing"),
            }
            None
        }
        // The phone's agent bar picked an agent, a model, an effort or a
        // profile for a bot's next post or a thread (mission-135).
        kind @ ("bot_select" | "bot_models") => {
            let event = if kind == "bot_models" {
                super::bots::models_event(message, &mobile.bots())
            } else {
                super::bots::select_event(message, &mobile.bots())
            };
            match event {
                Ok(event) => {
                    if mobile.config.core.dispatch(event).is_err() {
                        refusal_logged(
                            "scope.refused",
                            Some(phone_id),
                            &format!("{kind}:unavailable"),
                        );
                    }
                }
                Err(reason) => {
                    refusal_logged("scope.refused", Some(phone_id), &format!("{kind}:{reason}"));
                }
            }
            None
        }
        "bot_ask_fold" => {
            match super::bots::ask_fold_event(message, &mobile.bots()) {
                Ok(event) => {
                    if mobile.config.core.dispatch(event).is_err() {
                        refusal_logged("scope.refused", Some(phone_id), "bot_ask_fold:unavailable");
                    }
                }
                Err(reason) => {
                    refusal_logged(
                        "scope.refused",
                        Some(phone_id),
                        &format!("bot_ask_fold:{reason}"),
                    );
                }
            }
            None
        }
        "session_ask_fold" => {
            match session_ask_fold_event(message, projection) {
                Some(event) => {
                    if mobile.config.core.dispatch(event).is_err() {
                        refusal_logged(
                            "scope.refused",
                            Some(phone_id),
                            "session_ask_fold:unavailable",
                        );
                    }
                }
                None => refusal_logged("scope.refused", Some(phone_id), "session_ask_fold"),
            }
            None
        }
        "bot_seen" => {
            match super::bots::seen_event(message, &mobile.bots()) {
                Ok(event) => {
                    if mobile.config.core.dispatch(event).is_err() {
                        refusal_logged("scope.refused", Some(phone_id), "bot_seen:unavailable");
                    }
                }
                Err(reason) => {
                    refusal_logged(
                        "scope.refused",
                        Some(phone_id),
                        &format!("bot_seen:{reason}"),
                    );
                }
            }
            None
        }
        "delegate_pr" => {
            let busy = json!({"type": "start_result", "request_id": message.get("request_id"), "ok": false, "reason": "in_flight"});
            // Answered once the core says how the start went, like a start from the sheet.
            let (mobile, phone_id, message) =
                (Arc::clone(mobile), phone_id.to_owned(), message.clone());
            spawn_beside_loop(&mut open.start, frames, busy, async move {
                mobile.delegate_pr(&phone_id, &message).await
            })
        }
        // A question about a message, answered beside whatever is being
        // written, and never where input is made (`input`).
        "input" if message.get("known").is_some() => {
            let busy = json!({
                "type": "input_result", "request_id": message.get("request_id"), "ok": false, "reason": "in_flight",
            });
            let (mobile, phone_id, message) =
                (Arc::clone(mobile), phone_id.to_owned(), message.clone());
            spawn_beside_loop(&mut open.known, frames, busy, async move {
                known(&mobile, &phone_id, &message).await
            })
        }
        "input" => {
            let busy = json!({
                "type": "input_result", "request_id": message.get("request_id"), "ok": false, "reason": "in_flight",
            });
            let (mobile, phone_id, message, projection) = (
                Arc::clone(mobile),
                phone_id.to_owned(),
                message.clone(),
                Arc::clone(projection),
            );
            // A choice answers the ask the open detail showed.
            let shown = open
                .detail
                .as_ref()
                .map(|detail| (detail.key.clone(), detail.shown.clone()));
            spawn_beside_loop(&mut open.input, frames, busy, async move {
                input(&mobile, connection, &phone_id, &message, &projection, shown).await
            })
        }
        // A file attached to the reply being written (Doop 08), uploaded
        // into the store the desktop's uploads use.
        "attach_begin" | "attach_chunk" | "attach_end" | "attach_cancel" => {
            match super::uploads::handle(mobile.attachments(), connection, phone_id, kind, message)
            {
                Ok(answer) => {
                    open.upload_refused(phone_id, kind, &answer);
                    Some(answer)
                }
                Err(reason) => {
                    refusal_logged("scope.refused", Some(phone_id), reason);
                    None
                }
            }
        }
        "wake_sleeping_session" | "check_sleeping_session" => {
            Some(sleeping_session(mobile, phone_id, message, projection).await)
        }
        "start_sheet" => {
            let Some(shown) = message.get("open").and_then(Value::as_bool) else {
                refusal_logged("scope.refused", Some(phone_id), "start_sheet");
                return None;
            };
            open.sheet = shown;
            mobile.set_start_sheet(connection, shown);
            shown.then(|| mobile.subscribe_catalog().borrow().frame())
        }
        "start_agent" => {
            let busy = json!({"type": "start_result", "request_id": message.get("request_id"), "ok": false, "reason": "in_flight"});
            // The answer can take the core's whole creation time, so it is
            // awaited beside the socket loop and arrives as a frame.
            let (mobile, phone_id, message) =
                (Arc::clone(mobile), phone_id.to_owned(), message.clone());
            spawn_beside_loop(&mut open.start, frames, busy, async move {
                mobile.start_agent(connection, &phone_id, &message).await
            })
        }
        "ping" => liveness(message, mobile.still_admitted(phone_id), phone_id),
        "push_subscription" => {
            let subscription = message.get("subscription");
            let field = |name: &str| {
                subscription
                    .and_then(|value| value.pointer(name))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            };
            let push = PushSubscription {
                endpoint: field("/endpoint"),
                p256dh: field("/keys/p256dh"),
                auth: field("/keys/auth"),
            };
            let stored = mobile.set_subscription(phone_id, push, opens(message));
            Some(push_state(stored))
        }
        // The iOS app's notifications: Apple's device token and the key this
        // computer encrypts each notice with, given only inside this
        // encrypted session (`docs/RELAY_PROTOCOL.md`, The notification body).
        "apns_registration" => {
            let AppRegistration {
                token,
                p256dh,
                auth,
            } = AppRegistration::of(message);
            let environment = message
                .get("environment")
                .and_then(|value| serde_json::from_value(value.clone()).ok());
            let stored = environment.is_some_and(|environment| {
                mobile.set_apns(
                    phone_id,
                    ApnsRegistration {
                        token,
                        environment,
                        p256dh,
                        auth,
                    },
                    opens(message),
                )
            });
            Some(push_state(stored))
        }
        // The Android app's notifications: Google's registration token and the
        // key this computer encrypts each notice with, in the same shape as the
        // iOS app's and given only inside this encrypted session. FCM has one
        // host, so there is no environment. A released hided answers this
        // message `refused_request` and keeps the session.
        "fcm_registration" => {
            let AppRegistration {
                token,
                p256dh,
                auth,
            } = AppRegistration::of(message);
            let stored = mobile.set_fcm(
                phone_id,
                FcmRegistration {
                    token,
                    p256dh,
                    auth,
                },
                opens(message),
            );
            Some(push_state(stored))
        }
        "push_permission" => {
            let notifications = match message.get("state").and_then(Value::as_str) {
                Some("denied") => Notifications::Off,
                Some("default") => Notifications::Unasked,
                _ => {
                    refusal_logged("scope.refused", Some(phone_id), "push_permission");
                    return None;
                }
            };
            mobile.set_notifications(phone_id, notifications);
            None
        }
        other => {
            // A file, a setting, a project or device change, the snapshot:
            // nothing a phone credential may ask for (B17).
            refusal_logged(
                "scope.refused",
                Some(phone_id),
                &format!("type:{}", other.chars().take(64).collect::<String>()),
            );
            Some(
                json!({"type": "refused_request", "request": other.chars().take(64).collect::<String>(), "reason": "not_allowed"}),
            )
        }
    }
}

/// What an app's notification registration (`apns_registration`,
/// `fcm_registration`) carries beside its service's own fields: the device's
/// token and the key this computer encrypts each notice with. A missing field
/// reads as empty, which the registration's own check refuses.
struct AppRegistration {
    token: String,
    p256dh: String,
    auth: String,
}

impl AppRegistration {
    fn of(message: &Value) -> Self {
        let field = |name: &str| {
            message
                .pointer(name)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        Self {
            token: field("/token"),
            p256dh: field("/key/p256dh"),
            auth: field("/key/auth"),
        }
    }
}

/// The answer to a notification registration: whether this phone's record now
/// keeps it.
fn push_state(stored: bool) -> Value {
    json!({"type": "push_state", "notifications": if stored { "on" } else { "refused" }})
}

/// A message the operator sends by acting on the phone: a reply or a key, an
/// answer, a wake, a merge, a start. Opening, reading, scrolling, a ping and
/// a notification registration are not: the app sends those on its own when
/// it opens or reconnects.
fn operator_action(kind: &str) -> bool {
    matches!(
        kind,
        "input"
            | "wake_agent"
            | "human_turn_done"
            | "answer_mission"
            | "ask_mission_material"
            | "settle_mission_net"
            | "reopen_mission_view"
            | "merge_pr"
            | "automation"
            | "queue"
            | "delegate_pr"
            | "wake_sleeping_session"
            | "start_agent"
    )
}

/// Why a `look_*` request goes no further than its scope, as its
/// `look_result` state names it. Only words every phone bundle reads: a
/// bundle from before mission-123 reads `closed` as closed and the other two
/// as a read that failed, as it always did; this build's phone reads
/// `refused` as turned away with no retry (`web/src/mobile/lookContent.ts`).
/// A new word here is a wire change an older bundle would show as failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScopeAnswer {
    /// The request carries more than a pane and a View id, names no pane of
    /// this computer, a pane under another device than its own or one whose
    /// agent a tool keeps, or comes from a phone no longer let in.
    Refused,
    /// The core could not list the pane's Views now.
    Unavailable,
    /// The pane has no such View open now.
    Closed,
}

impl ScopeAnswer {
    fn word(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Unavailable => "unavailable",
            Self::Closed => "closed",
        }
    }
}

/// The answer to a `look_*` request that cannot go on: its state says why.
fn look_refused(message: &Value, answer: ScopeAnswer) -> Value {
    json!({
        "type": "look_result", "request_id": message.get("request_id"),
        "view_id": message.get("view_id"), "state": answer.word(),
    })
}

/// Why a `look_*` request was turned away before the core is asked: the
/// `reason` `scope.refused` records. Its answer is always `refused`.
#[derive(Debug, Eq, PartialEq)]
struct LookRefusal {
    reason: String,
}

/// The first checks of a `look_open` or `look_seen`, which need nothing from
/// the core (PRD mobile-companion-ui D-16): the request names a pane and a
/// View id and carries no field beyond them.
///
/// The pane need not be in the phone's agent list, nor open: an agent that
/// ended, one the list no longer holds and one whose pane closed can each
/// leave a View open on the desktop, and the phone may still read it
/// (mission-123). What the phone may read is decided in `look_target`: a View
/// the core lists now as opened by that pane's agent (`Core::agent_looks`),
/// on a phone still let in. A View that is not open for that pane is closed
/// there, a pane that never opened one included: the core keeps no id of a
/// View that closed, and a phone names only panes and Views it was shown. A
/// pane under another device's name, one whose agent a tool keeps and an id
/// that names no pane are refused.
fn look_scope(message: &Value) -> Result<(looks::Scope, looks::Request<'_>), LookRefusal> {
    let request = looks::request(message).map_err(|error| match error {
        looks::Malformed::Beyond(field) => LookRefusal {
            reason: format!("look_field:{field}"),
        },
        looks::Malformed::Invalid => LookRefusal {
            reason: "look_request".to_owned(),
        },
    })?;
    let malformed = || LookRefusal {
        reason: "look_request".to_owned(),
    };
    // A Hide Bot thread's View is named by the thread alone (mission-135).
    let scope = match message.get("thread") {
        Some(thread) if message.get("pane_id").is_none() && message.get("device_id").is_none() => {
            looks::Scope::Thread(thread.as_u64().ok_or_else(malformed)?)
        }
        Some(_) => return Err(malformed()),
        None => looks::Scope::Agent(key_of(message).ok_or_else(malformed)?),
    };
    Ok((scope, request))
}

/// The View a `look_open` or `look_seen` names, checked in the order that
/// keeps the phone to the Views an agent's pane opened: `look_scope`, the
/// phone still let in, and the View among the Views the core lists that
/// pane's agent has open now. Every refusal is recorded as `scope.refused`;
/// `Err` is the answer to send.
async fn look_target(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
) -> Result<(String, hide_core::LookView), Value> {
    let (scope, request) = match look_scope(message) {
        Ok(scope) => scope,
        Err(refusal) => {
            refusal_logged("scope.refused", Some(phone_id), &refusal.reason);
            return Err(look_refused(message, ScopeAnswer::Refused));
        }
    };
    if mobile.still_admitted(phone_id).is_err() {
        return Err(look_refused(message, ScopeAnswer::Refused));
    }
    let looks = match scope_looks(mobile, &scope).await {
        Ok(Some(looks)) => looks,
        Ok(None) => {
            let reason = match scope {
                looks::Scope::Agent(_) => "pane_not_readable",
                looks::Scope::Thread(_) => "thread_not_readable",
            };
            refusal_logged("scope.refused", Some(phone_id), reason);
            return Err(look_refused(message, ScopeAnswer::Refused));
        }
        Err(failure) => {
            looks_failed(&failure);
            return Err(look_refused(message, ScopeAnswer::Unavailable));
        }
    };
    match looks::find(&looks, request.view_id) {
        Some(view) => Ok((request.request_id.to_owned(), view)),
        None => {
            // Closed since the list was drawn, or never this pane's.
            refusal_logged("scope.refused", Some(phone_id), "view_not_open");
            Err(look_refused(message, ScopeAnswer::Closed))
        }
    }
}

/// `look_open`: starts sending the View's content; the next one replaces it.
async fn look_open(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    open: &mut Open,
) -> Option<Value> {
    let (request_id, view) = match look_target(mobile, phone_id, message).await {
        Ok(target) => target,
        Err(answer) => return Some(answer),
    };
    if request_id.is_empty() {
        refusal_logged("scope.refused", Some(phone_id), "look_request");
        return Some(look_refused(message, ScopeAnswer::Refused));
    }
    open.look = Some(looks::open(
        mobile,
        &open.outlet,
        &request_id,
        view,
        open.reads,
        &open.lists,
    ));
    None
}

/// `look_code`: starts sending the changed lines of one file of the change
/// list this connection sent last, by the View it read, still open for that
/// pane or thread, that list and the file's place in it
/// (`looks::open_code`). It is the connection's one transfer, as a View's.
async fn look_code(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    open: &mut Open,
) -> Option<Value> {
    let (code, named) = match looks::code_request(message) {
        Ok(request) => request,
        Err(error) => {
            let reason = match error {
                looks::Malformed::Beyond(field) => format!("code_field:{field}"),
                looks::Malformed::Invalid => "code_request".to_owned(),
            };
            refusal_logged("scope.refused", Some(phone_id), &reason);
            return Some(look_refused(message, ScopeAnswer::Refused));
        }
    };
    let (request_id, view) = match look_target(mobile, phone_id, &named).await {
        Ok(target) => target,
        Err(answer) => return Some(answer),
    };
    if request_id.is_empty() {
        refusal_logged("scope.refused", Some(phone_id), "code_request");
        return Some(look_refused(message, ScopeAnswer::Refused));
    }
    open.look = Some(looks::open_code(
        mobile,
        &open.outlet,
        &request_id,
        view,
        &code,
        &open.lists,
    ));
    None
}

/// `read_pr_file`: starts sending the changed lines of one file of a listed
/// pull request (`prs::file`, `looks::open_pr_file`). It is the connection's
/// one transfer, as a View's, and its answers are a View's frames under the
/// request's id, a refusal included.
fn read_pr_file(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    open: &mut Open,
) -> Option<Value> {
    let answer = |state: &str| {
        Some(json!({
            "type": "look_result", "request_id": message.get("request_id"),
            "view_id": message.get("pr"), "state": state,
        }))
    };
    let Some(request_id) = request_id_of(message) else {
        refusal_logged("scope.refused", Some(phone_id), "pr_file_request");
        return answer("refused");
    };
    if mobile.still_admitted(phone_id).is_err() {
        return answer("refused");
    }
    match prs::file(message, &mobile.prs()) {
        Ok(ask) => {
            open.look = Some(looks::open_pr_file(mobile, &open.outlet, request_id, ask));
            None
        }
        Err(state) => {
            refusal_logged(
                "scope.refused",
                Some(phone_id),
                &format!("read_pr_file:{state}"),
            );
            answer(state)
        }
    }
}

/// `still_open`: starts sending a done step's kept picture, named as the
/// mission frame this connection sent lists it (mission-136), or with `sent`
/// a picture Hide kept as a sent file, by the name it kept it under, from its
/// own folders of sent files (`looks::open_sent`, mission-135), along
/// a View's transfer (`looks::open_still`); the next `open`, `close`, `look_open` or
/// `still_open` replaces it, and the phone asks again what it cut off. A
/// request of another shape, from a phone no longer let in or for a name the
/// frame this connection sent does not list is recorded as `scope.refused`
/// and answered `refused` under the name it gave.
fn still_open(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    open: &mut Open,
) -> Option<Value> {
    let sent = message.get("sent").is_some();
    let named = ["sent", "picture"]
        .into_iter()
        .find(|field| message.get(field).is_some())
        .unwrap_or("still");
    let refused = || {
        Some(json!({
            "type": "look_result", "request_id": message.get("request_id"),
            "view_id": message.get(named), "state": "refused",
        }))
    };
    if named == "picture" {
        // Only the open conversation's pane: a name says which message's
        // picture it is and never whose.
        let (Ok(request), Some(detail)) = (looks::picture_request(message), open.detail.as_ref())
        else {
            refusal_logged("scope.refused", Some(phone_id), "picture_request");
            return refused();
        };
        if mobile.still_admitted(phone_id).is_err()
            || detail.key.device_id != mobile.node().as_str()
        {
            return refused();
        }
        let look = looks::open_picture(mobile, &open.outlet, request, detail.key.engine_pane_id());
        open.look = Some(look);
        return None;
    }
    if sent {
        // A picture the operator sent, read by the name Hide kept it under
        // from its folders of sent files alone (mission-135 phone-files).
        let request = match looks::sent_request(message) {
            Ok(request) => request,
            Err(looks::Malformed::Beyond(field)) => {
                refusal_logged(
                    "scope.refused",
                    Some(phone_id),
                    &format!("sent_field:{field}"),
                );
                return refused();
            }
            Err(looks::Malformed::Invalid) => {
                refusal_logged("scope.refused", Some(phone_id), "sent_request");
                return refused();
            }
        };
        if mobile.still_admitted(phone_id).is_err() {
            return refused();
        }
        open.look = Some(looks::open_sent(mobile, &open.outlet, &request));
        return None;
    }
    let request = match looks::still_request(message) {
        Ok(request) => request,
        Err(looks::Malformed::Beyond(field)) => {
            refusal_logged(
                "scope.refused",
                Some(phone_id),
                &format!("still_field:{field}"),
            );
            return refused();
        }
        Err(looks::Malformed::Invalid) => {
            refusal_logged("scope.refused", Some(phone_id), "still_request");
            return refused();
        }
    };
    if mobile.still_admitted(phone_id).is_err() {
        return refused();
    }
    if !open.sent_stills.contains(request.still) {
        refusal_logged("scope.refused", Some(phone_id), "still_not_listed");
        return refused();
    }
    open.look = Some(looks::open_still(
        mobile,
        &open.outlet,
        request.request_id,
        request.still,
    ));
    None
}

/// `look_seen`: the phone showed the View, so it is seen, on the phone and on
/// the desktop (B24). Repeating it changes nothing.
/// The dispatch waits on the core's owner thread, so it runs on a blocking
/// thread like every other dispatch here.
async fn look_seen(mobile: &Arc<Mobile>, phone_id: &str, message: &Value) {
    if let Ok((_, view)) = look_target(mobile, phone_id, message).await {
        let mobile = Arc::clone(mobile);
        if let Err(error) = tokio::task::spawn_blocking(move || mobile.mark_seen(&view)).await {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "look.seen_unrecorded",
                "message": error.to_string(),
            }));
        }
    }
}

/// The answer to a phone's `ping`: its own number back, so the phone knows
/// hided is there. The page cannot see the protocol-level ping hided sends, so
/// this is how a phone learns that a Mac gone to sleep stopped answering. It
/// reads one in-memory record and nothing else: no core lock, no engine call.
/// A phone no longer let in is told why instead, as it is when its socket is
/// closed, and a ping without a number is refused and recorded.
fn liveness(message: &Value, admitted: Result<(), &'static str>, phone_id: &str) -> Option<Value> {
    if let Err(reason) = admitted {
        return Some(json!({"type": "refused", "reason": reason}));
    }
    let Some(id) = message.get("id").and_then(Value::as_u64) else {
        refusal_logged("scope.refused", Some(phone_id), "ping");
        return None;
    };
    Some(json!({"type": "pong", "id": id}))
}

/// The phone supplies a stable intent, never a pane, path or arbitrary event.
/// The core repeats the current-generation and exact-record checks at effect.
async fn sleeping_session(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    projection: &Projection,
) -> Value {
    let answer = |ok: bool, reason: Option<&str>| {
        json!({
            "type": "sleep_result", "request_id": message.get("request_id"),
            "sleep_id": message.get("sleep_id"), "ok": ok, "reason": reason,
        })
    };
    let Some(_) = request_id_of(message) else {
        return answer(false, Some("invalid_request"));
    };
    let Some((id, event)) = sleep_action(message, projection, mobile.node().as_str()) else {
        refusal_logged("scope.refused", Some(phone_id), "sleep_not_available");
        return answer(false, Some("unavailable"));
    };
    if mobile.still_admitted(phone_id).is_err() {
        return answer(false, Some("unavailable"));
    }
    let bytes = json!({"schema_version": hide_core::SCHEMA_VERSION, "kind": event, "payload": {"sleep_id": id}})
        .to_string()
        .into_bytes();
    if message["type"] == "wake_sleeping_session" {
        return match dispatch_action(
            mobile,
            phone_id,
            request_id_of(message).expect("validated above"),
            bytes,
        )
        .await
        {
            Ok(()) => answer(true, None),
            Err(reason) => answer(false, Some(reason)),
        };
    }
    let (mobile, phone_id) = (Arc::clone(mobile), phone_id.to_owned());
    let dispatched = tokio::task::spawn_blocking(move || {
        mobile.still_admitted(&phone_id).map_err(str::to_owned)?;
        mobile.config.core.dispatch(bytes)
    })
    .await;
    match dispatched {
        Ok(Ok(())) => answer(true, None),
        _ => answer(false, Some("unavailable")),
    }
}

/// What a phone's `answer_mission` asks, once it names a listed mission and a
/// well-formed answer, a resend or `지금 보내기`: the one `mission_answer`
/// event the desktop's decision banner sends (`Event::MissionAnswer`),
/// nothing else.
fn mission_answer_event(
    message: &Value,
    missions: &PhoneMissions,
) -> Result<Vec<u8>, &'static str> {
    let id = message.get("mission").and_then(Value::as_str);
    let Some(mission) = id.and_then(|id| missions.find(id)) else {
        return Err("gone");
    };
    let Some(key) = message.get("key").and_then(Value::as_u64) else {
        return Err("invalid_request");
    };
    let resend = match message.get("resend") {
        None => false,
        Some(Value::Bool(resend)) => *resend,
        Some(_) => return Err("invalid_request"),
    };
    // `지금 보내기` for the answer the mission holds (mission-149).
    let now = match message.get("now") {
        None => false,
        Some(Value::Bool(now)) => *now,
        Some(_) => return Err("invalid_request"),
    };
    let option = match message.get("option") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .and_then(|option| u8::try_from(option).ok())
                .filter(|option| *option >= 1)
                .ok_or("invalid_request")?,
        ),
    };
    let text = match message.get("text") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.as_str()),
        Some(_) => return Err("invalid_request"),
    };
    // Sending again, or now, names no answer; a first answer names exactly one.
    match (resend, now, option, text) {
        (true, false, None, None) | (false, true, None, None) => {}
        (false, false, Some(_), None) => {}
        (false, false, None, Some(text)) if hide_core::missions::answer_text(text).is_some() => {}
        _ => return Err("invalid_request"),
    }
    Ok(json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "mission_answer",
        "payload": {"mission": mission.id, "key": key, "option": option, "text": text, "resend": resend, "now": now},
    })
    .to_string()
    .into_bytes())
}

/// `event`, a `mission_answer`, marked as sent from a phone.
fn from_phone(event: Vec<u8>) -> Result<Vec<u8>, &'static str> {
    let mut event: Value = serde_json::from_slice(&event).map_err(|_| "invalid_request")?;
    event["payload"]["phone"] = Value::Bool(true);
    Ok(event.to_string().into_bytes())
}

/// The operator's answer to the decision a mission waits on, from a phone.
/// One claim per request id, taken and settled on one blocking thread, so a
/// repeat of the same press, on this socket or another, reaches the Conductor
/// once; the core then keeps the first answer to the question's key. A
/// refusal the operator can act on (a changed question, no Conductor, a
/// device that stopped answering) comes back on the mission itself, in the
/// desktop's words, as it does for the banner.
async fn answer_mission(mobile: &Arc<Mobile>, phone_id: &str, message: &Value) -> Value {
    let Some(request_id) = request_id_of(message) else {
        return json!({"type": "mission_result", "ok": false, "reason": "invalid_request"});
    };
    let answer = |ok: bool, reason: Option<&str>| {
        json!({
            "type": "mission_result", "request_id": request_id,
            "mission": message.get("mission").and_then(Value::as_str), "ok": ok, "reason": reason,
        })
    };
    // The core keeps where a gate's answer came from (PRD mission-human-gate
    // D-21): this event is the banner's, sent from a phone.
    let bytes = match mission_answer_event(message, &mobile.missions()).and_then(from_phone) {
        Ok(bytes) => bytes,
        Err(reason) => {
            refusal_logged(
                "scope.refused",
                Some(phone_id),
                &format!("mission_answer:{reason}"),
            );
            return answer(false, Some(reason));
        }
    };
    match dispatch_action(mobile, phone_id, request_id, bytes).await {
        Ok(()) => answer(true, None),
        Err(reason) => answer(false, Some(reason)),
    }
}

/// What a phone's `ask_mission_material` asks, once it names a listed
/// mission: the one `mission_material` event the desktop's `자료 요청` sends
/// (`Event::MissionMaterial`), for the question its key names.
fn mission_material_event(
    message: &Value,
    missions: &PhoneMissions,
) -> Result<Vec<u8>, &'static str> {
    let id = message.get("mission").and_then(Value::as_str);
    let Some(mission) = id.and_then(|id| missions.find(id)) else {
        return Err("gone");
    };
    let Some(key) = message.get("key").and_then(Value::as_u64) else {
        return Err("invalid_request");
    };
    Ok(json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "mission_material",
        "payload": {"mission": mission.id, "key": key},
    })
    .to_string()
    .into_bytes())
}

/// The operator's `자료 요청` on a mission's decision, from a phone: claimed
/// and dispatched as an answer is, and the core asks the Conductor once per
/// question however many presses arrive; that it did comes back on the
/// mission as the question's `material_asked`.
async fn ask_mission_material(mobile: &Arc<Mobile>, phone_id: &str, message: &Value) -> Value {
    let Some(request_id) = request_id_of(message) else {
        return json!({"type": "mission_result", "ok": false, "reason": "invalid_request"});
    };
    let answer = |ok: bool, reason: Option<&str>| {
        json!({
            "type": "mission_result", "request_id": request_id,
            "mission": message.get("mission").and_then(Value::as_str), "ok": ok, "reason": reason,
        })
    };
    let bytes = match mission_material_event(message, &mobile.missions()) {
        Ok(bytes) => bytes,
        Err(reason) => {
            refusal_logged(
                "scope.refused",
                Some(phone_id),
                &format!("mission_material:{reason}"),
            );
            return answer(false, Some(reason));
        }
    };
    match dispatch_action(mobile, phone_id, request_id, bytes).await {
        Ok(()) => answer(true, None),
        Err(reason) => answer(false, Some(reason)),
    }
}

/// What a phone's `settle_mission_net` asks, once it names a listed
/// mission and a choice its safety net's card offers now: the card's own
/// (`hand_back`, no node) or a held row's (`resume`, `drop`, with its
/// node), with the `since_unix_ms` the card or row was drawn with. It is
/// the one `mission_attention` event the desktop's card sends (mission-144
/// D4, D6), whose core refuses a card that has since moved. A choice the
/// projection does not list, as from a core before it, is refused here.
fn mission_net_event(message: &Value, missions: &PhoneMissions) -> Result<Vec<u8>, &'static str> {
    let id = message.get("mission").and_then(Value::as_str);
    let Some(mission) = id.and_then(|id| missions.find(id)) else {
        return Err("gone");
    };
    let Some(net) = mission.safety_net.as_ref() else {
        return Err("gone");
    };
    let (Some(action), Some(since)) = (
        message.get("action").and_then(Value::as_str),
        message.get("since_unix_ms").and_then(Value::as_u64),
    ) else {
        return Err("invalid_request");
    };
    let node = match message.get("node") {
        None | Some(Value::Null) => None,
        Some(Value::String(node)) => Some(node.as_str()),
        Some(_) => return Err("invalid_request"),
    };
    let offered = match node {
        None => net.choices.iter().any(|choice| choice == action),
        Some(node) => net
            .nodes
            .iter()
            .any(|held| held.key == node && held.choices.iter().any(|choice| choice == action)),
    };
    if !offered {
        return Err("invalid_request");
    }
    Ok(json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "mission_attention",
        "payload": {"mission": mission.id, "node": node.unwrap_or_default(), "action": action, "since_unix_ms": since},
    })
    .to_string()
    .into_bytes())
}

/// The operator's choice on a mission's safety-net card, from a phone:
/// claimed and dispatched as an answer is, so a repeat of the same press
/// reaches the core once; a card that moved meanwhile is refused by the
/// core and the mission's next projection shows what stands now.
async fn settle_mission_net(mobile: &Arc<Mobile>, phone_id: &str, message: &Value) -> Value {
    let Some(request_id) = request_id_of(message) else {
        return json!({"type": "mission_result", "ok": false, "reason": "invalid_request"});
    };
    let answer = |ok: bool, reason: Option<&str>| {
        json!({
            "type": "mission_result", "request_id": request_id,
            "mission": message.get("mission").and_then(Value::as_str), "ok": ok, "reason": reason,
        })
    };
    let bytes = match mission_net_event(message, &mobile.missions()) {
        Ok(bytes) => bytes,
        Err(reason) => {
            refusal_logged(
                "scope.refused",
                Some(phone_id),
                &format!("mission_net:{reason}"),
            );
            return answer(false, Some(reason));
        }
    };
    match dispatch_action(mobile, phone_id, request_id, bytes).await {
        Ok(()) => answer(true, None),
        Err(reason) => answer(false, Some(reason)),
    }
}

/// What a phone's `reopen_mission_view` asks, once it names a row its list
/// holds: the desktop row's own `mission_view_reopen` event, under the
/// press's request id, whose outcome comes back on that row
/// (`PhoneDecisionView::reopen`).
fn mission_view_reopen_event(
    message: &Value,
    missions: &PhoneMissions,
    request_id: &str,
) -> Result<Vec<u8>, &'static str> {
    let id = message.get("mission").and_then(Value::as_str);
    let Some(mission) = id.and_then(|id| missions.find(id)) else {
        return Err("gone");
    };
    let (Some(key), Some(view)) = (
        message.get("key").and_then(Value::as_u64),
        message
            .get("view")
            .and_then(Value::as_str)
            .filter(|view| !view.is_empty()),
    ) else {
        return Err("invalid_request");
    };
    if !mission.decision_views.iter().any(|row| row.view == view) {
        return Err("gone");
    }
    Ok(json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "mission_view_reopen",
        "payload": {"mission": mission.id, "key": key, "view": view, "request_id": request_id},
    })
    .to_string()
    .into_bytes())
}

/// A phone's press on a closed View of a mission's decision: claimed and
/// dispatched as an answer is, so a repeat of the same press opens it once;
/// what the core then did, opened or refused, comes back on the row.
async fn reopen_mission_view(mobile: &Arc<Mobile>, phone_id: &str, message: &Value) -> Value {
    let Some(request_id) = request_id_of(message) else {
        return json!({"type": "mission_result", "ok": false, "reason": "invalid_request"});
    };
    let answer = |ok: bool, reason: Option<&str>| {
        json!({
            "type": "mission_result", "request_id": request_id,
            "mission": message.get("mission").and_then(Value::as_str), "ok": ok, "reason": reason,
        })
    };
    let bytes = match mission_view_reopen_event(message, &mobile.missions(), request_id) {
        Ok(bytes) => bytes,
        Err(reason) => {
            refusal_logged(
                "scope.refused",
                Some(phone_id),
                &format!("mission_view_reopen:{reason}"),
            );
            return answer(false, Some(reason));
        }
    };
    match dispatch_action(mobile, phone_id, request_id, bytes).await {
        Ok(()) => answer(true, None),
        Err(reason) => answer(false, Some(reason)),
    }
}

/// One action a phone's press asks for, admitted for dispatch once per request
/// id on one blocking thread: a repeat of the same press, on this socket or
/// another, answers from the claim, one still being sent answers
/// `in_flight`, and a dispatch that failed releases the claim so the phone
/// may send the id again. Admission counts as phone use even when the core
/// later refuses the action's meaning; it does not acknowledge that effect.
async fn dispatch_action(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    request_id: &str,
    bytes: Vec<u8>,
) -> Result<(), &'static str> {
    let (mobile, phone_id, request) = (
        Arc::clone(mobile),
        phone_id.to_owned(),
        request_id.to_owned(),
    );
    let dispatched = tokio::task::spawn_blocking(move || {
        mobile.still_admitted(&phone_id)?;
        match mobile.reserve_input(&phone_id, &request) {
            Reservation::Write => {}
            Reservation::Seen(InputState::Written) => return Ok(()),
            Reservation::Seen(_) => return Err("in_flight"),
        }
        match mobile.config.core.dispatch(bytes) {
            Ok(()) => {
                mobile.settle_input(&phone_id, &request, Some(InputState::Written));
                Ok(())
            }
            Err(_) => {
                // Nothing reached the core, so the phone may send this id again.
                mobile.settle_input(&phone_id, &request, None);
                Err("unavailable")
            }
        }
    })
    .await;
    match dispatched {
        Ok(result) => result,
        Err(_) => Err("unavailable"),
    }
}

/// What a phone's `automation` press asks, once it names a listed
/// automation: the one `automation_run`, `automation_pause` or
/// `automation_resume` event the desktop's buttons send (PRD automations
/// B34), `automation_look_seen` with the `run` a once automation's line
/// names, when the phone opens that line (mission-104 review m6), an
/// `automation_edit` of its notify or its end, or, naming no automation, an
/// `automation_add` registering a bot's draft card (round-3 S3, S18). A run
/// while one goes is refused here as the desktop's button is off (B19); the
/// core refuses it too.
fn automation_event(message: &Value, listed: &PhoneAutomations) -> Result<Vec<u8>, &'static str> {
    let action = match message.get("action").and_then(Value::as_str) {
        Some(action @ ("run" | "pause" | "resume" | "look_seen" | "add" | "edit")) => action,
        _ => return Err("invalid_request"),
    };
    let payload = if action == "add" {
        draft_registered(message)?
    } else {
        let id = message.get("id").and_then(Value::as_str);
        let Some(automation) = id.and_then(|id| listed.find(id)) else {
            return Err("gone");
        };
        if action == "run" && automation.running {
            return Err("running");
        }
        let mut payload = json!({"id": automation.id});
        if action == "look_seen" {
            let run = message
                .get("run")
                .and_then(Value::as_u64)
                .ok_or("invalid_request")?;
            payload["run"] = json!(run);
        }
        // The phone's sheet changes a bot automation's notify and its end
        // alone (round-3 S3); `until: null` runs it until it is turned off.
        if action == "edit" {
            let mut changed = false;
            for key in ["notify", "until"] {
                if let Some(value) = message.get(key) {
                    payload[key] = value.clone();
                    changed = true;
                }
            }
            if !changed {
                return Err("invalid_request");
            }
        }
        payload
    };
    Ok(json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": format!("automation_{action}"),
        "payload": payload,
    })
    .to_string()
    .into_bytes())
}

/// A phone's press on a bot's draft card (round-3 S18): the card it names
/// and what the operator picked there, its schedule, and its notify, end
/// and `run_now` when picked; the Mac takes the rest from the card itself.
fn draft_registered(message: &Value) -> Result<Value, &'static str> {
    let card = message.get("card").ok_or("invalid_request")?;
    let number = |key: &str| card.get(key).and_then(Value::as_u64);
    let (Some(thread), Some(item), Some(draft)) =
        (number("thread"), number("item"), number("draft"))
    else {
        return Err("invalid_request");
    };
    let schedule = message
        .get("schedule")
        .filter(|schedule| schedule.is_object())
        .ok_or("invalid_request")?;
    let mut payload = json!({
        "card": {"thread": thread, "item": item, "draft": draft},
        "schedule": schedule,
        "run_now": message.get("run_now").and_then(Value::as_bool).unwrap_or(false),
    });
    for key in ["notify", "until"] {
        if let Some(value) = message.get(key) {
            payload[key] = value.clone();
        }
    }
    Ok(payload)
}

/// A phone's [지금 실행], [멈춤] or [다시 켜기]: claimed by its request id
/// and dispatched as a mission answer is, so a repeat of the same press, on
/// this socket or another, reaches the core once (B36). What the core then
/// did comes back on the automation in the `automations` frame; this answers
/// only whether hided sent it.
async fn automation_request(mobile: &Arc<Mobile>, phone_id: &str, message: &Value) -> Value {
    let action = message.get("action").and_then(Value::as_str);
    let id = message.get("id").and_then(Value::as_str);
    let Some(request_id) = request_id_of(message) else {
        return json!({"type": "automation_result", "action": action, "id": id, "ok": false, "reason": "invalid_request"});
    };
    let answer = |ok: bool, reason: Option<&str>| {
        json!({
            "type": "automation_result", "request_id": request_id, "action": action,
            "id": id, "ok": ok, "reason": reason,
        })
    };
    // An id this phone already sent is answered from its claim before the
    // automation is judged again, so the repeat of a run that started is `ok`
    // and never `running`.
    if let Some(state) = mobile.claimed_input(phone_id, request_id) {
        return claim_answer(&answer, state);
    }
    let bytes = match automation_event(message, &mobile.automations()) {
        Ok(bytes) => bytes,
        Err(reason) => {
            refusal_logged(
                "scope.refused",
                Some(phone_id),
                &format!("automation:{reason}"),
            );
            return answer(false, Some(reason));
        }
    };
    match dispatch_action(mobile, phone_id, request_id, bytes).await {
        Ok(()) => answer(true, None),
        Err(reason) => answer(false, Some(reason)),
    }
}

/// A phone's read, merge or feedback request for a listed pull request: the
/// one core event the desktop's card sends, claimed by its request id on one
/// blocking thread, so a repeat of the same press (on this socket or another)
/// reaches GitHub once. What GitHub then did comes back on the card, in the
/// `prs` frame; this answers only whether hided sent the request.
async fn pr_request(mobile: &Arc<Mobile>, phone_id: &str, kind: &str, message: &Value) -> Value {
    let Some(request_id) = request_id_of(message) else {
        return json!({"type": "pr_result", "action": kind, "ok": false, "reason": "invalid_request"});
    };
    let answer = |ok: bool, reason: Option<&str>| {
        json!({
            "type": "pr_result", "request_id": request_id, "action": kind,
            "pr": message.get("pr").and_then(Value::as_str), "ok": ok, "reason": reason,
        })
    };
    let listed = mobile.prs();
    let built = match kind {
        "read_pr" => prs::card_read(message, &listed),
        "merge_pr" => prs::merge(message, &listed),
        _ => prs::feedback(message, &listed, request_id),
    };
    let bytes = match built {
        Ok(bytes) => bytes,
        Err(reason) => {
            refusal_logged("scope.refused", Some(phone_id), &format!("{kind}:{reason}"));
            return answer(false, Some(reason));
        }
    };
    // Only a merge is an effect to claim: a read sent twice reads twice.
    let claims = kind == "merge_pr";
    let (mobile, phone_id, request) = (
        Arc::clone(mobile),
        phone_id.to_owned(),
        request_id.to_owned(),
    );
    let dispatched = tokio::task::spawn_blocking(move || {
        mobile.still_admitted(&phone_id)?;
        if claims {
            match mobile.reserve_input(&phone_id, &request) {
                Reservation::Write => {}
                Reservation::Seen(InputState::Written) => return Ok(()),
                Reservation::Seen(_) => return Err("in_flight"),
            }
        }
        match mobile.config.core.dispatch(bytes) {
            Ok(()) => {
                if claims {
                    mobile.settle_input(&phone_id, &request, Some(InputState::Written));
                }
                Ok(())
            }
            Err(_) => {
                // Nothing reached the core, so the phone may send this id again.
                if claims {
                    mobile.settle_input(&phone_id, &request, None);
                }
                Err("unavailable")
            }
        }
    })
    .await;
    match dispatched {
        Ok(Ok(())) => answer(true, None),
        Ok(Err(reason)) => answer(false, Some(reason)),
        Err(_) => answer(false, Some("unavailable")),
    }
}

/// Wake agent, Retry and Start new session from a phone: the desktop's own
/// `agent_wake` for a pane the projection says holds a sleeping or failed
/// agent. The phone names the pane it sees; the core checks its record again.
async fn wake_agent(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    projection: &Projection,
) -> Value {
    let key = key_of(message);
    let answer = |ok: bool, reason: Option<&str>| {
        json!({
            "type": "sleep_result", "request_id": message.get("request_id"),
            "sleep_id": key.as_ref().map(AgentKey::tag), "ok": ok, "reason": reason,
        })
    };
    let (Some(_), Some(key)) = (request_id_of(message), key.as_ref()) else {
        return answer(false, Some("invalid_request"));
    };
    let bytes = match wake_action(message, projection, key) {
        Some(Wake::Dispatch(bytes)) => bytes,
        // A wake already running is the same intent and starts nothing.
        Some(Wake::Running) => return answer(true, None),
        None => {
            refusal_logged("scope.refused", Some(phone_id), "wake_not_available");
            return answer(false, Some("unavailable"));
        }
    };
    if mobile.still_admitted(phone_id).is_err() {
        return answer(false, Some("unavailable"));
    }
    match dispatch_action(
        mobile,
        phone_id,
        request_id_of(message).expect("validated above"),
        bytes,
    )
    .await
    {
        Ok(()) => answer(true, None),
        Err(reason) => answer(false, Some(reason)),
    }
}

/// The phone's Done on a person's turn (PRD ask-human B19): admitted only
/// for the declaration the phone lists on that row, then the same core event
/// the desktop sends, which settles it once however often it is pressed.
async fn human_turn_done(
    mobile: &Arc<Mobile>,
    phone_id: &str,
    message: &Value,
    projection: &Projection,
) -> Value {
    let answer = |ok: bool, reason: Option<&str>| {
        json!({
            "type": "human_turn_result", "request_id": message.get("request_id"),
            "ok": ok, "reason": reason,
        })
    };
    let Some(bytes) = human_turn_action(message, projection) else {
        refusal_logged("scope.refused", Some(phone_id), "human_turn_done");
        return answer(false, Some("unavailable"));
    };
    if mobile.still_admitted(phone_id).is_err() {
        return answer(false, Some("unavailable"));
    }
    match dispatch_action(
        mobile,
        phone_id,
        request_id_of(message).expect("validated above"),
        bytes,
    )
    .await
    {
        Ok(()) => answer(true, None),
        Err(reason) => answer(false, Some(reason)),
    }
}

/// The `human_turn_done` event for the declaration the listed row leads with,
/// or none for anything the phone does not list.
fn human_turn_action(message: &Value, projection: &Projection) -> Option<Vec<u8>> {
    if !message.as_object()?.keys().all(|name| {
        matches!(
            name.as_str(),
            "type" | "request_id" | "device_id" | "pane_id" | "declaration"
        )
    }) {
        return None;
    }
    request_id_of(message)?;
    let declaration = message.get("declaration")?.as_str()?;
    let listed = projection.find(&key_of(message)?)?.human_turn.as_ref()?;
    if listed.get("id").and_then(Value::as_str) != Some(declaration) {
        return None;
    }
    let event = json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "human_turn_done",
        "payload": {"declaration": declaration},
    });
    Some(event.to_string().into_bytes())
}

/// A phone's `×` or `되돌리기` on a question of a listed agent's session: the
/// desktop's own `session_missed_status`, for the session the row names, never
/// one the phone says.
fn session_ask_fold_event(message: &Value, projection: &Projection) -> Option<Vec<u8>> {
    let id = message.get("id")?.as_str()?;
    let status = message
        .get("status")?
        .as_str()
        .filter(|status| matches!(*status, "open" | "dismissed"))?;
    let agent = projection.find(&key_of(message)?)?;
    if status == "dismissed" && !agent.open_asks.iter().any(|ask| ask.id == id) {
        return None;
    }
    let session = agent.asking_session.as_ref()?;
    let event = json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "session_missed_status",
        "payload": {"session": session, "id": id, "status": status},
    });
    Some(event.to_string().into_bytes())
}

#[derive(Debug, Eq, PartialEq)]
enum Wake {
    Dispatch(Vec<u8>),
    Running,
}

/// What a phone's wake does: the `agent_wake` event, nothing when the agent
/// is already waking, and no action when the pane holds no sleeping agent.
fn wake_action(message: &Value, projection: &Projection, key: &AgentKey) -> Option<Wake> {
    if !message.as_object()?.keys().all(|name| {
        matches!(
            name.as_str(),
            "type" | "request_id" | "device_id" | "pane_id" | "fresh"
        )
    }) {
        return None;
    }
    let fresh = match message.get("fresh") {
        None => false,
        Some(value) => value.as_bool()?,
    };
    let sleep = projection.find(key)?.sleep.as_ref()?;
    if sleep.state == "waking" {
        return Some(Wake::Running);
    }
    let event = json!({
        "schema_version": hide_core::SCHEMA_VERSION, "kind": "agent_wake",
        "payload": {"pane_id": key.pane_id, "fresh": fresh},
    });
    Some(Wake::Dispatch(event.to_string().into_bytes()))
}

fn sleep_action<'a>(
    message: &'a Value,
    projection: &Projection,
    node: &str,
) -> Option<(SleepId, &'a str)> {
    // Reject hidden address/lineage overrides instead of silently dropping them.
    if !message
        .as_object()?
        .keys()
        .all(|key| matches!(key.as_str(), "type" | "sleep_id" | "request_id"))
    {
        return None;
    }
    let id = serde_json::from_value::<SleepId>(message.get("sleep_id")?.clone()).ok()?;
    let row = projection
        .sleeping(&id)
        .filter(|row| row.device_id == node)?;
    let event = message.get("type")?.as_str()?;
    match event {
        "wake_sleeping_session" if row.wake_available => Some((id, event)),
        "check_sleeping_session"
            if !row.checking
                && matches!(
                    row.phase,
                    DormantPhase::CloseUnknown | DormantPhase::WakeUnknown
                ) =>
        {
            Some((id, event))
        }
        _ => None,
    }
}

/// What a request id's claim answers: written is `ok`, the others say the write may still land or may have.
fn claim_answer(answer: &impl Fn(bool, Option<&str>) -> Value, state: InputState) -> Value {
    match state {
        InputState::Written => answer(true, None),
        InputState::InFlight => answer(false, Some("in_flight")),
        InputState::Uncertain => answer(false, Some("uncertain")),
    }
}

/// The stages a reply attaches (`uploads.rs`), in order; `Err` for a field of
/// another shape, more files than one input attaches, or a stage named twice.
pub(super) fn stages_of(message: &Value) -> Result<Vec<String>, &'static str> {
    let Some(stages) = message.get("stages") else {
        return Ok(Vec::new());
    };
    let stages: Vec<String> = stages
        .as_array()
        .ok_or("invalid_request")?
        .iter()
        .map(|stage| {
            stage
                .as_str()
                .filter(|stage| crate::attachments::valid_request_id(stage))
                .map(str::to_owned)
                .ok_or("invalid_request")
        })
        .collect::<Result<_, _>>()?;
    if stages.len() > operator_input::MAX_FILES {
        return Err("too_many_files");
    }
    let mut seen = std::collections::HashSet::new();
    if !stages.iter().all(|stage| seen.insert(stage)) {
        return Err("invalid_request");
    }
    Ok(stages)
}

/// The words an agent of `device_id` reads from the phone, a reply's or the
/// first instruction of a start: the attached files' paths, committed from
/// the store and, for another machine, staged there first (the desktop
/// conversation's own step, `operator_input::Attach`), then the text.
/// Blocks on the store and the nodes.
pub(super) fn attached_words(
    mobile: &Mobile,
    connection: u64,
    device_id: &str,
    text: &str,
    stages: &[String],
) -> Result<String, &'static str> {
    if stages.is_empty() {
        return Ok(text.to_owned());
    }
    let paths = mobile
        .attachments()
        .commit_reply(connection, stages)
        .map_err(|reason| match reason {
            // A stage released with a lost connection, or never closed: the
            // phone uploads it again.
            "unknown_stage" | "stage_incomplete" => "attachment_lost",
            other => other,
        })?;
    // The machine that holds the pane names its own staging, one request
    // per attempt.
    let staging = crate::attachments::random_id().ok_or("unavailable")?;
    mobile
        .input_attach(device_id)?
        .words(text, &paths, &staging)
}

/// How a phone's input that went ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Written {
    Typed,
    /// Held in the pane's line for the agent's rest.
    Queued,
}

/// Holds a reply in the pane's line: its files move from the staging folder
/// to the one waiting input keeps (`Attachments::hold_reply`), so they
/// outlive a restart, and the core keeps the words.
fn queue_reply(
    mobile: &Mobile,
    connection: u64,
    pane_id: &str,
    text: &str,
    stages: &[String],
) -> Result<(), &'static str> {
    let (paths, bytes) = if stages.is_empty() {
        (Vec::new(), 0)
    } else {
        let committed = mobile
            .attachments()
            .commit_reply(connection, stages)
            .map_err(|reason| match reason {
                "unknown_stage" | "stage_incomplete" => "attachment_lost",
                other => other,
            })?;
        let in_use = mobile
            .config
            .core
            .input_files_in_use()
            .map_err(|_| "unavailable")?;
        mobile.attachments().hold_reply(&committed, &in_use)?
    };
    let stage_id = crate::attachments::random_id().ok_or("unavailable")?;
    mobile
        .config
        .core
        .queue_input(pane_id, text.to_owned(), paths, bytes, stage_id)
        .map(|_| ())
        .map_err(|reason| match reason.as_str() {
            hide_core::QUEUE_FULL => hide_core::QUEUE_FULL,
            hide_core::QUEUE_FILES_FULL => hide_core::QUEUE_FILES_FULL,
            "pane_gone" => "gone",
            _ => "unavailable",
        })
}

/// The ask the open detail shows now, if the input is for its agent.
fn shown_now(
    shown: &Option<tokio::sync::watch::Receiver<Option<ask::Shown>>>,
) -> Option<ask::Shown> {
    shown.as_ref().and_then(|shown| shown.borrow().clone())
}

async fn input(
    mobile: &Arc<Mobile>,
    connection: u64,
    phone_id: &str,
    message: &Value,
    projection: &Projection,
    shown: Option<(AgentKey, tokio::sync::watch::Receiver<Option<ask::Shown>>)>,
) -> Value {
    let Some(request_id) = request_id_of(message) else {
        return json!({"type": "input_result", "ok": false, "reason": "invalid_request"});
    };
    let answer = |ok: bool, reason: Option<&str>| json!({"type": "input_result", "request_id": request_id, "ok": ok, "reason": reason});
    // One decision per request id: an id this phone already sent is answered from its claim before the agent, the
    // ask or the text are judged again (B27), so a written reply's repeat is `ok` and never `stale` or `gone`.
    if let Some(state) = mobile.claimed_input(phone_id, request_id) {
        return claim_answer(&answer, state);
    }
    let Some((key, agent)) =
        key_of(message).and_then(|key| projection.find(&key).map(|agent| (key, agent)))
    else {
        refusal_logged("scope.refused", Some(phone_id), "input_not_an_agent");
        return answer(false, Some("gone"));
    };
    // An input that was written for one ask (a notification's Reply) lands only while the agent is still in that
    // ask: `turn` is the `ask.turn` of the notice, the agent's last change of state. Without it the input is the
    // phone screen's own, made while looking at the agent.
    match message.get("turn") {
        None => {}
        Some(Value::String(turn)) => {
            let asking = matches!(agent.demand.as_str(), "question" | "approval");
            if !asking
                || agent.changed_at_unix_ms.map(|at| at.to_string()).as_deref()
                    != Some(turn.as_str())
            {
                return answer(false, Some("stale"));
            }
        }
        Some(_) => return answer(false, Some("invalid_request")),
    }
    let text = message.get("text").and_then(Value::as_str);
    let engine_key = message.get("key").and_then(Value::as_str);
    // A choice on the agent's own ask (Doop 03, 04), always written for the
    // ask the phone's open detail showed, of the kind it declares: typed as
    // the keys its screen takes, never as text.
    let choice = message.get("choice").and_then(Value::as_str);
    let turn = message
        .get("turn")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let stages = match stages_of(message) {
        Ok(stages) => stages,
        Err(reason) => return answer(false, Some(reason)),
    };
    let files = stages.len();
    let declared = message
        .get("kind")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let shown = shown
        .filter(|(detail, _)| key_of(message).as_ref() == Some(detail))
        .map(|(_, shown)| shown);
    // ■ on the reply bar (PRD desk-queue D-11): the agent's own interrupt
    // keys, which the core names while the agent works.
    let interrupt = message.get("interrupt") == Some(&Value::Bool(true));
    // `그대로 보내기` on the strip above the reply: the words the strip shows,
    // submitted where the terminal's input holds them (`Typed::Left`).
    let leftover = message.get("leftover").and_then(Value::as_str);
    let problem = match (text, engine_key, choice) {
        _ if leftover.is_some() => (interrupt
            || text.is_some()
            || engine_key.is_some()
            || choice.is_some()
            || !stages.is_empty()
            || leftover.is_some_and(|words| words.trim().is_empty()))
        .then_some("invalid_request"),
        (None, None, None) if interrupt && stages.is_empty() => None,
        _ if interrupt => Some("invalid_request"),
        (Some(text), None, None) => operator_input::problem(text, stages.len()),
        // Only words carry files.
        _ if !stages.is_empty() => Some("invalid_request"),
        (None, Some(key), None) => pane::engine_key(key).is_none().then_some("unknown_key"),
        (None, None, Some(choice)) => match (&turn, &declared) {
            (Some(turn), Some(kind)) => {
                ask::keys(agent, shown_now(&shown).as_ref(), turn, kind, choice).err()
            }
            _ => Some("invalid_request"),
        },
        _ => Some("invalid_request"),
    };
    if let Some(problem) = problem {
        return answer(false, Some(problem));
    }
    // One claim per request id, taken before writing: a repeat that arrives
    // while the first is still being written, or after the engine's answer was
    // lost, is answered from the claim and never written again (B27).
    match mobile.reserve_input(phone_id, request_id) {
        Reservation::Write => {}
        Reservation::Seen(state) => return claim_answer(&answer, state),
    }
    let pane_id = key.engine_pane_id().to_owned();
    let core_pane_id = key.pane_id.clone();
    let device_id = key.device_id.clone();
    let writer = Arc::clone(mobile);
    let text = text.map(str::to_owned);
    let engine_key = engine_key.and_then(pane::engine_key).map(str::to_owned);
    let choice = choice.map(str::to_owned);
    let asked_key = key.clone();
    let leftover = leftover.map(str::to_owned);
    // The blocking write owns settlement even if its async caller is cancelled.
    // A panic or a queued closure dropped at shutdown conservatively settles Uncertain.
    struct Settlement {
        mobile: Arc<Mobile>,
        phone_id: String,
        request_id: String,
        state: Option<InputState>,
    }
    impl Drop for Settlement {
        fn drop(&mut self) {
            self.mobile
                .settle_input(&self.phone_id, &self.request_id, self.state);
        }
    }
    let mut settlement = Settlement {
        mobile: Arc::clone(mobile),
        phone_id: phone_id.to_owned(),
        request_id: request_id.to_owned(),
        state: Some(InputState::Uncertain),
    };
    let result = tokio::task::spawn_blocking(move || {
        let result = (|| {
            let chosen = match &choice {
                Some(choice) => {
                    let projection = writer.projection_now();
                    let agent = projection.find(&asked_key).ok_or("gone")?;
                    let turn = turn.as_deref().ok_or("invalid_request")?;
                    let kind = declared.as_deref().ok_or("invalid_request")?;
                    Some(ask::keys(
                        agent,
                        shown_now(&shown).as_ref(),
                        turn,
                        kind,
                        choice,
                    )?)
                }
                None => None,
            };
            let chosen_keys: Vec<&str> = chosen
                .iter()
                .flat_map(|(keys, _)| keys.iter().map(String::as_str))
                .collect();
            let pressed;
            let words;
            // The agent kind whose terminal input the write reads first, where
            // the core trusts its read (`Core::composer_kind`); empty, none.
            let composer: String;
            let interrupting: Vec<String>;
            let interrupt_keys: Vec<&str>;
            let typed = match (&text, engine_key.as_deref(), &chosen) {
                (None, None, None) if leftover.is_some() => {
                    composer = writer
                        .config
                        .core
                        .composer_kind(&core_pane_id)
                        .map_err(|_| "unavailable")?;
                    Typed::Left {
                        words: leftover.as_deref().unwrap_or_default(),
                        agent: &composer,
                    }
                }
                (None, None, None) if interrupt => {
                    interrupting = writer
                        .config
                        .core
                        .interrupt(&core_pane_id, hide_core::InterruptStep::Start)
                        .map_err(interrupt_refusal)?;
                    interrupt_keys = interrupting.iter().map(String::as_str).collect();
                    // Typed only while the engine still reads the agent at
                    // work where it types them (D-24).
                    Typed::Interrupt(&interrupt_keys)
                }
                // While the agent works, or words wait ahead of these, the
                // reply waits in the pane's line as a session input's does
                // (PRD desk-queue D-01, D-11).
                (Some(text), _, _)
                    if writer
                        .config
                        .core
                        .input_waits(&core_pane_id)
                        .map_err(|_| "unavailable")? =>
                {
                    queue_reply(&writer, connection, &core_pane_id, text, &stages)?;
                    return Ok(Written::Queued);
                }
                (Some(text), _, _) => {
                    words = attached_words(&writer, connection, &device_id, text, &stages)?;
                    composer = writer
                        .config
                        .core
                        .composer_kind(&core_pane_id)
                        .map_err(|_| "unavailable")?;
                    Typed::Words {
                        text: &words,
                        agent: &composer,
                    }
                }
                (None, Some(key), _) => {
                    pressed = [key];
                    Typed::Keys(&pressed)
                }
                // Typed only while the agent's screen shows the ask the
                // phone was shown.
                (None, None, Some((_, screen))) => Typed::Choice {
                    keys: &chosen_keys,
                    screen,
                },
                (None, None, None) => unreachable!("validated above"),
            };
            // Words, and the Enter that submits what the terminal holds: either
            // begins a turn of the operator's.
            let reply = matches!(typed, Typed::Words { .. } | Typed::Left { .. });
            let stopping = matches!(typed, Typed::Interrupt(_));
            // The one operator write the desktop conversation takes too: the
            // node's permit, then the gate's admission, asked here, at the
            // write, and held until it returns, so a reply queued while the
            // agent was awake is refused if its pane has closed since, and a
            // sleep that starts now waits for this write to land first. A
            // write for an ask looks last that the agent still asks it; the
            // phone's own list may be a second behind otherwise.
            let ready = || {
                if let (Some(choice), Some(turn), Some(kind), Some(chosen)) =
                    (&choice, &turn, &declared, &chosen)
                {
                    let projection = writer.projection_now();
                    let agent = projection.find(&asked_key).ok_or("stale")?;
                    // The ask shown since may be another call's or kind.
                    if ask::keys(agent, shown_now(&shown).as_ref(), turn, kind, choice)? != *chosen
                    {
                        return Err("stale");
                    }
                }
                // ■ looks last that the agent still works and asks nothing:
                // it may have turned to a question since the press (B12).
                if stopping {
                    writer
                        .config
                        .core
                        .interrupt(&core_pane_id, hide_core::InterruptStep::Ready)
                        .map_err(interrupt_refusal)?;
                }
                let engine = writer.engine(&device_id).map_err(|error| match error {
                    PaneError::DeviceUnreachable => "device_unreachable",
                    _ => "unavailable",
                })?;
                // Before the write, so the doorbell cannot judge the pane
                // clean while the input is landing; a refused write only
                // holds the pane.
                writer.note_input(&core_pane_id, reply);
                Ok(engine)
            };
            let sent = operator_input::write(
                writer.terminals(),
                writer.input_gate(),
                &core_pane_id,
                &pane_id,
                typed,
                &ready,
            );
            if reply && sent.is_ok() {
                writer.note_submit(&core_pane_id);
            }
            if reply
                && let Err(unwritten) = &sent
                && unwritten.certain()
            {
                writer.note_unsent(&core_pane_id, unwritten);
            }
            // ■'s answer, as the write came back: the core pauses the pane's
            // waiting words when the keys may have landed, and takes the
            // screen's refusal as a fact of the turn.
            if stopping
                && let Err(message) = writer.config.core.interrupt(
                    &core_pane_id,
                    hide_core::InterruptStep::Answered {
                        written: sent.clone(),
                    },
                )
            {
                hide_core::diagnostic!(json!({
                    "component": "mobile_phone", "kind": "input.interrupt_unsettled",
                    "pane_id": core_pane_id, "message": message,
                }));
            }
            sent.map(|()| Written::Typed).map_err(|unwritten| {
                if unwritten.certain() {
                    pane::unwritten_reason(unwritten)
                } else {
                    "uncertain"
                }
            })
        })();
        // A definitive refusal releases the id; an uncertain write keeps it
        // reserved, so a repeat is answered from the claim and never typed
        // twice.
        settlement.state = match result {
            Ok(_) => Some(InputState::Written),
            Err("uncertain") => Some(InputState::Uncertain),
            Err(_) => None,
        };
        drop(settlement);
        result
    })
    .await
    .unwrap_or(Err("uncertain"));
    match result {
        Ok(written) => {
            if message.get("choice").is_some() {
                mobile
                    .config
                    .core
                    .note_feature_used(hide_core::product_analytics::Feature::PhoneAnswer);
            }
            if files > 0 {
                mobile
                    .config
                    .core
                    .note_feature_used(hide_core::product_analytics::Feature::PhoneAttachments);
            }
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "input.sent", "phone_id": phone_id,
                "device_id": key.device_id,
                "kind_of_input": if interrupt { "interrupt" } else if message.get("key").is_some() { "key" } else if message.get("choice").is_some() { "choice" } else { "reply" },
                "files": files, "queued": written == Written::Queued,
            }));
            let mut answered = answer(true, None);
            // An addition an older bundle reads past: the reply waits in the
            // pane's line, which the conversation frame shows.
            if written == Written::Queued {
                answered["queued"] = json!(true);
            }
            answered
        }
        Err(reason) => {
            hide_core::diagnostic!(json!({
                "component": "mobile_phone", "kind": "input.failed", "phone_id": phone_id,
                "reason": reason,
            }));
            answer(false, Some(reason))
        }
    }
}

/// What the phone is told of a refused ■ (PRD desk-queue B12).
fn interrupt_refusal(reason: String) -> &'static str {
    match reason.as_str() {
        "agent_asking" => "agent_asking",
        "agent_not_working" => "agent_not_working",
        "interrupt_unsupported" => "interrupt_unsupported",
        "pane_gone" => "gone",
        _ => "unavailable",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_core::missions::ANSWER_LIMIT;

    /// What a phone with nothing open has, its View content going to `frames`
    /// on the direct road.
    fn opened(frames: &mpsc::Sender<Value>) -> Open {
        Open::new(
            looks::Reads::default(),
            looks::Outlet {
                frames: frames.clone(),
                pace: Arc::default(),
                budget: None,
            },
        )
    }

    /// PRD device-connect-iroh B56: the phone is told each other machine
    /// this computer opens that tells it work of its own, by the name the
    /// peers list gives it; one the peers list does not name, or one that
    /// tells no work, is not told, and a computer that opens none sends the
    /// meta frame as before.
    #[test]
    fn the_phone_is_told_the_machines_this_computer_opens_that_run_their_own_work() {
        let rest = json!({"navigator": {
            "peers": [
                {"key": "k1", "device_id": "mini", "name": "맥미니"},
                {"key": "k2", "device_id": "pc", "name": "Windows PC"},
                {"key": "k3", "device_id": "nas", "name": "NAS"},
            ],
            "peer_work": [
                {"device_id": "mini", "key": "k1", "needs_you": 1, "done": 0},
                {"device_id": "pc", "key": "k2", "needs_you": 0, "done": 0},
                {"device_id": "ghost", "key": "k9", "needs_you": 0, "done": 0},
            ],
        }});
        let machines = super::super::other_machines(&rest);
        let meta = PhoneMeta {
            machines,
            ..PhoneMeta::default()
        };
        assert_eq!(
            meta_frame(&meta)["machines"],
            json!([
                {"machine": "pc", "name": "Windows PC"},
                {"machine": "mini", "name": "맥미니"},
            ])
        );
        let none = PhoneMeta {
            machines: super::super::other_machines(&json!({"navigator": {}})),
            ..PhoneMeta::default()
        };
        assert!(meta_frame(&none).get("machines").is_none());
    }

    /// The phone names the row and the question; the session is the row's own,
    /// so `되돌리기` still finds it once the row lists no question.
    #[test]
    fn a_phone_puts_a_listed_question_away_in_the_session_its_row_names() {
        let projected = |row: Value| {
            super::super::projection::project(&json!({"navigator": {"agents": [row]}}), "test-node")
        };
        let row = json!({
            "pane_id": "w1:p1", "group": "needs_you", "mark": "turn", "identity_label": "task",
            "agent_kind": "claude", "session_id": "s", "changed_at_unix_ms": 1,
            "status_code": "idle", "demand": "none",
        });
        let mut asks = row.clone();
        asks["open_asks"] = json!({
            "session": {"device_id": "d", "agent": "claude", "session_id": "asked"},
            "items": [{"id": "q1", "text": "Deploy?", "at_unix_ms": 5}],
        });
        let asking = projected(asks);
        let message = |id: &str, status: &str| {
            json!({"type": "session_ask_fold", "device_id": "test-node", "pane_id": "w1:p1",
                   "id": id, "status": status})
        };
        let event = |message: &Value, projection: &Projection| {
            session_ask_fold_event(message, projection)
                .map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap())
        };
        let away = event(&message("q1", "dismissed"), &asking).unwrap();
        assert_eq!(away["kind"], "session_missed_status");
        assert_eq!(
            away["payload"],
            json!({"session": {"device_id": "d", "agent": "claude", "session_id": "asked"},
                   "id": "q1", "status": "dismissed"})
        );
        assert_eq!(event(&message("q9", "dismissed"), &asking), None);
        assert_eq!(event(&message("q1", "gone"), &asking), None);
        let back = event(&message("q1", "open"), &projected(row.clone())).unwrap();
        assert_eq!(back["payload"]["session"]["session_id"], "s");
    }

    #[test]
    fn a_look_request_names_a_pane_and_a_view_id_and_nothing_a_path_could_ride_in() {
        let ask = |field: Option<&str>, pane: &str| {
            let mut message = json!({
                "type": "look_open", "request_id": "r-1", "device_id": "test-node",
                "pane_id": pane, "view_id": "view-1",
            });
            if let Some(field) = field {
                message[field] = json!("/etc/passwd");
            }
            message
        };
        let refused = |message: &Value| look_scope(message).err();
        assert!(look_scope(&ask(None, "w1:p1")).is_ok());
        for field in ["path", "root", "checkout", "file"] {
            assert_eq!(
                refused(&ask(Some(field), "w1:p1")),
                Some(LookRefusal {
                    reason: format!("look_field:{field}")
                })
            );
        }
        // A pane the agent list no longer holds passes the first checks: the
        // core's list of what that pane opened decides the rest
        // (`look_target`), so an ended agent's View still open is read.
        assert!(look_scope(&ask(None, "w9:p9")).is_ok());
        let mut no_view = ask(None, "w1:p1");
        no_view.as_object_mut().unwrap().remove("view_id");
        assert_eq!(
            refused(&no_view).map(|refusal| refusal.reason),
            Some("look_request".to_owned())
        );
        let mut no_pane = ask(None, "w1:p1");
        no_pane.as_object_mut().unwrap().remove("pane_id");
        assert_eq!(
            refused(&no_pane),
            Some(LookRefusal {
                reason: "look_request".to_owned()
            })
        );
    }

    /// mission-135: a Hide Bot thread's View is named by the thread and the
    /// View's id alone; a thread beside a pane, or one that is not a number,
    /// is refused before the core is asked.
    #[test]
    fn a_threads_look_request_names_the_thread_and_a_view_id_alone() {
        let thread =
            json!({"type": "look_open", "request_id": "r-1", "thread": 12, "view_id": "view-1"});
        let (scope, request) = look_scope(&thread).expect("a thread's View");
        assert_eq!(scope, looks::Scope::Thread(12));
        assert_eq!(request.view_id, "view-1");
        let mut beside = thread.clone();
        beside["pane_id"] = json!("w1:p1");
        beside["device_id"] = json!("test-node");
        let mut word = thread.clone();
        word["thread"] = json!("12");
        for message in [beside, word] {
            assert_eq!(
                look_scope(&message).err(),
                Some(LookRefusal {
                    reason: "look_request".to_owned()
                })
            );
        }
    }

    /// mission-123 c3: the scope answers in words a phone bundle from before
    /// this build already reads (`closed` as closed, `refused` and
    /// `unavailable` as a failed read), so an older phone on this Mac works
    /// as it did; `web/src/mobile/lookContent.test.ts` holds that bundle's
    /// reading of these same words.
    #[test]
    fn the_scope_answers_only_in_words_every_phone_bundle_reads() {
        let words = [
            ScopeAnswer::Refused,
            ScopeAnswer::Unavailable,
            ScopeAnswer::Closed,
        ]
        .map(ScopeAnswer::word);
        assert_eq!(words, ["refused", "unavailable", "closed"]);
        let message = json!({"type": "look_open", "request_id": "r-1", "view_id": "v-1"});
        assert_eq!(
            look_refused(&message, ScopeAnswer::Closed),
            json!({"type": "look_result", "request_id": "r-1", "view_id": "v-1", "state": "closed"})
        );
    }

    #[test]
    fn a_phone_can_act_only_on_a_current_local_sleep_intent() {
        let mut row = json!({
            "sleep_id": "sleep-a-1", "node_id": "local", "kind": "pi",
            "identity_label": "Review parser", "group": "seen", "phase": "sleeping",
            "since_unix_ms": 1, "wake_available": true, "checking": false, "reason": null,
        });
        let projection = |row: &Value| {
            super::super::projection::project(
                &json!({"navigator": {"agents": [], "sleeping_sessions": [row]}}),
                "local",
            )
        };
        let mut message = json!({"type": "wake_sleeping_session", "sleep_id": "sleep-a-1", "request_id": "request-1"});
        assert!(sleep_action(&message, &projection(&row), "local").is_some());
        assert!(sleep_action(&message, &projection(&row), "other").is_none());
        message["pane_id"] = json!("retired-pane");
        assert!(sleep_action(&message, &projection(&row), "local").is_none());
        message.as_object_mut().unwrap().remove("pane_id");
        message["sleep_id"] = json!("sleep-a-2");
        assert!(sleep_action(&message, &projection(&row), "local").is_none());
        message["sleep_id"] = json!("sleep-a-1");
        row["wake_available"] = json!(false);
        row["phase"] = json!("wake_unknown");
        assert!(sleep_action(&message, &projection(&row), "local").is_none());
        message["type"] = json!("check_sleeping_session");
        assert!(sleep_action(&message, &projection(&row), "local").is_some());
        row["checking"] = json!(true);
        assert!(sleep_action(&message, &projection(&row), "local").is_none());
    }

    fn sleeping_projection(state: Option<&str>) -> Projection {
        let mut agent = json!({
            "pane_id": "w1:p1", "group": "seen", "mark": "asleep", "identity_label": "Review parser",
            "agent_kind": "claude", "status_code": "sleeping", "demand": "none",
        });
        if let Some(state) = state {
            agent["sleep"] = json!({
                "state": state, "reason": null, "since_unix_ms": 1, "progress": null,
            });
        }
        super::super::projection::project(&json!({"navigator": {"agents": [agent]}}), "test-node")
    }

    fn asking_projection(demand: &str, changed_at: u64) -> Projection {
        let agent = json!({
            "pane_id": "w1:p1", "group": "needs_you", "mark": "turn", "identity_label": "Review parser",
            "agent_kind": "claude", "status_code": demand, "demand": demand, "changed_at_unix_ms": changed_at,
        });
        super::super::projection::project(&json!({"navigator": {"agents": [agent]}}), "test-node")
    }

    /// A reply written for one ask never lands in another: a notice's Reply, answered after the agent has asked
    /// something else or moved on, is refused as stale and writes nothing.
    #[tokio::test]
    async fn an_input_written_for_an_ask_is_refused_once_the_agent_is_in_another() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let ask = |request: &str, turn: Value| {
            input_message(request, json!({"text": "yes", "turn": turn}))
        };
        let waiting = asking_projection("question", 5);
        for (request, turn, listed) in [
            ("older", json!("4"), &waiting),
            ("later", json!("5"), &asking_projection("approval", 6)),
            ("moved-on", json!("5"), &sleeping_projection(None)),
        ] {
            let answer = input(&mobile, 0, "phone-a", &ask(request, turn), listed, None).await;
            assert_eq!(
                (answer["ok"].as_bool(), reason(&answer)),
                (Some(false), Some("stale")),
                "{request}"
            );
        }
        let wrong_type = input(
            &mobile,
            0,
            "phone-a",
            &ask("number", json!(5)),
            &waiting,
            None,
        )
        .await;
        assert_eq!(reason(&wrong_type), Some("invalid_request"));
        // The matching turn passes the check and goes on to the write, which these tests do not wire.
        let matching = input(
            &mobile,
            0,
            "phone-a",
            &ask("same", json!("5")),
            &waiting,
            None,
        )
        .await;
        assert_ne!(reason(&matching), Some("stale"));
        // The phone screen's own input carries no turn and is not held to one.
        let own = input(
            &mobile,
            0,
            "phone-a",
            &input_message("own", json!({"text": "yes"})),
            &waiting,
            None,
        )
        .await;
        assert_ne!(reason(&own), Some("stale"));
    }

    /// words-back: `그대로 보내기` carries the strip's words and nothing else: beside words, a key, a choice, files or
    /// ■, or with blank words, nothing is reserved or written.
    #[tokio::test]
    async fn send_as_is_is_refused_beside_anything_else_or_with_blank_words() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let listed = asking_projection("question", 5);
        for (request, fields) in [
            (
                "with-text",
                json!({"leftover": "로그인 버그 고쳐줘", "text": "yes"}),
            ),
            (
                "with-key",
                json!({"leftover": "로그인 버그 고쳐줘", "key": "enter"}),
            ),
            (
                "with-stop",
                json!({"leftover": "로그인 버그 고쳐줘", "interrupt": true}),
            ),
            (
                "with-choice",
                json!({"leftover": "로그인 버그 고쳐줘", "choice": "allow", "turn": "5", "kind": "permission"}),
            ),
            ("blank", json!({"leftover": "  "})),
        ] {
            let answer = input(
                &mobile,
                0,
                "phone-a",
                &input_message(request, fields),
                &listed,
                None,
            )
            .await;
            assert_eq!(reason(&answer), Some("invalid_request"), "{request}");
            assert_eq!(mobile.claimed_input("phone-a", request), None, "{request}");
        }
    }

    /// A choice is written only for the ask the phone's open detail showed, named by its turn and kind, and only one
    /// the agent's screen takes: without a turn or a kind, with a turn the agent has left, for another kind, with no
    /// detail showing the ask, on a permission tied to no command, or naming a choice its keys do not reach, nothing
    /// is reserved or written.
    #[tokio::test]
    async fn a_choice_is_refused_outside_the_ask_the_phone_showed_or_its_agents_keys() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let waiting = asking_projection("approval", 5);
        let key = key_of(&input_message("key", json!({}))).unwrap();
        let agent = waiting.find(&key).unwrap();
        let command = super::super::calls::OpenCall {
            id: "toolu_1".to_owned(),
            command: Some("cargo test".to_owned()),
            plan: false,
            since_ms: Some(4),
        };
        let shown_with = |pending: super::super::calls::Pending<'_>| {
            let (told, shown) = tokio::sync::watch::channel(ask::of(agent, Some(&pending)));
            (told, Some((key.clone(), shown)))
        };
        let (_told, shown) = shown_with(super::super::calls::Pending::One(&command));
        let (_untold, untied) = shown_with(super::super::calls::Pending::Nothing);
        let choice = |choice: &str, turn: &str, kind: &str| json!({"choice": choice, "turn": turn, "kind": kind});
        for (request, fields, detail, expected) in [
            (
                "no-turn",
                json!({"choice": "allow", "kind": "permission"}),
                &shown,
                "invalid_request",
            ),
            (
                "no-kind",
                json!({"choice": "allow", "turn": "5"}),
                &shown,
                "invalid_request",
            ),
            (
                "old-turn",
                choice("allow", "4", "permission"),
                &shown,
                "stale",
            ),
            (
                "other-kind",
                choice("approve", "5", "plan_approval"),
                &shown,
                "stale",
            ),
            ("unseen", choice("deny", "5", "permission"), &None, "stale"),
            (
                "untied",
                choice("deny", "5", "permission"),
                &untied,
                "unknown_choice",
            ),
            (
                "no-such",
                choice("approve", "5", "permission"),
                &shown,
                "unknown_choice",
            ),
            (
                "with-text",
                json!({"choice": "allow", "turn": "5", "kind": "permission", "text": "yes"}),
                &shown,
                "invalid_request",
            ),
        ] {
            let answer = input(
                &mobile,
                0,
                "phone-a",
                &input_message(request, fields),
                &waiting,
                detail.clone(),
            )
            .await;
            assert_eq!(reason(&answer), Some(expected), "{request}");
            assert_eq!(mobile.claimed_input("phone-a", request), None, "{request}");
        }
        // The matching turn, kind and shown command, and a choice Claude Code's screen takes, go on to the write,
        // which these tests do not wire.
        let matching = input(
            &mobile,
            0,
            "phone-a",
            &input_message("allow", choice("deny", "5", "permission")),
            &waiting,
            shown.clone(),
        )
        .await;
        assert!(!matches!(
            reason(&matching),
            Some("stale" | "unknown_choice" | "invalid_request")
        ));
    }

    /// A notice's Reply that was written and is sent again with the same request id (a retry after a lost answer or a
    /// crash) is answered `ok` and written nothing, even though the agent has left the ask the reply was made for.
    #[tokio::test]
    async fn a_written_replys_repeat_is_ok_after_the_agent_moved_on() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let ask = |request: &str| input_message(request, json!({"text": "yes", "turn": "5"}));
        // The first send was written while the ask matched (the write itself is not wired in these tests).
        assert_eq!(mobile.reserve_input("phone-a", "sent"), Reservation::Write);
        mobile.settle_input("phone-a", "sent", Some(InputState::Written));
        // Afterwards the agent is in another ask, asleep, or its pane is gone: the repeat is still `ok`.
        for listed in [
            asking_projection("approval", 6),
            sleeping_projection(None),
            asking_projection("none", 7),
        ] {
            let again = input(&mobile, 0, "phone-a", &ask("sent"), &listed, None).await;
            assert_eq!((again["ok"].as_bool(), reason(&again)), (Some(true), None));
        }
        let gone = input(
            &mobile,
            0,
            "phone-a",
            &ask("sent"),
            &super::super::projection::project(&json!({"navigator": {"agents": []}}), "test-node"),
            None,
        )
        .await;
        assert_eq!(
            gone["ok"], true,
            "a closed pane does not undo a written reply"
        );
        // A claim does not turn a new id into `ok`: the same ask moved on is still `stale`.
        let other = input(
            &mobile,
            0,
            "phone-a",
            &ask("new"),
            &asking_projection("approval", 6),
            None,
        )
        .await;
        assert_eq!(reason(&other), Some("stale"));
        // The states a claim answers with, by the one mapping.
        for (id, state, expected) in [
            ("flying", InputState::InFlight, Some("in_flight")),
            ("unsure", InputState::Uncertain, Some("uncertain")),
        ] {
            assert_eq!(mobile.reserve_input("phone-a", id), Reservation::Write);
            mobile.settle_input("phone-a", id, Some(state));
            let answer = input(
                &mobile,
                0,
                "phone-a",
                &ask(id),
                &asking_projection("approval", 6),
                None,
            )
            .await;
            assert_eq!(
                (answer["ok"].as_bool(), reason(&answer)),
                (Some(false), expected)
            );
        }
    }

    /// A phone asks whether a message whose answer it lost was written
    /// (`known`): a claimed id is answered by its claim, and any other is
    /// `not_known` with nothing claimed, so nothing is typed, whatever the
    /// question carries beside it. The memory's name says when that answer
    /// can be believed.
    #[tokio::test]
    async fn a_lost_message_is_asked_about_by_its_id_under_the_same_memory() {
        let root = tempfile::tempdir().unwrap();
        let gate = Arc::default();
        let mobile = mobile_with(root.path(), &gate);
        let name = || mobile.input_memory("phone-a").expect("a named memory");
        let ask = async |id: &str, body: Value| {
            let answer = known(&mobile, "phone-a", &input_message(id, body)).await;
            (
                answer["ok"].as_bool() == Some(true),
                answer["reason"].as_str().map(str::to_owned),
            )
        };
        let first = name();
        assert_eq!(mobile.reserve_input("phone-a", "sent"), Reservation::Write);
        mobile.settle_input("phone-a", "sent", Some(InputState::Written));
        assert_eq!(ask("sent", json!({"known": true})).await, (true, None));
        // An id is claimed before anything is written, so one still unclaimed wrote nothing.
        for body in [
            json!({"known": true}),
            json!({"known": true, "text": ""}),
            json!({"known": true, "text": "네"}),
            json!({"known": true, "key": "Enter"}),
            json!({"known": true, "leftover": "네"}),
            json!({"known": true, "interrupt": true}),
            json!({"known": false, "text": "네"}),
        ] {
            assert_eq!(
                ask("never", body.clone()).await,
                (false, Some("not_known".to_owned())),
                "{body}"
            );
            assert_eq!(mobile.claimed_input("phone-a", "never"), None, "{body}");
        }
        // The name stands while everything claimed under it is remembered.
        let mut claims = 0;
        while mobile.claimed_input("phone-a", "sent").is_some() {
            claims += 1;
            let _ = mobile.reserve_input("phone-a", &format!("key-{claims}"));
        }
        assert!(claims > 1);
        assert_ne!(name(), first, "an id was let go");
        // Another phone's memory is its own, and a process begins another.
        assert_eq!(mobile.input_memory("phone-b"), Some(first.clone()));
        let restarted = mobile_with(root.path(), &gate);
        assert_ne!(restarted.input_memory("phone-b"), Some(first));
    }

    fn pane() -> AgentKey {
        AgentKey {
            device_id: "test-node".to_owned(),
            pane_id: "w1:p1".to_owned(),
        }
    }

    use super::super::test_mobile as mobile_with;

    fn input_message(request_id: &str, body: Value) -> Value {
        let mut message = json!({
            "type": "input", "request_id": request_id, "device_id": "test-node", "pane_id": "w1:p1",
        });
        message
            .as_object_mut()
            .unwrap()
            .extend(body.as_object().unwrap().clone());
        message
    }

    fn reason(answer: &Value) -> Option<&str> {
        answer["reason"].as_str()
    }

    use hide_node_link::terminal::{
        GridSize, InputPermitError, InputPermitReply, KeyTarget, TerminalControl, TerminalNode,
        TerminalRoutes,
    };
    struct Pending(tokio::sync::mpsc::UnboundedSender<InputPermitReply>);
    impl TerminalNode for Pending {
        fn input_permit(&self, pane: &str, _: usize, reply: InputPermitReply) {
            assert_eq!(pane, "w1:p1");
            assert!(self.0.send(reply).is_ok());
        }
        fn control(&self, _: TerminalControl) {}
        fn type_into(&self, _: KeyTarget, _: hide_node_link::terminal::ScreenInput, _: u64) {
            panic!("no raw phone keys");
        }
        fn view(&self, _: &str, _: GridSize, _: bool) {
            panic!("no phone attach");
        }
        fn redraw(&self, _: &str) {
            panic!("no phone redraw");
        }
    }

    /// A phone whose first frame says it confirms what it reads (`acks`) is
    /// never handed more relay envelopes than `pace::WINDOW` past what it
    /// confirmed, however large the first lists are; its count lets the rest
    /// go in order, and a list that changed while it waited arrives once, as
    /// its newest value. An older phone is told nothing of it and is handed
    /// everything at once, as before.
    #[tokio::test]
    async fn a_phone_is_handed_no_more_than_the_window_past_what_it_read() {
        use super::super::relay::Output;
        use hide_relay_protocol::noise::{NoiseKeypair, Session};
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        // A list of several relay envelopes: the agents frame of a computer
        // that names many devices, about 150 KB.
        let devices: Vec<Value> = (0..400)
            .map(|n| json!({"target_id": format!("device-{n}-{}", "d".repeat(150)), "state": "disconnected"}))
            .collect();
        let listed = super::super::projection::project(
            &json!({"navigator": {"agents": []}, "status": {"remote": devices}}),
            "test-node",
        );
        mobile.projection.send_replace(Arc::new(listed));
        let code = {
            let mut inner = mobile.lock();
            inner.phones.new_code(super::super::now_ms());
            inner.phones.code().unwrap().0.to_owned()
        };
        let (_, credential) = mobile.pair(&code, "Phone").unwrap();
        let connect = |id: u32, acks: bool| {
            let key = NoiseKeypair::generate().unwrap();
            let mut responder = Session::responder(&key, id).unwrap();
            let mut phone = Session::initiator(&key.public_key(), id).unwrap();
            responder
                .read_handshake(&phone.write_handshake().unwrap())
                .unwrap();
            phone
                .read_handshake(&responder.write_handshake().unwrap())
                .unwrap();
            let (incoming, rx) = mpsc::channel(8);
            let (tx, outgoing) = mpsc::channel(32);
            let socket = Socket::new(responder, rx, tx, id, Road::Relay);
            let mut first = json!({"client_kind": "phone", "token": credential});
            if acks {
                first["acks"] = json!(true);
            }
            let task = tokio::spawn(serve_socket(
                socket,
                first,
                Arc::clone(&mobile),
                u64::from(id),
                String::new(),
            ));
            (task, incoming, outgoing, phone)
        };
        /// What the phone read: each message's type and the envelopes it came in.
        struct Read {
            phone: Session,
            outgoing: mpsc::Receiver<Output>,
            envelopes: usize,
            messages: Vec<(Value, usize)>,
        }
        impl Read {
            /// The next message, or none once nothing more is handed over.
            async fn next(&mut self, wait: Duration) -> Option<Value> {
                loop {
                    let Ok(handed) = tokio::time::timeout(wait, self.outgoing.recv()).await else {
                        return None;
                    };
                    let Some(Output::Frame { bytes, .. }) = handed else {
                        panic!("the connection ended");
                    };
                    self.envelopes += 1;
                    if let Some(plain) = self.phone.recv_message(&bytes, 0).unwrap() {
                        let frame: Value = serde_json::from_slice(&plain).unwrap();
                        self.messages.push((frame.clone(), self.envelopes));
                        self.envelopes = 0;
                        return Some(frame);
                    }
                }
            }
            fn types(&self) -> Vec<&str> {
                self.messages
                    .iter()
                    .map(|(frame, _)| frame["type"].as_str().unwrap())
                    .collect()
            }
        }
        async fn ack(incoming: &mpsc::Sender<Vec<u8>>, phone: &mut Session, received: usize) {
            let ack = json!({"type": "ack", "received": received}).to_string();
            for frame in phone.send_message(ack.as_bytes()).unwrap() {
                incoming.send(frame).await.unwrap();
            }
        }

        let (task, incoming, outgoing, phone) = connect(1, true);
        let mut read = Read {
            phone,
            outgoing,
            envelopes: 0,
            messages: Vec::new(),
        };
        // Everything hided hands over before the phone confirms anything: a
        // window's worth, and the first lists are not all in it.
        while read.next(Duration::from_millis(500)).await.is_some() {}
        let handed: usize = read.messages.iter().map(|(_, envelopes)| envelopes).sum();
        assert!(
            handed + read.envelopes <= pace::WINDOW,
            "{handed} envelopes and {} of a message handed before any ack: {:?}",
            read.envelopes,
            read.types()
        );
        assert_eq!(read.messages[0].0["acks"], true, "{:?}", read.messages[0].0);
        assert!(
            read.messages.iter().any(|(_, envelopes)| *envelopes > 1),
            "a list of several envelopes went: {:?}",
            read.types()
        );
        assert!(!read.types().contains(&"notices"), "{:?}", read.types());
        // A list it is sent changes over and over while it waits.
        for turn in 0..20 {
            let mode = if turn % 2 == 1 {
                "always"
            } else {
                "app_closed"
            };
            let change =
                json!({"schema_version": 2, "kind": "mobile_push_mode", "payload": {"mode": mode}});
            mobile.handle_event(0, &change).unwrap();
        }
        // It reads now, confirming each message as it goes.
        ack(&incoming, &mut read.phone, read.messages.len()).await;
        let mut modes = Vec::new();
        while modes.last() != Some(&"always".to_owned()) {
            let frame = read
                .next(Duration::from_secs(20))
                .await
                .unwrap_or_else(|| panic!("nothing more after {:?}", read.types()));
            if frame["type"] == "meta" {
                modes.push(frame["push_mode"].as_str().unwrap().to_owned());
            }
            ack(&incoming, &mut read.phone, read.messages.len()).await;
        }
        assert_eq!(
            read.types(),
            [
                "hello",
                "meta",
                "agents",
                "missions",
                "prs",
                "automations",
                "bots",
                "bot_turns",
                "notices",
                "meta"
            ],
        );
        assert_eq!(read.messages[1].0["push_mode"], "app_closed");
        task.abort();

        // A phone of an older bundle says nothing of acks: it is told nothing
        // of them and handed the first lists at once.
        let (task, _incoming, outgoing, phone) = connect(2, false);
        let mut older = Read {
            phone,
            outgoing,
            envelopes: 0,
            messages: Vec::new(),
        };
        while !older.types().contains(&"notices") {
            older
                .next(Duration::from_secs(20))
                .await
                .unwrap_or_else(|| panic!("an older phone waited after {:?}", older.types()));
        }
        assert!(older.messages[0].0.get("acks").is_none());
        task.abort();
    }

    #[tokio::test]
    async fn a_relay_connection_lost_during_input_does_not_leave_the_retry_in_flight() {
        use hide_relay_protocol::noise::{NoiseKeypair, Session};
        async fn connect(
            mobile: Arc<Mobile>,
            credential: &str,
            id: u32,
        ) -> (
            tokio::task::JoinHandle<()>,
            mpsc::Sender<Vec<u8>>,
            mpsc::Receiver<super::super::relay::Output>,
            Session,
        ) {
            let key = NoiseKeypair::generate().unwrap();
            let mut responder = Session::responder(&key, id).unwrap();
            let mut initiator = Session::initiator(&key.public_key(), id).unwrap();
            responder
                .read_handshake(&initiator.write_handshake().unwrap())
                .unwrap();
            initiator
                .read_handshake(&responder.write_handshake().unwrap())
                .unwrap();
            let (incoming, rx) = mpsc::channel(8);
            let (tx, outgoing) = mpsc::channel(32);
            let socket = Socket::new(responder, rx, tx, id, Road::Relay);
            let auth = json!({"client_kind":"phone", "token":credential});
            let task = tokio::spawn(serve_socket(
                socket,
                auth,
                mobile,
                u64::from(id),
                String::new(),
            ));
            (task, incoming, outgoing, initiator)
        }
        async fn send(tx: &mpsc::Sender<Vec<u8>>, session: &mut Session, input: &Value) {
            for frame in session.send_message(input.to_string().as_bytes()).unwrap() {
                tx.send(frame).await.unwrap();
            }
        }
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let (asked, mut pending) = tokio::sync::mpsc::unbounded_channel();
        mobile
            .config
            .core
            .terminals
            .install_device("mini", Arc::new(Pending(asked)));
        let listed = super::super::projection::project(
            &json!({
                "navigator":{"agents":[]}, "status":{"remote":[{"target_id":"mini","state":"connected","session":{
                    "agents":[{"pane_id":"remote:mini:pane:w1:p1","group":"seen","mark":"quiet","identity_label":"Review","agent_kind":"pi","status_code":"idle","demand":"none"}]
                }}]}
            }),
            "test-node",
        );
        mobile.projection.send_replace(Arc::new(listed));
        let code = {
            let mut inner = mobile.lock();
            inner.phones.new_code(super::super::now_ms());
            inner.phones.code().unwrap().0.to_owned()
        };
        let (_, credential) = mobile.pair(&code, "Phone").unwrap();
        let input = json!({"type":"input","request_id":"same-intent","device_id":"mini","pane_id":"remote:mini:pane:w1:p1","text":"yes"});
        let (first, tx, _rx, mut phone) = connect(Arc::clone(&mobile), &credential, 1).await;
        send(&tx, &mut phone, &input).await;
        let permission = tokio::time::timeout(Duration::from_secs(20), pending.recv())
            .await
            .unwrap()
            .unwrap();
        // This is the cancellation the relay owner performs on link loss.
        first.abort();
        assert!(first.await.unwrap_err().is_cancelled());
        drop(tx);
        permission(Err(InputPermitError::Discarded));
        let (second, tx, mut rx, mut phone) = connect(Arc::clone(&mobile), &credential, 2).await;
        send(&tx, &mut phone, &input).await;
        let mut retried_writes = 0;
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                tokio::select! {
                    permission = pending.recv() => {
                        retried_writes += 1;
                        permission.unwrap()(Err(InputPermitError::Discarded));
                    }
                    frame = rx.recv() => {
                        let Some(super::super::relay::Output::Frame { bytes, .. }) = frame else { panic!("relay phone closed"); };
                        if let Some(plain) = phone.recv_message(&bytes, 0).unwrap() {
                            let answer: Value = serde_json::from_slice(&plain).unwrap();
                            if answer["type"] != "input_result" { continue; }
                            if answer["reason"] == "in_flight" { send(&tx, &mut phone, &input).await; continue; }
                            assert_eq!(answer["reason"], "input_refused");
                            break;
                        }
                    }
                }
            }
        }).await.expect("the retry receives the settled refusal, not permanent in_flight");
        assert_eq!(retried_writes, 1);
        second.abort();
        let _ = second.await;
        mobile.shutdown().await;
    }

    fn terminal_key() -> AgentKey {
        AgentKey {
            device_id: "test-node".into(),
            pane_id: "w1:p1".into(),
        }
    }

    /// Colorful rows: every line carries escape sequences, which JSON writes
    /// as six bytes each, so the frame outgrows the text's own length.
    fn colored_lines(count: usize) -> String {
        (0..count)
            .map(|line| {
                format!(
                    "\x1b[38;5;{}m{line:04} {}\x1b[0m\r\n",
                    line % 200,
                    "\x1b[1m█\x1b[0m".repeat(15)
                )
            })
            .collect()
    }

    #[test]
    fn a_rows_frame_past_the_relay_message_keeps_the_newest_lines_and_offers_no_more() {
        let text = colored_lines(1000);
        assert!(text.len() < FRAME_LIMIT, "the raw text alone fits");
        assert!(
            serde_json::to_string(&text).unwrap().len() > FRAME_LIMIT,
            "its JSON does not"
        );
        let frame = rows_frame(&terminal_key(), &text, true, 600, false);
        let bytes = frame.to_string().len();
        assert!(
            bytes <= hide_relay_protocol::noise::MAX_MESSAGE,
            "{bytes} bytes"
        );
        let sent = frame["text"].as_str().unwrap();
        assert!(sent.contains("0999 "), "the newest line was dropped");
        assert!(!sent.contains("0000 "), "the oldest line was kept");
        assert!(
            text.ends_with(sent),
            "the lines kept are not the newest, whole"
        );
        assert!(sent.is_empty() || text[..text.len() - sent.len()].ends_with('\n'));
        assert_eq!(
            frame["more"], false,
            "a phone told there is more asks into the same budget"
        );
        assert_eq!(frame["lines"], 600);
        // Within the budget nothing is cut, and older rows stay offered
        // until the cap.
        let small = colored_lines(100);
        let frame = rows_frame(&terminal_key(), &small, true, 200, false);
        assert!(frame.get("alternate_screen").is_none());
        assert_eq!(
            rows_frame(&terminal_key(), &small, false, 200, true)["alternate_screen"],
            true
        );
        assert_eq!(
            (frame["text"].as_str().unwrap(), &frame["more"]),
            (small.as_str(), &json!(true))
        );
        assert_eq!(
            rows_frame(&terminal_key(), &small, true, pane::MAX_LINES, false)["more"],
            false
        );
        assert_eq!(
            rows_frame(&terminal_key(), &small, false, 200, false)["more"],
            false
        );
    }

    #[test]
    fn a_newest_line_longer_than_the_frame_keeps_its_newest_part_in_its_color() {
        // A minified file is one line once soft wraps are joined.
        let line = format!("{}END", "\x1b[0m\x1b[32mx".repeat(40_000));
        let frame = rows_frame(
            &terminal_key(),
            &format!("older\r\n{line}"),
            true,
            200,
            false,
        );
        assert!(frame.to_string().len() <= FRAME_LIMIT);
        let sent = frame["text"].as_str().unwrap();
        assert!(sent.ends_with("xEND"), "the newest characters were dropped");
        assert!(!sent.contains("older"));
        assert!(sent.len() > FRAME_LIMIT / 8, "{} bytes kept", sent.len());
        // It starts with a whole sequence, the green the first `x` was drawn
        // in, never with what is left of one.
        assert!(
            sent.starts_with("\x1b[32mx") || sent.starts_with("\x1b[0m\x1b[32mx"),
            "{:?}",
            &sent[..12]
        );
        assert_eq!(frame["more"], false);
    }

    /// A line that would fit the whole frame is never cut to fill what the
    /// newer lines left: it goes whole.
    #[test]
    fn an_older_line_that_does_not_fit_what_is_left_goes_whole() {
        let newer = "n".repeat(FRAME_LIMIT / 2);
        let older = format!("OLD{}", "o".repeat(FRAME_LIMIT / 2));
        let frame = rows_frame(
            &terminal_key(),
            &format!("{older}\r\n{newer}"),
            false,
            200,
            false,
        );
        assert_eq!(frame["text"], newer);
        assert_eq!(frame["more"], false);
    }

    /// A holder that cut its read to its bound (a line longer than a MiB
    /// above a short newest one) answers what its cut keeps; the phone is
    /// told there is nothing more above, however many rows it asked for,
    /// and the newest line is there.
    #[test]
    fn a_read_the_holder_cut_offers_no_more_rows() {
        let old = "\x1b[0m\x1b[38;2;255;0;0mx\x1b[0m\x1b[38;2;0;0;255my".repeat(40_000);
        let read = format!("{old}\r\n\x1b[0mEND");
        assert!(read.len() > MAX_READ_BYTES);
        let (held, cut) = styled::newest_bytes(&read, MAX_READ_BYTES, &str::len);
        assert!(cut && held.len() >= HOLDER_CUT_KEEPS);
        for asked in [200, 400, 600] {
            let frame = rows_frame(&terminal_key(), &held, true, asked, false);
            let sent = frame["text"].as_str().unwrap();
            assert!(sent.ends_with("\r\n\x1b[0mEND"), "{asked}");
            assert_eq!(
                frame["more"], false,
                "{asked}: the phone would ask again for the same rows"
            );
        }
        // A read the holder did not cut, with rows above it, still offers
        // them.
        let frame = rows_frame(&terminal_key(), "\x1b[0mEND", true, 200, false);
        assert_eq!(frame["more"], true);
    }

    /// mission-126: a phone that reads `notice_state` is sent this computer's
    /// set before any list, so the app can tell a computer that sends a set
    /// from one that sends none by the time a list comes; a phone that does
    /// not read it gets no such frame.
    #[tokio::test]
    async fn a_phone_reading_notice_state_gets_the_set_before_any_list() {
        use hide_relay_protocol::noise::{NoiseKeypair, Session};
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let mut credentials = Vec::new();
        for reads in [true, false] {
            let code = {
                let mut inner = mobile.lock();
                inner.phones.new_code(super::super::now_ms());
                inner.phones.code().unwrap().0.to_owned()
            };
            let (record, credential) = mobile.pair(&code, "Phone").unwrap();
            let registration = serde_json::from_value(json!({
                "token": "ab".repeat(32), "environment": "sandbox", "p256dh": "key", "auth": "secret",
            }))
            .unwrap();
            assert!(mobile.lock().phones.set_registration(
                &record.id,
                super::super::phones::Way::Apns(registration),
                super::super::store::Opens {
                    own: reads,
                    list: reads,
                    notice_state: reads
                },
            ));
            credentials.push((reads, credential));
        }
        for (id, (reads, credential)) in (1u32..).zip(credentials) {
            let key = NoiseKeypair::generate().unwrap();
            let mut responder = Session::responder(&key, id).unwrap();
            let mut phone = Session::initiator(&key.public_key(), id).unwrap();
            responder
                .read_handshake(&phone.write_handshake().unwrap())
                .unwrap();
            phone
                .read_handshake(&responder.write_handshake().unwrap())
                .unwrap();
            let (incoming, rx) = mpsc::channel(8);
            let (tx, mut outgoing) = mpsc::channel(32);
            let socket = Socket::new(responder, rx, tx, id, Road::Relay);
            let auth = json!({"client_kind": "phone", "token": credential});
            let task = tokio::spawn(serve_socket(
                socket,
                auth,
                Arc::clone(&mobile),
                u64::from(id),
                String::new(),
            ));
            let mut kinds = Vec::new();
            tokio::time::timeout(Duration::from_secs(20), async {
                while kinds.last().map(String::as_str) != Some("bots") {
                    let Some(super::super::relay::Output::Frame { bytes, .. }) =
                        outgoing.recv().await
                    else {
                        panic!("the relay connection closed");
                    };
                    if let Some(plain) = phone.recv_message(&bytes, 0).unwrap() {
                        let frame: Value = serde_json::from_slice(&plain).unwrap();
                        kinds.push(frame["type"].as_str().unwrap().to_owned());
                    }
                }
            })
            .await
            .unwrap();
            task.abort();
            drop(incoming);
            let at = |kind: &str| kinds.iter().position(|seen| seen == kind);
            if reads {
                assert!(
                    at("notice_state").unwrap() < at("agents").unwrap(),
                    "{kinds:?}"
                );
            } else {
                assert_eq!(at("notice_state"), None, "{kinds:?}");
            }
        }
    }

    /// A frame past the relay's message is never handed to the relay, which
    /// would close the session; the request it answers gets the failure its
    /// kind has, and the connection carries the next frame.
    #[tokio::test]
    async fn a_frame_past_the_limit_is_answered_by_its_failure_and_the_connection_stays() {
        use hide_relay_protocol::noise::{NoiseKeypair, Session};
        let key = NoiseKeypair::generate().unwrap();
        let mut responder = Session::responder(&key, 1).unwrap();
        let mut phone = Session::initiator(&key.public_key(), 1).unwrap();
        responder
            .read_handshake(&phone.write_handshake().unwrap())
            .unwrap();
        phone
            .read_handshake(&responder.write_handshake().unwrap())
            .unwrap();
        let (_incoming, rx) = mpsc::channel(8);
        let (tx, mut outgoing) = mpsc::channel(32);
        let mut socket = Socket::new(responder, rx, tx, 1, Road::Relay);
        let mut received = async || loop {
            let Some(super::super::relay::Output::Frame { bytes, .. }) = outgoing.recv().await
            else {
                panic!("the relay connection closed");
            };
            if let Some(plain) = phone.recv_message(&bytes, 0).unwrap() {
                break serde_json::from_slice::<Value>(&plain).unwrap();
            }
        };
        let huge = "x".repeat(FRAME_LIMIT);
        let changes = json!({
            "type": "look_changes", "request_id": "r-1", "view_id": "v-1",
            "files": [{"path": huge}], "count": 1, "added": 0, "removed": 0,
        });
        assert!(send_frame(&mut socket, &changes, "phone-a").await);
        assert_eq!(
            received().await,
            json!({"type": "look_result", "request_id": "r-1", "view_id": "v-1", "state": "too_large"})
        );
        let rows = json!({"type": "rows", "device_id": "test-node", "pane_id": "w1:p1", "state": "ok", "text": huge});
        assert!(send_frame(&mut socket, &rows, "phone-a").await);
        assert_eq!(
            received().await,
            json!({"type": "rows", "device_id": "test-node", "pane_id": "w1:p1", "state": "unavailable"})
        );
        // A kind with no failure to give is only logged.
        let catalog = json!({"type": "start_catalog", "targets": [huge]});
        assert!(send_frame(&mut socket, &catalog, "phone-a").await);
        assert!(send_frame(&mut socket, &json!({"type": "pong", "id": 7}), "phone-a").await);
        assert_eq!(received().await, json!({"type": "pong", "id": 7}));
    }

    /// B21: a page whose screen cannot be taken (no desktop window here, no
    /// such checkout) is a refusal with its reason, which `take` logs, and
    /// never a picture or a hang; the phone is answered with the address.
    #[tokio::test]
    async fn a_page_with_no_desktop_window_cannot_be_shot() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let view = hide_core::LookView {
            device_id: "test-node".to_owned(),
            checkout_path: "/repo".to_owned(),
            display_id: "browser-1".to_owned(),
            kind: hide_core::DisplayKind::Browser,
            label: "landing".to_owned(),
            path: String::new(),
            url: Some("http://localhost:5173/".to_owned()),
            committed: None,
            output: None,
            external: None,
            unseen: true,
            at_unix_ms: 1,
            opened_at_unix_ms: None,
        };
        let reason = super::super::page_shot::take(&mobile, &view, super::super::looks::IMAGE_CAP)
            .await
            .err()
            .expect("no window, no picture");
        // The phone says why: no desktop app is open to draw the page.
        assert_eq!(reason, "no_window");
    }

    #[tokio::test]
    async fn refused_permissions_allow_retry_and_waiting_permissions_do_not_block_sleep() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let (asked, mut pending) = tokio::sync::mpsc::unbounded_channel();
        mobile
            .config
            .core
            .terminals
            .install_device("mini", Arc::new(Pending(asked)));
        for attempt in 0..3 {
            let writer = Arc::clone(&mobile);
            let task = tokio::spawn(async move {
                let listed = super::super::projection::project(
                    &json!({
                        "navigator": {"agents": []},
                        "status": {"remote": [{"target_id": "mini", "state": "connected", "session": {
                            "agents": [{"pane_id": "remote:mini:pane:w1:p1", "group": "seen", "mark": "quiet", "identity_label": "Review", "agent_kind": "pi", "status_code": "idle", "demand": "none"}]
                        }}]}
                    }),
                    "test-node",
                );
                input(&writer, 0, "phone-a", &json!({"type": "input", "request_id": "retry", "device_id": "mini", "pane_id": "remote:mini:pane:w1:p1", "text": "yes"}), &listed, None).await
            });
            let permission = tokio::time::timeout(Duration::from_secs(5), pending.recv())
                .await
                .unwrap()
                .unwrap();
            if attempt == 2 {
                gate.close("remote:mini:pane:w1:p1");
                assert_eq!(
                    gate.wait_drained("remote:mini:pane:w1:p1", Duration::ZERO),
                    hide_core::input_gate::Drain::Drained
                );
                permission(Ok(()));
            } else {
                permission(Err(InputPermitError::Discarded));
            }
            let answer = task.await.unwrap();
            assert_eq!(
                reason(&answer),
                Some(if attempt == 2 {
                    "asleep"
                } else {
                    "input_refused"
                })
            );
        }
    }

    /// A reply meant for the agent must never reach the shell under it. The
    /// refusal is the core's gate at the write, not the phone's list, which
    /// is a moment behind: every projection here still says the agent is
    /// awake. The engine here holds no pane, so an input that gets as far as
    /// writing answers `gone`; `asleep` is the refusal before that.
    #[tokio::test]
    async fn input_to_a_pane_whose_agent_is_ending_asleep_or_waking_is_refused_at_the_write() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let listed_awake = sleeping_projection(None);

        // The agent is awake: the write is attempted.
        let answer = input(
            &mobile,
            0,
            "phone-a",
            &input_message("awake", json!({"text": "yes"})),
            &listed_awake,
            None,
        )
        .await;
        assert_eq!(reason(&answer), Some("gone"));

        // Its pane closes (the end begins) after the phone listed it awake.
        gate.close("w1:p1");
        for (id, body) in [
            ("reply", json!({"text": "echo R11-PHONE-SHELL"})),
            ("key", json!({"key": "enter"})),
        ] {
            let answer = input(
                &mobile,
                0,
                "phone-a",
                &input_message(id, body),
                &listed_awake,
                None,
            )
            .await;
            assert_eq!(answer["ok"], false, "{id}");
            assert_eq!(reason(&answer), Some("asleep"), "{id}");
            assert!(
                matches!(mobile.reserve_input("phone-a", id), Reservation::Write),
                "a refused input claims nothing, so the phone may send it once the agent is back"
            );
        }

        // The agent is back: the same input reaches the write step again.
        gate.set_closed(&std::collections::HashSet::new());
        let answer = input(
            &mobile,
            0,
            "phone-a",
            &input_message("back", json!({"text": "yes"})),
            &listed_awake,
            None,
        )
        .await;
        assert_eq!(reason(&answer), Some("gone"));
    }

    /// A reply that landed before the agent slept is answered from its claim
    /// when the phone repeats it after a lost answer: the sleep must not turn
    /// the recorded success, or the recorded doubt, into a refusal that
    /// invites a second manual send.
    #[tokio::test]
    async fn a_repeated_request_keeps_its_recorded_answer_across_a_sleep() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let listed = sleeping_projection(None);
        for (id, state) in [
            ("written", InputState::Written),
            ("uncertain", InputState::Uncertain),
        ] {
            assert!(matches!(
                mobile.reserve_input("phone-a", id),
                Reservation::Write
            ));
            mobile.settle_input("phone-a", id, Some(state));
        }
        gate.close("w1:p1");
        let written = input(
            &mobile,
            0,
            "phone-a",
            &input_message("written", json!({"text": "yes"})),
            &listed,
            None,
        )
        .await;
        assert_eq!(
            (written["ok"].as_bool(), reason(&written)),
            (Some(true), None)
        );
        let uncertain = input(
            &mobile,
            0,
            "phone-a",
            &input_message("uncertain", json!({"text": "yes"})),
            &listed,
            None,
        )
        .await;
        assert_eq!(
            (uncertain["ok"].as_bool(), reason(&uncertain)),
            (Some(false), Some("uncertain"))
        );
        // Only a new request is refused.
        let fresh = input(
            &mobile,
            0,
            "phone-a",
            &input_message("fresh", json!({"text": "yes"})),
            &listed,
            None,
        )
        .await;
        assert_eq!(reason(&fresh), Some("asleep"));
    }

    #[test]
    fn a_phone_wakes_only_a_sleeping_or_failed_pane_and_may_ask_for_a_new_session() {
        let message = |extra: Value| {
            let mut message = json!({
                "type": "wake_agent", "request_id": "request-1", "device_id": "test-node", "pane_id": "w1:p1",
            });
            message
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            message
        };
        let event = |action: Option<Wake>| match action {
            Some(Wake::Dispatch(bytes)) => Some(serde_json::from_slice::<Value>(&bytes).unwrap()),
            _ => None,
        };
        let sleeping = sleeping_projection(Some("sleeping"));
        let resume = event(wake_action(&message(json!({})), &sleeping, &pane())).expect("a wake");
        assert_eq!(resume["kind"], "agent_wake");
        assert_eq!(
            resume["payload"],
            json!({"pane_id": "w1:p1", "fresh": false})
        );

        let failed = sleeping_projection(Some("failed"));
        let fresh = event(wake_action(
            &message(json!({"fresh": true})),
            &failed,
            &pane(),
        ))
        .expect("a new session");
        assert_eq!(fresh["payload"], json!({"pane_id": "w1:p1", "fresh": true}));
        assert_eq!(
            wake_action(&message(json!({"fresh": "yes"})), &failed, &pane()),
            None
        );

        // A wake already running starts nothing; an awake pane has nothing to wake.
        let waking = sleeping_projection(Some("waking"));
        assert_eq!(
            wake_action(&message(json!({})), &waking, &pane()),
            Some(Wake::Running)
        );
        assert_eq!(
            wake_action(&message(json!({})), &sleeping_projection(None), &pane()),
            None
        );

        // The phone names a pane the list holds and nothing else.
        let other = AgentKey {
            device_id: "test-node".to_owned(),
            pane_id: "w1:p9".to_owned(),
        };
        assert_eq!(wake_action(&message(json!({})), &sleeping, &other), None);
        assert_eq!(
            wake_action(&message(json!({"cwd": "/"})), &sleeping, &pane()),
            None
        );
    }

    #[tokio::test]
    async fn slow_work_runs_beside_the_loop_one_piece_at_a_time_and_answers_as_a_frame() {
        let (frames, mut received) = mpsc::channel::<Value>(8);
        let mut slot = None;
        let busy = json!({"busy": true});
        // Work that finishes only when the test lets it, so nothing here depends on a clock.
        let gated = |answer: &'static str| {
            let (release, wait) = tokio::sync::oneshot::channel::<()>();
            (release, async move {
                let _ = wait.await;
                json!({"answer": answer})
            })
        };
        let (release_first, first) = gated("first");
        // The caller gets control back at once, with nothing to send yet.
        assert_eq!(
            spawn_beside_loop(&mut slot, &frames, busy.clone(), first),
            None
        );
        assert!(received.try_recv().is_err(), "the work is still running");
        // A second piece while the first waits is refused, not queued.
        let (_unused, second) = gated("second");
        assert_eq!(
            spawn_beside_loop(&mut slot, &frames, busy.clone(), second),
            Some(busy.clone())
        );
        release_first.send(()).unwrap();
        assert_eq!(received.recv().await, Some(json!({"answer": "first"})));
        // Once it answered, the slot takes the next one.
        slot.take().unwrap().await.unwrap();
        let (release_third, third) = gated("third");
        assert_eq!(spawn_beside_loop(&mut slot, &frames, busy, third), None);
        release_third.send(()).unwrap();
        assert_eq!(received.recv().await, Some(json!({"answer": "third"})));
    }

    #[test]
    fn a_ping_is_answered_with_its_number_only_while_the_phone_is_let_in() {
        let ping = json!({"type": "ping", "id": 7});
        assert_eq!(
            liveness(&ping, Ok(()), "phone"),
            Some(json!({"type": "pong", "id": 7}))
        );
        for reason in ["revoked", "mobile_off"] {
            assert_eq!(
                liveness(&ping, Err(reason), "phone"),
                Some(json!({"type": "refused", "reason": reason}))
            );
        }
        for bad in [
            json!({"type": "ping"}),
            json!({"type": "ping", "id": "7"}),
            json!({"type": "ping", "id": -1}),
        ] {
            assert_eq!(liveness(&bad, Ok(()), "phone"), None, "{bad}");
        }
    }

    #[test]
    fn the_agents_frame_carries_the_interface_language_and_color_theme() {
        let mut projection = Projection::default();
        assert_eq!(
            agents_frame(&projection),
            (
                json!({"type": "agents", "groups": [], "omitted": 0, "devices": [], "interface_language": null, "color_theme": null, "agent_copies": []}),
                0
            )
        );
        projection.interface_language = Some("ko".to_owned());
        let (frame, _) = agents_frame(&projection);
        assert_eq!(frame["interface_language"], "ko");
        assert_eq!(frame["type"], "agents");
        projection.color_theme = Some("neutral".to_owned());
        assert_eq!(agents_frame(&projection).0["color_theme"], "neutral");
        projection.agent_copies = vec![hide_core::CopiedDefinitionSnapshot {
            id: "gjc".to_owned(),
            name: "GJC".to_owned(),
            based_on: "codex".to_owned(),
            start: hide_agent_adapter::definition::CopyStart::NoFolder,
        }];
        assert_eq!(
            agents_frame(&projection).0["agent_copies"],
            json!([{"id": "gjc", "name": "GJC", "based_on": "codex", "start": "no_folder"}])
        );
    }

    /// The list frame is the tree the core decided: a group's rows are tagged
    /// by kind, a parent carries its children, and the devices ride beside.
    #[test]
    fn the_agents_frame_carries_the_tree_and_the_devices() {
        let agent = |pane: &str, extra: Value| {
            let mut row = json!({
                "pane_id": pane, "group": "working", "mark": "going", "identity_label": pane,
                "agent_kind": "claude", "status_code": "idle", "demand": "none",
                "last_activity": "1790000000000", "state": {"tree_rank": 2},
            });
            for (key, value) in extra.as_object().unwrap() {
                row[key] = value.clone();
            }
            row
        };
        let projection = super::super::projection::project(
            &json!({"navigator": {"agents": [
                agent("p", json!({"lineage_child_pane_ids": ["c"]})),
                agent("c", json!({"delegated": true, "lineage_parent_pane_id": "p"})),
            ], "devices": [{"id": "test-node", "agent_scope": {"tasks": {"cards": [
                {"root": "p", "state": "working", "group": "working", "members": ["p", "c"], "checkouts": [], "recency": "1790000000000"},
            ]}}}]}}),
            "test-node",
        );
        let (frame, _) = agents_frame(&projection);
        let row = &frame["groups"][0]["rows"][0];
        assert_eq!(
            (row["kind"].as_str(), row["pane_id"].as_str()),
            (Some("agent"), Some("p"))
        );
        assert_eq!(row["children"][0]["pane_id"], "c");
        assert_eq!(frame["groups"][0]["count"], 1);
        assert_eq!(
            frame["devices"],
            json!([{"device_id": "test-node", "label": null, "local": true, "connected": true, "needs_you": 0, "working": 1}])
        );
    }

    /// One mission waiting on a decision, as the projection lists it.
    fn deciding() -> PhoneMissions {
        let rest = json!({
            "navigator": {"agents": []},
            "missions": {"items": [{
                "id": "mission-1", "title": "Ship it", "device_id": "test-node", "status": "running",
                "decision": "Merge now?",
                "question": {"key": 4, "options": ["merge", "wait"], "recommend": 1, "asked_at_unix_ms": 1},
                "conductor": {"pane_id": "w1:p1", "name": "Conductor", "agent_kind": "claude", "present": true, "takes_answers": true},
                "nodes": [], "created_at_unix_ms": 1,
            }]},
        });
        PhoneMissions::project(
            &rest,
            "test-node",
            &super::super::projection::project(&rest, "test-node"),
        )
    }

    /// mission-144 D4, D6: a phone's choice on the safety net's card is the
    /// desktop card's one `mission_attention` event, for a choice the card
    /// or its row lists; a choice it does not list, as from a core before
    /// the choices, a row it does not hold, and a mission with no card are
    /// refused before the core.
    #[test]
    fn a_phones_safety_net_choice_is_the_cards_one_event_and_only_one_it_lists() {
        let with = |net: Value| {
            let rest = json!({
                "navigator": {"agents": []},
                "missions": {"items": [{
                    "id": "mission-1", "title": "Ship it", "device_id": "test-node", "status": "running",
                    "conductor": {"pane_id": "w1:p1", "name": "Conductor", "agent_kind": "claude", "present": true, "takes_answers": true},
                    "safety_net": net, "nodes": [], "created_at_unix_ms": 1,
                }]},
            });
            PhoneMissions::project(
                &rest,
                "test-node",
                &super::super::projection::project(&rest, "test-node"),
            )
        };
        let card = with(
            json!({"conductor_present": true, "since_unix_ms": 50, "choices": ["hand_back"],
            "nodes": [{"key": "screen", "title": "Screen", "reason": "warning_stopped", "pr": null,
                "since_unix_ms": 40, "choices": ["resume", "drop"]}]}),
        );
        let ask = |missions: &PhoneMissions, body: Value| {
            let mut message =
                json!({"type": "settle_mission_net", "request_id": "r", "mission": "mission-1"});
            message
                .as_object_mut()
                .unwrap()
                .extend(body.as_object().unwrap().clone());
            mission_net_event(&message, missions)
                .map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap())
        };
        let back = ask(&card, json!({"action": "hand_back", "since_unix_ms": 50})).unwrap();
        assert_eq!(back["kind"], "mission_attention");
        assert_eq!(
            back["payload"],
            json!({"mission": "mission-1", "node": "", "action": "hand_back", "since_unix_ms": 50})
        );
        let drop = ask(
            &card,
            json!({"node": "screen", "action": "drop", "since_unix_ms": 40}),
        )
        .unwrap();
        assert_eq!(drop["payload"]["node"], "screen");
        for refused in [
            json!({"action": "resume", "since_unix_ms": 50}),
            json!({"node": "screen", "action": "hand_back", "since_unix_ms": 40}),
            json!({"node": "other", "action": "drop", "since_unix_ms": 40}),
            json!({"node": "screen", "action": "drop"}),
        ] {
            assert_eq!(
                ask(&card, refused.clone()).unwrap_err(),
                "invalid_request",
                "{refused}"
            );
        }
        let older = with(json!({"conductor_present": true, "since_unix_ms": 50,
            "nodes": [{"key": "screen", "title": "Screen", "reason": "warning_stopped", "pr": null, "since_unix_ms": 40}]}));
        assert_eq!(
            ask(&older, json!({"action": "hand_back", "since_unix_ms": 50})).unwrap_err(),
            "invalid_request"
        );
        assert_eq!(
            ask(
                &deciding(),
                json!({"action": "hand_back", "since_unix_ms": 50})
            )
            .unwrap_err(),
            "gone"
        );
    }

    fn mission_message(request_id: &str, body: Value) -> Value {
        let mut message = json!({
            "type": "answer_mission", "request_id": request_id, "mission": "mission-1", "key": 4,
        });
        message
            .as_object_mut()
            .unwrap()
            .extend(body.as_object().unwrap().clone());
        message
    }

    /// A reply whose answer the shell cut names no addressee in the record
    /// (the Conductor's `hide letter reply ... | head -c 20`, 2026-12-04): the
    /// phone's page asks the core to place it with the page's other names, and
    /// the frame carries the addressee the core read from the letter it sent,
    /// as the desktop's page does, with where that session runs.
    #[test]
    fn a_reply_whose_answer_was_cut_reaches_the_phone_addressed_by_the_core() {
        let call = json!({"sessionUpdate": "tool_call", "toolCallId": "r1", "kind": "execute",
            "title": "hide letter reply letter-7 --intent ok --body OK | head -c 20"});
        let cut = json!({"sessionUpdate": "tool_call_update", "toolCallId": "r1", "status": "completed",
            "content": [{"type": "content", "content": {"type": "text", "text": "{\"ok\":true,\"value\":{"}}]});
        let updates = vec![call, cut];
        let parts = hide_core::thread_page_parts(&updates, &BTreeMap::new());
        let mut page = conversation::Page {
            entries: updates
                .into_iter()
                .enumerate()
                .map(|(id, update)| conversation::Entry::new(id as u64, update))
                .collect(),
            before: None,
            parts,
            ..conversation::Page::default()
        };
        let mut asked = None;
        let sessions = placed(&mut page, Form::Thread, |_, parts| {
            asked = Some(parts.clone());
            let addressed = parts
                .into_iter()
                .map(|(id, part)| match part {
                    HideCall::Letter {
                        to: None,
                        body,
                        letter_kind,
                        reply_to,
                        intent,
                    } => (
                        id,
                        HideCall::Letter {
                            to: Some("agent-5".into()),
                            body,
                            letter_kind,
                            reply_to,
                            intent,
                        },
                    ),
                    other => (id, other),
                })
                .collect();
            let place = hide_core::ThreadSession {
                pane_id: "w1:p5".into(),
                machine: "mac".into(),
                ..Default::default()
            };
            (addressed, BTreeMap::from([("agent-5".to_owned(), place)]))
        });
        // The reply that names no one is among the names the core is asked to place.
        assert!(matches!(
            asked.as_ref().and_then(|parts| parts.get("r1")),
            Some(HideCall::Letter { to: None, reply_to: Some(answered), .. }) if answered == "letter-7"
        ));
        let frame = conversation::fields(&page, Form::Thread, sessions);
        assert_eq!(frame["parts"]["r1"]["to"], "agent-5");
        assert_eq!(frame["sessions"]["agent-5"]["pane_id"], "w1:p5");
    }

    #[test]
    fn a_phone_answer_is_the_one_event_the_desktop_banner_sends() {
        let missions = deciding();
        let event = |body: Value| {
            mission_answer_event(&mission_message("r", body), &missions)
                .map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap())
        };
        let option = event(json!({"option": 2})).unwrap();
        assert_eq!(option["kind"], "mission_answer");
        assert_eq!(
            option["payload"],
            json!({"mission": "mission-1", "key": 4, "option": 2, "text": null, "resend": false, "now": false})
        );
        let text = event(json!({"text": "  merge after lunch "})).unwrap();
        assert_eq!(text["payload"]["text"], "  merge after lunch ");
        assert_eq!(text["payload"]["option"], Value::Null);
        let resend = event(json!({"resend": true})).unwrap();
        assert_eq!(
            resend["payload"],
            json!({"mission": "mission-1", "key": 4, "option": null, "text": null, "resend": true, "now": false})
        );
        // `지금 보내기` on a thread's answer line (mission-149) is the banner's `now`.
        let now = event(json!({"now": true})).unwrap();
        assert_eq!(
            now["payload"],
            json!({"mission": "mission-1", "key": 4, "option": null, "text": null, "resend": false, "now": true})
        );
    }

    #[test]
    fn a_phone_answer_naming_no_listed_mission_or_no_single_answer_is_refused() {
        let missions = deciding();
        let refused = |message: Value| mission_answer_event(&message, &missions).unwrap_err();
        let mut other = mission_message("r", json!({"option": 1}));
        other["mission"] = json!("mission-9");
        assert_eq!(refused(other), "gone");
        let mut no_key = mission_message("r", json!({"option": 1}));
        no_key.as_object_mut().unwrap().remove("key");
        assert_eq!(refused(no_key), "invalid_request");
        for body in [
            json!({}),
            json!({"option": 0}),
            json!({"option": 300}),
            json!({"option": "1"}),
            json!({"option": 1, "text": "both"}),
            json!({"option": 1, "resend": true}),
            json!({"text": "   "}),
            json!({"text": "two\nlines"}),
            json!({"text": "x".repeat(ANSWER_LIMIT + 1)}),
            json!({"text": 7}),
            json!({"resend": "yes"}),
            json!({"resend": true, "text": "again"}),
            json!({"now": "yes"}),
            json!({"now": true, "option": 1}),
            json!({"now": true, "resend": true}),
        ] {
            assert_eq!(
                refused(mission_message("r", body.clone())),
                "invalid_request",
                "{body}"
            );
        }
        // The limit counts characters, so a full line of Korean is taken,
        // and as the core counts them, after the spaces around the line go
        // (`missions::answer_text`): the core takes this one too.
        let full = "가".repeat(ANSWER_LIMIT);
        assert!(
            mission_answer_event(&mission_message("r", json!({"text": full})), &missions).is_ok()
        );
        let padded = format!("  {full} \n");
        assert!(
            mission_answer_event(&mission_message("r", json!({"text": padded})), &missions).is_ok()
        );
    }

    /// A phone the Mac let in, so a request reaches its claim.
    fn paired(mobile: &Arc<Mobile>) -> String {
        let code = {
            let mut inner = mobile.lock();
            inner.phones.new_code(super::super::now_ms());
            inner.phones.code().unwrap().0.to_owned()
        };
        mobile.pair(&code, "Phone").unwrap().0.id
    }

    #[tokio::test]
    async fn a_stale_phone_answer_counts_once_even_when_the_core_refuses_its_old_question() {
        let directory = tempfile::tempdir().unwrap();
        // The phone still displays question 4, while the real core restored
        // question 5. The answer is a human action but cannot answer key 5.
        let mission: hide_core::missions::Mission = serde_json::from_value(json!({
            "id":"mission-1", "title":"Ship it", "project":"/fixture", "device_id":"test-node",
            "conductor":{"actor":{"pane_id":"w1:p1","name":"Conductor","kind":"claude","device_id":"test-node","session":null}},
            "status":"running", "scope":"pr", "cap":4,
            "decision":"Merge now?", "question":{"key":5,"options":["merge","wait"],"recommend":1,"asked_at_unix_ms":1},
            "question_seq":5, "created_at_unix_ms":1, "updated_at_unix_ms":1
        })).unwrap();
        std::fs::write(
            hide_kit::layout::missions(directory.path()),
            serde_json::to_vec(&json!({
                "schema_version":4,"missions":[mission],"next":2
            }))
            .unwrap(),
        )
        .unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        mobile.missions.send_replace(Arc::new(deciding()));
        let current = mobile.config.core.snapshot(0).unwrap().current_rest;
        assert_eq!(current.missions.items[0].question.as_ref().unwrap().key, 5);
        let phone = paired(&mobile);
        mobile.config.desktop.set(1, true);
        mobile.config.desktop.activity_at(
            1,
            true,
            std::time::Instant::now() - std::time::Duration::from_secs(2),
        );
        assert!(mobile.config.desktop.rests_phone());

        let first = answer_mission(
            &mobile,
            &phone,
            &mission_message("press-1", json!({"option": 1})),
        )
        .await;
        assert_eq!(first["type"], "mission_result");
        assert_eq!(first["request_id"], "press-1");
        assert_eq!(first["mission"], "mission-1");
        assert_eq!(first["ok"], true, "{first}");
        // Snapshot follows dispatch on the owner thread: the stale answer
        // left the actual current question unanswered.
        let current = mobile.config.core.snapshot(0).unwrap().current_rest;
        assert_eq!(current.missions.items[0].question.as_ref().unwrap().key, 5);
        assert!(current.missions.items[0].answer.is_none());
        assert!(
            !mobile.config.desktop.rests_phone(),
            "a new admitted phone action takes over even if the core refuses it"
        );
        assert!(
            matches!(
                mobile.reserve_input(&phone, "press-1"),
                Reservation::Seen(InputState::Written)
            ),
            "the press is recorded as written, so a repeat is not typed again"
        );
        mobile.config.desktop.activity(1, true);
        let again = answer_mission(
            &mobile,
            &phone,
            &mission_message("press-1", json!({"option": 1})),
        )
        .await;
        assert_eq!(again["ok"], true, "{again}");
        assert!(
            mobile.config.desktop.rests_phone(),
            "a duplicate answer cannot take over again"
        );

        // A press still being sent is told so, never sent a second time.
        assert!(matches!(
            mobile.reserve_input(&phone, "press-2"),
            Reservation::Write
        ));
        let racing = answer_mission(
            &mobile,
            &phone,
            &mission_message("press-2", json!({"option": 1})),
        )
        .await;
        assert_eq!(
            (racing["ok"].as_bool(), reason(&racing)),
            (Some(false), Some("in_flight"))
        );
    }

    #[tokio::test]
    async fn a_refused_answer_claims_nothing_and_a_request_without_an_id_is_invalid() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        mobile.missions.send_replace(Arc::new(deciding()));
        let phone = paired(&mobile);

        let refused = answer_mission(
            &mobile,
            &phone,
            &mission_message("bad", json!({"text": "   "})),
        )
        .await;
        assert_eq!(reason(&refused), Some("invalid_request"));
        assert!(
            matches!(mobile.reserve_input(&phone, "bad"), Reservation::Write),
            "a refused answer may be sent again once it is fixed"
        );
        let mut anonymous = mission_message("x", json!({"option": 1}));
        anonymous.as_object_mut().unwrap().remove("request_id");
        let answer = answer_mission(&mobile, &phone, &anonymous).await;
        assert_eq!(
            (answer["ok"].as_bool(), reason(&answer)),
            (Some(false), Some("invalid_request"))
        );
    }

    /// A phone's `자료 요청` is the desktop's own `mission_material` event for
    /// the question its key names, claimed once per press like an answer, and
    /// a mission the phone's list does not hold is refused before anything
    /// is claimed.
    #[tokio::test]
    async fn a_phone_material_request_is_the_desktop_event_claimed_once_per_press() {
        let missions = deciding();
        let material = |body: Value| {
            let mut message = mission_message("m", body);
            message["type"] = json!("ask_mission_material");
            message
        };
        let event: Value = serde_json::from_slice(
            &mission_material_event(&material(json!({})), &missions).unwrap(),
        )
        .unwrap();
        assert_eq!(event["kind"], "mission_material");
        assert_eq!(event["payload"], json!({"mission": "mission-1", "key": 4}));
        assert_eq!(
            mission_material_event(&material(json!({"mission": "mission-9"})), &missions),
            Err("gone")
        );
        assert_eq!(
            mission_material_event(&material(json!({"key": "4"})), &missions),
            Err("invalid_request")
        );

        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        mobile.missions.send_replace(Arc::new(missions));
        let phone = paired(&mobile);
        let first = ask_mission_material(&mobile, &phone, &material(json!({}))).await;
        assert_eq!(
            (
                first["type"].as_str(),
                first["request_id"].as_str(),
                first["ok"].as_bool()
            ),
            (Some("mission_result"), Some("m"), Some(true)),
            "{first}"
        );
        assert!(matches!(
            mobile.reserve_input(&phone, "m"),
            Reservation::Seen(InputState::Written)
        ));
        let again = ask_mission_material(&mobile, &phone, &material(json!({}))).await;
        assert_eq!(again["ok"], true, "{again}");
        let mut gone = material(json!({"mission": "mission-9"}));
        gone["request_id"] = json!("g");
        let refused = ask_mission_material(&mobile, &phone, &gone).await;
        assert_eq!(reason(&refused), Some("gone"));
        assert!(matches!(
            mobile.reserve_input(&phone, "g"),
            Reservation::Write
        ));
    }

    fn listed_automations(running: bool) -> PhoneAutomations {
        PhoneAutomations {
            unreadable: false,
            items: vec![hide_core::agent_state::phone::PhoneAutomation {
                id: "auto-1".into(),
                name: "Morning issues".into(),
                schedule: serde_json::from_value(json!({"kind": "daily", "time": "09:00"}))
                    .unwrap(),
                next_run_at_unix_ms: Some(1),
                paused: None,
                running,
                done: false,
                look_run: None,
                unseen: 0,
                recent_spend: None,
                records: Vec::new(),
                records_omitted: 0,
                bot: None,
                thread: None,
                task: None,
                task_cut: false,
                method: None,
                origin: None,
                notify: None,
                until: None,
                outcomes: None,
                ended_at_unix_ms: None,
                again_at_unix_ms: None,
                woke: None,
            }],
            omitted: 0,
            zone: None,
        }
    }

    /// A once automation whose run ended reaches the phone as it reaches the
    /// desktop: the item says it is done and which run waits, and its line
    /// is the notice list's (mission-104 O-4).
    #[test]
    fn the_automations_frame_carries_a_once_automations_done_state() {
        let mut listed = listed_automations(false);
        let once = &mut listed.items[0];
        once.schedule =
            serde_json::from_value(json!({"kind": "once", "date": "2026-12-02", "time": "09:00"}))
                .unwrap();
        once.next_run_at_unix_ms = None;
        once.done = true;
        once.look_run = Some(3);
        let frame = automations_frame(&listed);
        assert_eq!(
            frame.get("looks"),
            None,
            "the notice list says where it stands"
        );
        let item = &frame["items"][0];
        assert_eq!(
            (&item["schedule"], &item["done"], &item["look_run"]),
            (
                &json!({"kind": "once", "date": "2026-12-02", "time": "09:00"}),
                &json!(true),
                &json!(3)
            )
        );
        // A repeating automation's frame says it has no such line.
        let repeating = automations_frame(&listed_automations(false));
        assert_eq!(repeating["items"][0]["done"], json!(false));
        assert_eq!(repeating["items"][0].get("look_run"), None);
    }

    /// mission-135 phone: the notices frame carries the core's list as the
    /// phone reads it, each item's place and group, and the 내 차례 count,
    /// while no other frame carries a table of groups of its own.
    #[test]
    fn the_notices_frame_carries_the_list_and_its_count_and_no_frame_its_own_groups() {
        use hide_core::agent_state::notice_table::NoticeKind;
        use hide_core::agent_state::notices::{Alerts, Notice, NoticePlace};
        let list = PhoneNotices {
            items: vec![Notice {
                kind: NoticeKind::FinishedMissionAsk,
                place: NoticePlace::Mission {
                    device: "mac".into(),
                    id: "m1".into(),
                },
                group: hide_core::agent_state::AgentGroup::NeedsYou,
                alerts: Alerts::of(NoticeKind::FinishedMissionAsk),
            }],
            omitted: 0,
            needs_you: 4,
        };
        let frame = notices_frame(&list);
        assert_eq!(frame["type"], "notices");
        assert_eq!(frame["needs_you"], 4);
        assert_eq!(
            frame["items"][0],
            json!({
                "kind": "finished_mission_ask",
                "place": {"kind": "mission", "device": "mac", "id": "m1"},
                "group": "needs_you",
                "alerts": {"dot": true, "count": true, "push": true},
            })
        );
        let missions = missions_frame(&PhoneMissions::default());
        let automations = automations_frame(&listed_automations(false));
        let bots = super::super::bots::bots_frame(&Default::default());
        for frame in [&missions, &automations, &bots] {
            assert_eq!(frame.get("own_groups"), None, "{}", frame["type"]);
            assert_eq!(frame.get("asks_omitted"), None, "{}", frame["type"]);
        }
    }

    /// A phone's [지금 실행], [멈춤] and [다시 켜기] are the desktop's own
    /// `automation_*` events, claimed once per press, and an automation the
    /// phone's list does not hold, a run while one goes, or an action the
    /// phone has no button for is refused before anything is claimed.
    #[tokio::test]
    async fn a_phone_automation_press_is_the_desktop_event_claimed_once_per_press() {
        let press = |action: &str, id: &str, request: &str| json!({"type": "automation", "request_id": request, "action": action, "id": id});
        let listed = listed_automations(false);
        for action in ["run", "pause", "resume"] {
            let event: Value = serde_json::from_slice(
                &automation_event(&press(action, "auto-1", "r"), &listed).unwrap(),
            )
            .unwrap();
            assert_eq!(event["kind"], format!("automation_{action}"));
            assert_eq!(event["payload"], json!({"id": "auto-1"}));
        }
        assert_eq!(
            automation_event(&press("remove", "auto-1", "r"), &listed),
            Err("invalid_request")
        );
        // Opening a once automation's line names the run it waits for.
        let mut look = press("look_seen", "auto-1", "r");
        assert_eq!(automation_event(&look, &listed), Err("invalid_request"));
        look["run"] = json!(3);
        let event: Value =
            serde_json::from_slice(&automation_event(&look, &listed).unwrap()).unwrap();
        assert_eq!(
            (&event["kind"], &event["payload"]),
            (
                &json!("automation_look_seen"),
                &json!({"id": "auto-1", "run": 3})
            )
        );
        assert_eq!(
            automation_event(&press("run", "auto-9", "r"), &listed),
            Err("gone")
        );
        assert_eq!(
            automation_event(&press("run", "auto-1", "r"), &listed_automations(true)),
            Err("running")
        );
        assert!(
            automation_event(&press("pause", "auto-1", "r"), &listed_automations(true)).is_ok()
        );
        // The sheet's notify and end are an edit of those alone.
        let mut sheet = press("edit", "auto-1", "r");
        assert_eq!(automation_event(&sheet, &listed), Err("invalid_request"));
        sheet["notify"] = json!("collect");
        sheet["until"] = Value::Null;
        sheet["task"] = json!("not the phone's to change");
        let event: Value =
            serde_json::from_slice(&automation_event(&sheet, &listed).unwrap()).unwrap();
        assert_eq!(
            (&event["kind"], &event["payload"]),
            (
                &json!("automation_edit"),
                &json!({"id": "auto-1", "notify": "collect", "until": null})
            )
        );
        // A draft card registers with what the operator picked on it.
        let card = json!({
            "type": "automation", "request_id": "c", "action": "add",
            "card": {"thread": 4503599627370496u64, "item": 41, "draft": 0},
            "schedule": {"kind": "daily", "time": "09:00"}, "run_now": true, "name": "ignored",
        });
        let event: Value =
            serde_json::from_slice(&automation_event(&card, &listed).unwrap()).unwrap();
        assert_eq!(
            (&event["kind"], &event["payload"]),
            (
                &json!("automation_add"),
                &json!({
                    "card": {"thread": 4503599627370496u64, "item": 41, "draft": 0},
                    "schedule": {"kind": "daily", "time": "09:00"}, "run_now": true,
                })
            )
        );
        let mut torn = card.clone();
        torn["card"] = json!({"thread": 1});
        assert_eq!(automation_event(&torn, &listed), Err("invalid_request"));

        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        mobile.automations.send_replace(Arc::new(listed));
        let phone = paired(&mobile);
        let first = automation_request(&mobile, &phone, &press("run", "auto-1", "a")).await;
        assert_eq!(
            (
                first["type"].as_str(),
                first["request_id"].as_str(),
                first["action"].as_str(),
                first["ok"].as_bool()
            ),
            (
                Some("automation_result"),
                Some("a"),
                Some("run"),
                Some(true)
            ),
            "{first}"
        );
        assert!(matches!(
            mobile.reserve_input(&phone, "a"),
            Reservation::Seen(InputState::Written)
        ));
        // The run started: a repeat of the same press is answered from its
        // claim before the list, which now says it is running, is read.
        mobile
            .automations
            .send_replace(Arc::new(listed_automations(true)));
        let again = automation_request(&mobile, &phone, &press("run", "auto-1", "a")).await;
        assert_eq!(again["ok"], true, "{again}");
        let new_press = automation_request(&mobile, &phone, &press("run", "auto-1", "b")).await;
        assert_eq!(reason(&new_press), Some("running"));
        let refused = automation_request(&mobile, &phone, &press("run", "auto-9", "g")).await;
        assert_eq!(reason(&refused), Some("gone"));
        assert!(matches!(
            mobile.reserve_input(&phone, "g"),
            Reservation::Write
        ));
    }

    /// A phone's press on a closed decision View is the desktop row's own
    /// `mission_view_reopen` event under the press's request id, claimed
    /// once per press, and a row the phone's list does not hold is refused
    /// before anything is claimed.
    #[tokio::test]
    async fn a_phone_reopen_is_the_desktop_rows_event_claimed_once_per_press() {
        let rest = json!({
            "navigator": {"agents": []},
            "missions": {"items": [{
                "id": "mission-1", "title": "Ship it", "device_id": "test-node", "status": "running",
                "decision": "Merge now?",
                "question": {"key": 4, "options": ["merge", "wait"], "recommend": 1, "asked_at_unix_ms": 1},
                "decision_views": [{"device_id": "test-node", "checkout_path": "/repo", "display_id": "d3",
                                    "view": "0a1b2c3d4e5f6071", "kind": "file", "label": "notes.md",
                                    "closed": true, "by": "conductor"}],
                "conductor": {"pane_id": "w1:p1", "name": "Conductor", "agent_kind": "claude", "present": true, "takes_answers": true},
                "nodes": [], "created_at_unix_ms": 1,
            }]},
        });
        let missions = PhoneMissions::project(
            &rest,
            "test-node",
            &super::super::projection::project(&rest, "test-node"),
        );
        let reopen = |request: &str, body: Value| {
            let mut message = mission_message(request, body);
            message["type"] = json!("reopen_mission_view");
            message
        };
        let row = json!({"view": "0a1b2c3d4e5f6071"});
        let event: Value = serde_json::from_slice(
            &mission_view_reopen_event(&reopen("p", row.clone()), &missions, "p").unwrap(),
        )
        .unwrap();
        assert_eq!(event["kind"], "mission_view_reopen");
        assert_eq!(
            event["payload"],
            json!({"mission": "mission-1", "key": 4, "view": "0a1b2c3d4e5f6071", "request_id": "p"})
        );
        assert_eq!(
            mission_view_reopen_event(&reopen("p", json!({"view": "ffff"})), &missions, "p"),
            Err("gone")
        );
        assert_eq!(
            mission_view_reopen_event(&reopen("p", json!({})), &missions, "p"),
            Err("invalid_request")
        );

        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        mobile.missions.send_replace(Arc::new(missions));
        let phone = paired(&mobile);
        let first = reopen_mission_view(&mobile, &phone, &reopen("p", row.clone())).await;
        assert_eq!(
            (first["request_id"].as_str(), first["ok"].as_bool()),
            (Some("p"), Some(true)),
            "{first}"
        );
        assert!(matches!(
            mobile.reserve_input(&phone, "p"),
            Reservation::Seen(InputState::Written)
        ));
        let refused =
            reopen_mission_view(&mobile, &phone, &reopen("q", json!({"view": "ffff"}))).await;
        assert_eq!(reason(&refused), Some("gone"));
        assert!(matches!(
            mobile.reserve_input(&phone, "q"),
            Reservation::Write
        ));
    }

    /// A phone with the one pull request list the PR requests are checked against.
    fn listing(mobile: &Arc<Mobile>, card_head: &str) {
        use super::super::prs::fixture::{card, prs};
        mobile
            .prs
            .send_replace(Arc::new(prs(card(card_head, false, &["squash"]))));
    }

    fn pr_message(kind: &str, request_id: &str, body: Value) -> Value {
        let mut message = json!({"type": kind, "request_id": request_id, "pr": "w1#1"});
        message
            .as_object_mut()
            .unwrap()
            .extend(body.as_object().unwrap().clone());
        message
    }

    /// A file is read for a listed pull request at the head its card shows,
    /// by a phone still let in; every other ask is answered under its request
    /// id and starts no transfer.
    #[tokio::test]
    async fn a_pull_requests_file_is_read_only_as_its_card_lists_it() {
        use super::super::prs::fixture::HEAD;
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        listing(&mobile, HEAD);
        let phone = paired(&mobile);
        let (frames, _received) = mpsc::channel::<Value>(64);
        let mut open = opened(&frames);
        let ask = |head: &str, file: &str| {
            pr_message(
                "read_pr_file",
                "file-1",
                json!({"head": head, "file": file}),
            )
        };
        for (message, state) in [
            (ask(&"f".repeat(40), "src/a.rs"), "head_moved"),
            (ask(HEAD, "src/b.rs"), "not_found"),
        ] {
            let answer = read_pr_file(&mobile, &phone, &message, &mut open).unwrap();
            assert_eq!(
                answer,
                json!({"type": "look_result", "request_id": "file-1", "view_id": "w1#1", "state": state})
            );
            assert!(open.look.is_none());
        }
        let stranger = read_pr_file(&mobile, "nobody", &ask(HEAD, "src/a.rs"), &mut open).unwrap();
        assert_eq!(stranger["state"], "refused");
        assert_eq!(
            read_pr_file(&mobile, &phone, &ask(HEAD, "src/a.rs"), &mut open),
            None
        );
        assert!(open.look.is_some(), "the read is the connection's transfer");
    }

    /// The computer asks a host for one file at a time, whichever phone
    /// wants it: a second waits for the first to end.
    #[tokio::test]
    async fn a_pull_requests_file_waits_for_the_one_being_read() {
        use super::super::prs::fixture::HEAD;
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        listing(&mobile, HEAD);
        let phone = paired(&mobile);
        let (frames, mut received) = mpsc::channel::<Value>(64);
        let mut open = opened(&frames);
        let first = Arc::clone(mobile.pr_file_turn())
            .acquire_owned()
            .await
            .unwrap();
        let ask = pr_message(
            "read_pr_file",
            "file-1",
            json!({"head": HEAD, "file": "src/a.rs"}),
        );
        assert_eq!(read_pr_file(&mobile, &phone, &ask, &mut open), None);
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        assert!(received.try_recv().is_err(), "nothing is read yet");
        drop(first);
        // This test's core lists no such project, which ends the read.
        let answer = received.recv().await.unwrap();
        assert_eq!(
            (&answer["request_id"], &answer["state"]),
            (&json!("file-1"), &json!("unavailable"))
        );
    }

    #[tokio::test]
    async fn the_same_merge_request_is_answered_from_its_claim_and_reaches_the_core_once() {
        use super::super::prs::fixture::HEAD;
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        listing(&mobile, HEAD);
        let phone = paired(&mobile);
        let ask = pr_message(
            "merge_pr",
            "merge-1",
            json!({"head": HEAD, "method": "squash"}),
        );

        let first = pr_request(&mobile, &phone, "merge_pr", &ask).await;
        assert_eq!(first["type"], "pr_result");
        assert_eq!(
            (first["request_id"].as_str(), first["pr"].as_str()),
            (Some("merge-1"), Some("w1#1"))
        );
        assert_eq!(first["ok"], true, "{first}");
        assert!(
            matches!(
                mobile.reserve_input(&phone, "merge-1"),
                Reservation::Seen(InputState::Written)
            ),
            "the press is recorded as written, so a repeat is not sent to GitHub again"
        );
        let again = pr_request(&mobile, &phone, "merge_pr", &ask).await;
        assert_eq!(again["ok"], true, "{again}");

        // A press still being sent is told so, never sent a second time.
        assert!(matches!(
            mobile.reserve_input(&phone, "merge-2"),
            Reservation::Write
        ));
        let racing = pr_request(
            &mobile,
            &phone,
            "merge_pr",
            &pr_message(
                "merge_pr",
                "merge-2",
                json!({"head": HEAD, "method": "squash"}),
            ),
        )
        .await;
        assert_eq!(
            (racing["ok"].as_bool(), reason(&racing)),
            (Some(false), Some("in_flight"))
        );
    }

    #[tokio::test]
    async fn a_merge_for_a_moved_head_or_an_unlisted_pull_request_claims_nothing() {
        use super::super::prs::fixture::HEAD;
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        listing(&mobile, HEAD);
        let phone = paired(&mobile);

        let moved = pr_request(
            &mobile,
            &phone,
            "merge_pr",
            &pr_message(
                "merge_pr",
                "m-moved",
                json!({"head": "f".repeat(40), "method": "squash"}),
            ),
        )
        .await;
        assert_eq!(
            (moved["ok"].as_bool(), reason(&moved)),
            (Some(false), Some("head_moved"))
        );
        assert!(
            matches!(mobile.reserve_input(&phone, "m-moved"), Reservation::Write),
            "a refused merge may be sent again once the card is read"
        );
        let mut gone = pr_message(
            "merge_pr",
            "m-gone",
            json!({"head": HEAD, "method": "squash"}),
        );
        gone["pr"] = json!("w9#4");
        let gone = pr_request(&mobile, &phone, "merge_pr", &gone).await;
        assert_eq!(reason(&gone), Some("gone"));
        let mut anonymous = pr_message("merge_pr", "x", json!({"head": HEAD}));
        anonymous.as_object_mut().unwrap().remove("request_id");
        let invalid = pr_request(&mobile, &phone, "merge_pr", &anonymous).await;
        assert_eq!(reason(&invalid), Some("invalid_request"));
    }

    #[tokio::test]
    async fn reading_a_card_or_its_feedback_is_not_claimed_and_a_hand_over_is_answered_by_its_start()
     {
        use super::super::prs::fixture::HEAD;
        use super::super::start::Answer;
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        listing(&mobile, HEAD);
        let phone = paired(&mobile);

        for (kind, id) in [("read_pr", "read-1"), ("read_pr_feedback", "feedback-1")] {
            let sent = pr_request(&mobile, &phone, kind, &pr_message(kind, id, json!({}))).await;
            assert_eq!(sent["ok"], true, "{sent}");
            assert!(
                matches!(mobile.reserve_input(&phone, id), Reservation::Write),
                "a read sent twice reads twice, so it claims nothing"
            );
        }

        // The core's start answer for the hand-over's request id comes back as the start's own result.
        mobile.answers.send_replace(Arc::new(vec![(
            "hand-1".to_owned(),
            Answer::Started {
                device_id: "test-node".into(),
                pane_id: "w1:p9".into(),
            },
        )]));
        let started = mobile
            .delegate_pr(
                &phone,
                &pr_message(
                    "delegate_pr",
                    "hand-1",
                    json!({"kind": "claude", "prompt": "Fix PR #1"}),
                ),
            )
            .await;
        assert_eq!(started["type"], "start_result");
        assert_eq!(
            (started["ok"].as_bool(), started["pane_id"].as_str()),
            (Some(true), Some("w1:p9"))
        );
        let refused = mobile
            .delegate_pr(
                &phone,
                &pr_message(
                    "delegate_pr",
                    "hand-2",
                    json!({"kind": "terminal", "prompt": "go"}),
                ),
            )
            .await;
        assert_eq!(
            (refused["ok"].as_bool(), reason(&refused)),
            (Some(false), Some("unknown_kind"))
        );
    }

    /// Opening an agent's detail tells the core the phone looks at it, so it
    /// is read on both surfaces as the desktop's focus reads it; it stays
    /// looked at while any phone has it open, and a phone that closes the
    /// detail or goes away stops looking (`docs/status-model.md`).
    #[tokio::test]
    async fn an_agent_a_phone_opens_is_looked_at_until_every_phone_lets_it_go() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let (frames, _received) = mpsc::channel::<Value>(64);
        let projection = Arc::new(sleeping_projection(None));
        let (mut first, mut second) = (opened(&frames), opened(&frames));
        let send = async |connection: u64, open: &mut Open, message: Value| {
            handle(
                &mobile,
                connection,
                "phone",
                &message,
                open,
                &frames,
                &projection,
            )
            .await
        };
        let _ = mobile.register(1, "phone-1", Road::Relay, Ended::default());
        let _ = mobile.register(2, "phone-2", Road::Direct, Ended::default());
        let open = json!({"type": "open", "device_id": "test-node", "pane_id": "w1:p1", "view": "conversation"});
        let looked_at = std::collections::BTreeSet::from(["w1:p1".to_owned()]);

        let gone = json!({"type": "open", "device_id": "test-node", "pane_id": "w1:p9", "view": "conversation"});
        send(1, &mut first, gone).await;
        assert!(mobile.viewing_announced().is_empty(), "no agent, no look");

        send(1, &mut first, open.clone()).await;
        assert_eq!(mobile.viewing_announced(), looked_at);
        send(2, &mut second, open).await;
        send(1, &mut first, json!({"type": "close"})).await;
        assert_eq!(
            mobile.viewing_announced(),
            looked_at,
            "the other phone still has it open"
        );
        mobile.unregister(2);
        assert!(mobile.viewing_announced().is_empty());

        // An open Hide Bot thread is a look too, until the phone leaves it or
        // goes.
        let thread = |thread: Value| json!({"type": "bot_viewing", "thread": thread});
        send(1, &mut first, thread(json!(3))).await;
        assert_eq!(
            mobile.threads_announced(),
            std::collections::BTreeSet::from([3])
        );
        send(1, &mut first, thread(Value::Null)).await;
        assert!(mobile.threads_announced().is_empty());
        send(1, &mut first, thread(json!(3))).await;
        mobile.unregister(1);
        assert!(mobile.threads_announced().is_empty());
        mobile.shutdown().await;
    }

    /// A newer bundle under the same phone protocol may send a request this
    /// Hide predates (`docs/ARCHITECTURE.md`, the phone app): it is answered
    /// with a refusal that names it, never dropped or taken for another.
    #[tokio::test]
    async fn a_request_this_hide_predates_is_refused_by_name() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let (frames, _received) = mpsc::channel::<Value>(8);
        let mut open = opened(&frames);
        let projection = Arc::new(sleeping_projection(None));
        let later = json!({"type": "later_screen", "request_id": "r-1"});
        let refused = handle(
            &mobile,
            1,
            "phone-1",
            &later,
            &mut open,
            &frames,
            &projection,
        )
        .await;
        assert_eq!(
            refused,
            Some(
                json!({"type": "refused_request", "request": "later_screen", "reason": "not_allowed"})
            )
        );
        mobile.shutdown().await;
    }

    /// mission-136 c1: a phone reads a kept picture only once the mission
    /// frame this connection sent names it. A well-formed name it was never
    /// sent is refused with no byte of it, even while a newer frame naming it
    /// is published and not yet sent here; once that frame is sent, it is read.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_picture_is_read_only_once_this_connections_frame_named_it() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile(directory.path(), &gate);
        let phone_id = paired(&mobile);
        let name = "0123456789abcdef0123456789abcdef";
        let folder = hide_kit::layout::page_stills_dir(&directory.path().join("state"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join(format!("{name}.jpg")),
            [0xff, 0xd8, 0xff, 0xe0, 1, 2, 3],
        )
        .unwrap();
        let (frames, mut sent) = mpsc::channel::<Value>(64);
        let projection = Arc::new(sleeping_projection(None));
        let mut open = opened(&frames);
        let mut watched = mobile.subscribe_missions();
        let _ = next_missions(&mut watched);
        let ask = json!({"type": "still_open", "request_id": "s-1", "still": name});
        let refused = Some(
            json!({"type": "look_result", "request_id": "s-1", "view_id": name, "state": "refused"}),
        );
        let still_open = async |open: &mut Open| {
            handle(&mobile, 1, &phone_id, &ask, open, &frames, &projection).await
        };
        assert_eq!(still_open(&mut open).await, refused, "never sent");

        let rest = json!({
            "navigator": {"agents": []},
            "missions": {"items": [{
                "id": "m1", "title": "mission", "device_id": "local", "status": "running",
                "conductor": {"pane_id": "w1:p1", "name": "Conductor", "agent_kind": "claude", "present": true, "takes_answers": true},
                "created_at_unix_ms": 1,
                "nodes": [{"key": "a", "title": "step", "kind": "change", "status": "done",
                           "views": [{"label": "index.html", "still": name}]}],
            }]},
        });
        mobile
            .missions
            .send_replace(Arc::new(PhoneMissions::project(
                &rest,
                "local",
                &super::super::projection::project(&rest, "local"),
            )));
        // Published, and the loop has read it, but its frame is not sent yet.
        let (frame, stills) = next_missions(&mut watched);
        assert_eq!(frame["items"][0]["nodes"][0]["pictures"][0]["still"], name);
        assert_eq!(
            still_open(&mut open).await,
            refused,
            "published, not sent here"
        );
        assert!(sent.try_recv().is_err(), "no byte of a picture not shown");

        open.sent_stills = stills;
        assert_eq!(still_open(&mut open).await, None);
        let head = tokio::time::timeout(std::time::Duration::from_secs(10), sent.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (&head["type"], &head["view_id"]),
            (&json!("look_head"), &json!(name))
        );
        mobile.shutdown().await;
    }

    /// mission-135 phone-files: a picture the operator sent is read by the
    /// name Hide kept it under, from Hide's own folders of sent files and
    /// nothing else: a name of another shape, a path or a field beyond the
    /// request is refused with no byte read, and a picture no longer kept is
    /// not found. tray-phone: a sent file that is not a picture is read the
    /// same way, its text as Markdown or text and anything else named.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_sent_file_is_read_by_its_stored_name_from_hides_folders_only() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile(directory.path(), &gate);
        let phone_id = paired(&mobile);
        let stage = "01234567-0123-4123-8123-0123456789ab";
        let png = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3];
        upload(&mobile, 7, stage, "화면.png", &png);
        // The bot's post committed it, as a window's send does.
        let kept = mobile
            .attachments()
            .commit_named(&[stage.to_owned()], &[])
            .unwrap();
        let stored = format!("{stage}-화면.png");
        assert!(kept[0].path.ends_with(&stored), "{}", kept[0].path);
        let (frames, mut sent) = mpsc::channel::<Value>(64);
        let projection = Arc::new(sleeping_projection(None));
        let mut open = opened(&frames);
        let ask = |request: &str, fields: Value| {
            let mut ask = json!({"type": "still_open", "request_id": request});
            ask.as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            ask
        };
        for (request, fields) in [
            ("s-2", json!({"sent": format!("../{stage}-화면.png")})),
            ("s-3", json!({"sent": kept[0].path.clone()})),
            (
                "s-4",
                json!({"sent": stored.clone(), "path": "/etc/passwd"}),
            ),
            ("s-5", json!({"sent": "화면.png"})),
            (
                "s-8",
                json!({"sent": stored.clone(), "device_id": mobile.node().as_str()}),
            ),
        ] {
            let message = ask(request, fields.clone());
            let answer = handle(
                &mobile,
                1,
                &phone_id,
                &message,
                &mut open,
                &frames,
                &projection,
            )
            .await;
            assert_eq!(
                answer.as_ref().map(|answer| answer["state"].clone()),
                Some(json!("refused")),
                "{fields}"
            );
        }
        assert!(sent.try_recv().is_err(), "no byte of a refused name");

        let message = ask("s-6", json!({"sent": stored.clone()}));
        assert_eq!(
            handle(
                &mobile,
                1,
                &phone_id,
                &message,
                &mut open,
                &frames,
                &projection
            )
            .await,
            None
        );
        let mut next = async || {
            tokio::time::timeout(std::time::Duration::from_secs(10), sent.recv())
                .await
                .unwrap()
                .unwrap()
        };
        let head = next().await;
        assert_eq!(
            (
                &head["type"],
                &head["view_id"],
                &head["mode"],
                &head["size"]
            ),
            (
                &json!("look_head"),
                &json!(stored),
                &json!("image"),
                &json!(png.len())
            )
        );
        let chunk = next().await;
        use base64::Engine as _;
        assert_eq!(
            chunk["data"],
            json!(base64::engine::general_purpose::STANDARD.encode(png))
        );

        let gone = format!("{}-gone.png", "11111111-1111-4111-8111-111111111111");
        let message = ask("s-7", json!({"sent": gone}));
        assert_eq!(
            handle(
                &mobile,
                1,
                &phone_id,
                &message,
                &mut open,
                &frames,
                &projection
            )
            .await,
            None
        );
        let result = loop {
            let frame = next().await;
            if frame["request_id"] == json!("s-7") {
                break frame;
            }
        };
        assert_eq!(
            (&result["type"], &result["state"]),
            (&json!("look_result"), &json!("not_found"))
        );

        let notes_stage = "22222222-2222-4222-8222-222222222222";
        let binary_stage = "33333333-3333-4333-8333-333333333333";
        upload(&mobile, 7, notes_stage, "notes.md", "# 메모".as_bytes());
        upload(&mobile, 7, binary_stage, "data.bin", &[0, 1, 2, 0xff]);
        mobile
            .attachments()
            .commit_named(&[notes_stage.to_owned(), binary_stage.to_owned()], &[])
            .unwrap();
        let mut answer_to = async |request: &str, name: String| {
            let message = ask(request, json!({"sent": name}));
            assert_eq!(
                handle(
                    &mobile,
                    1,
                    &phone_id,
                    &message,
                    &mut open,
                    &frames,
                    &projection
                )
                .await,
                None
            );
            loop {
                let frame = next().await;
                if frame["request_id"] == json!(request) {
                    break frame;
                }
            }
        };
        let head = answer_to("s-9", format!("{notes_stage}-notes.md")).await;
        assert_eq!(
            (&head["type"], &head["mode"], &head["size"]),
            (
                &json!("look_head"),
                &json!("markdown"),
                &json!("# 메모".len())
            )
        );
        let named = answer_to("s-10", format!("{binary_stage}-data.bin")).await;
        assert_eq!(
            (&named["type"], &named["state"]),
            (&json!("look_result"), &json!("other"))
        );
        // A text past the cap is its first part, said cut, as a View's
        // document is; never refused as too large.
        let long_stage = "44444444-4444-4444-8444-444444444444";
        let long = vec![b'a'; super::super::looks::TEXT_CAP as usize + 1];
        upload(&mobile, 7, long_stage, "holder.log", &long);
        mobile
            .attachments()
            .commit_named(&[long_stage.to_owned()], &[])
            .unwrap();
        let head = answer_to("s-15", format!("{long_stage}-holder.log")).await;
        assert_eq!(
            (
                &head["type"],
                &head["mode"],
                &head["truncated"],
                &head["total"]
            ),
            (
                &json!("look_head"),
                &json!("text"),
                &json!(true),
                &json!(long.len())
            )
        );
        mobile.shutdown().await;
    }

    /// A phone on one road, as its own end of the encrypted session.
    struct Line {
        phone: hide_relay_protocol::noise::Session,
        incoming: mpsc::Sender<Vec<u8>>,
        outgoing: mpsc::Receiver<super::super::relay::Output>,
        task: tokio::task::JoinHandle<()>,
        received: u64,
        /// What the relay counts of what this computer handed over.
        relayed: u64,
    }

    impl Drop for Line {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    impl Line {
        /// Connects over `road` with `asks` in the first frame, confirming
        /// every message only as [`Self::confirm`] says so.
        fn connect(
            mobile: &Arc<Mobile>,
            credential: &str,
            id: u32,
            road: Road,
            asks: Value,
        ) -> Self {
            use hide_relay_protocol::noise::{NoiseKeypair, Session};
            let key = NoiseKeypair::generate().unwrap();
            let mut responder = Session::responder(&key, id).unwrap();
            let mut phone = Session::initiator(&key.public_key(), id).unwrap();
            responder
                .read_handshake(&phone.write_handshake().unwrap())
                .unwrap();
            phone
                .read_handshake(&responder.write_handshake().unwrap())
                .unwrap();
            let (incoming, rx) = mpsc::channel(8);
            let (tx, outgoing) = mpsc::channel(32);
            let mut first = json!({"client_kind": "phone", "token": credential, "acks": true});
            first
                .as_object_mut()
                .unwrap()
                .extend(asks.as_object().unwrap().clone());
            let task = tokio::spawn(serve_socket(
                Socket::new(responder, rx, tx, id, road),
                first,
                Arc::clone(mobile),
                u64::from(id),
                String::new(),
            ));
            Self {
                phone,
                incoming,
                outgoing,
                task,
                received: 0,
                relayed: 0,
            }
        }

        async fn say(&mut self, message: Value) {
            for frame in self
                .phone
                .send_message(message.to_string().as_bytes())
                .unwrap()
            {
                self.incoming.send(frame).await.unwrap();
            }
        }

        /// The next message, or none once this computer hands over nothing
        /// more before the phone confirms what it has.
        async fn next(&mut self) -> Option<Value> {
            self.next_within(Duration::from_millis(500)).await
        }

        async fn next_within(&mut self, wait: Duration) -> Option<Value> {
            loop {
                let handed = tokio::time::timeout(wait, self.outgoing.recv()).await;
                let Ok(handed) = handed else { return None };
                let Some(super::super::relay::Output::Frame { bytes, .. }) = handed else {
                    panic!("the connection ended");
                };
                self.relayed += bytes.len() as u64;
                if let Some(plain) = self.phone.recv_message(&bytes, 0).unwrap() {
                    self.received += 1;
                    return Some(serde_json::from_slice(&plain).unwrap());
                }
            }
        }

        async fn confirm(&mut self, received: u64) {
            self.say(json!({"type": "ack", "received": received})).await;
        }

        /// Reads and confirms until a message `wanted` takes.
        async fn until(&mut self, wanted: impl Fn(&Value) -> bool) -> Value {
            for _ in 0..1_000 {
                if let Some(frame) = self.next().await {
                    self.confirm(self.received).await;
                    if wanted(&frame) {
                        return frame;
                    }
                }
            }
            panic!("nothing the phone waited for came");
        }
    }

    /// A paired phone's credential, and a kept picture of `size` bytes it
    /// may ask for by the name answered.
    fn with_sent_picture(mobile: &Arc<Mobile>, size: usize) -> (String, String) {
        let code = {
            let mut inner = mobile.lock();
            inner.phones.new_code(super::super::now_ms());
            inner.phones.code().unwrap().0.to_owned()
        };
        let (_, credential) = mobile.pair(&code, "Phone").unwrap();
        let stage = "01234567-0123-4123-8123-0123456789ab";
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        png.resize(size, 7);
        upload(mobile, 7, stage, "a.png", &png);
        mobile
            .attachments()
            .commit_named(&[stage.to_owned()], &[])
            .unwrap();
        (credential, format!("{stage}-a.png"))
    }

    /// What a phone's count of all it has out rests on
    /// (`relay::INBOUND_QUEUE`): the answer to a `ping` or an upload frame
    /// leaves only once every message sent before that frame was taken from
    /// the queue, one that waits for the core included. The relay hands a
    /// phone's frames on in their order, so its own places are free by then.
    #[tokio::test]
    async fn an_answer_says_that_all_sent_before_was_read() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile(directory.path(), &gate);
        let (credential, _) = with_sent_picture(&mobile, 64);
        let mut line = Line::connect(&mobile, &credential, 1, Road::Relay, json!({}));
        line.until(|frame| frame["type"] == "notices").await;
        let stage = "11111111-0123-4123-8123-0123456789ab";
        let begin = json!({"type": "attach_begin", "stage": stage, "name": "a.jpg", "size": 1});
        for (last, answer) in [
            (json!({"type": "ping", "id": 7}), "pong"),
            (begin, "attach_ack"),
        ] {
            while line.next().await.is_some() {
                line.confirm(line.received).await;
            }
            let places = line.incoming.max_capacity();
            assert_eq!(line.incoming.capacity(), places, "all is read");
            // Put there with nothing awaited between them, so the phone's
            // loop, on this one thread, finds the queue full.
            let mut burst = vec![json!({"type": "thread_looks", "thread": 1})];
            burst.resize(places - 1, json!({"type": "more"}));
            burst.push(last);
            for message in burst {
                for frame in line
                    .phone
                    .send_message(message.to_string().as_bytes())
                    .unwrap()
                {
                    line.incoming.try_send(frame).unwrap();
                }
            }
            assert_eq!(line.incoming.capacity(), 0, "all wait to be read");
            while line.next().await.expect("the answer")["type"] != answer {}
            assert_eq!(line.incoming.capacity(), line.incoming.max_capacity());
            line.confirm(line.received).await;
        }
        mobile.shutdown().await;
    }

    /// A View being sent never holds up a frame of anything else: with a
    /// large one under way to a phone that reads slowly, what the open
    /// conversation's agent asks and a list that changes each leave before
    /// any more of the View, behind only what the window already held.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_large_view_lets_every_other_frame_go_first() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile(directory.path(), &gate);
        let (credential, name) = with_sent_picture(&mobile, 3 * 1024 * 1024);
        let asks = |demand: &str, at: u64| {
            mobile
                .projection
                .send_replace(Arc::new(asking_projection(demand, at)));
        };
        asks("none", 1);
        let mut line = Line::connect(&mobile, &credential, 1, Road::Relay, json!({}));
        line.until(|frame| frame["type"] == "notices").await;
        line.say(json!({"type": "open", "device_id": "test-node", "pane_id": "w1:p1", "view": "terminal"}))
            .await;
        line.until(|frame| frame["type"] == "ask").await;
        line.say(json!({"type": "still_open", "request_id": "r-1", "sent": name}))
            .await;
        // The phone confirms nothing: the window fills with the View.
        while line.next().await.is_some() {}
        let mut viewed = 0;
        for (turn, wanted) in ["ask", "meta", "ask"].into_iter().enumerate() {
            // The window is full and the change stands before the phone
            // reads on; the detail tells an ask at its next look.
            if wanted == "ask" {
                asks("approval", 2 + turn as u64);
            } else {
                let always = json!({
                    "schema_version": 2, "kind": "mobile_push_mode", "payload": {"mode": "always"},
                });
                mobile.handle_event(0, &always).unwrap();
            }
            while line.next_within(DETAIL_INTERVAL * 2).await.is_some() {}
            line.confirm(line.received).await;
            // At most the one frame of the View already first in line.
            let mut before = 0;
            loop {
                let frame = line.next().await.expect("the change");
                if frame["type"] == wanted {
                    break;
                }
                before += usize::from(looks::is_content(&frame));
            }
            assert!(before <= 1, "{before} frames of the View before {wanted}");
            viewed += before;
            while line.next().await.is_some() {}
        }
        assert!(viewed > 0, "the View was under way all along");
        line.confirm(line.received).await;
        // The View still arrives whole.
        line.until(|frame| frame["type"] == "look_end").await;
        mobile.shutdown().await;
    }

    /// Each return to the conversation is answered, one right after the
    /// terminal was shown too, where the detail finds the view unchanged.
    #[test]
    fn a_return_to_the_conversation_is_counted_and_the_terminal_is_not() {
        let mut ask = Ask {
            view: View::Conversation,
            lines: 1,
            returns: 0,
        };
        assert!(ask.show(View::Terminal));
        assert!(!ask.show(View::Terminal));
        assert_eq!(ask.returns, 0);
        assert!(ask.show(View::Conversation));
        assert_eq!((ask.view, ask.returns), (View::Conversation, 1));
        assert!(ask.show(View::Terminal) && ask.show(View::Conversation));
        assert_eq!(ask.returns, 2);
    }

    #[test]
    fn a_find_is_a_term_a_hit_by_its_place_or_its_end() {
        let ask = |message: Value| FindAsk::of(&message);
        assert_eq!(
            ask(json!({"term": "expiry "})),
            Some(FindAsk::Search("expiry ".to_owned()))
        );
        assert_eq!(ask(json!({"term": " "})), Some(FindAsk::Over));
        assert_eq!(ask(json!({"show": 3})), Some(FindAsk::Show(3)));
        assert_eq!(ask(json!({"latest": true})), Some(FindAsk::Latest));
        for refused in [
            json!({}),
            json!({"show": 0}),
            json!({"show": -1}),
            json!({"term": 1}),
            json!({"term": "a", "show": 1}),
        ] {
            assert_eq!(ask(refused.clone()), None, "{refused}");
        }
    }

    /// Keys a pane did not take are told on the phone that has that pane
    /// open, once, by the kinds of the desktop's input-lost notice; another
    /// pane's, and another failure of the pane, are not.
    #[tokio::test(flavor = "multi_thread")]
    async fn keys_lost_are_told_on_the_phone_with_their_pane_open() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile(directory.path(), &gate);
        let (credential, _) = with_sent_picture(&mobile, 64);
        mobile
            .projection
            .send_replace(Arc::new(asking_projection("none", 1)));
        let lost = |pane: &str, kind: &str, at: u64| {
            mobile.publish_keys_lost(&json!({"status": {"last_error": {
                "kind": kind, "message": "", "retryable": true, "occurred_at": at, "pane_id": pane,
            }}}));
        };
        lost("w1:p1", "terminal.input_discarded", 1);
        let mut line = Line::connect(&mobile, &credential, 1, Road::Relay, json!({}));
        line.until(|frame| frame["type"] == "notices").await;
        line.say(json!({"type": "open", "device_id": "test-node", "pane_id": "w1:p1", "view": "terminal"}))
            .await;
        line.until(|frame| frame["type"] == "ask").await;
        let told = std::cell::RefCell::new(Vec::new());
        let keep = |frame: &Value| {
            if frame["type"] == "input_lost" {
                told.borrow_mut().push(frame.clone());
            }
        };
        for (at, pane, kind) in [
            (2, "w1:p9", "terminal.input_discarded"),
            (3, "w1:p1", "terminal.close_pending"),
            (4, "w1:p1", "terminal.input_overflow"),
        ] {
            lost(pane, kind, at);
            lost(pane, kind, at);
            line.say(json!({"type": "ping", "id": at})).await;
            line.until(|frame| {
                keep(frame);
                frame["type"] == "pong"
            })
            .await;
        }
        // The last of them may leave behind the answer to its ping.
        while let Some(frame) = line.next().await {
            keep(&frame);
        }
        assert_eq!(
            told.into_inner(),
            [json!({
                "type": "input_lost", "device_id": "test-node", "pane_id": "w1:p1",
                "kind": "terminal.input_overflow",
            })]
        );
        mobile.shutdown().await;
    }

    /// The Views' share of the relay's day spent: a View that does not fit
    /// is answered with when it will and none of it is sent, one that fits
    /// still goes, and the rest of the connection goes on. A phone on the
    /// direct road is held by none of it, and what is counted is what the
    /// relay counts.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_spent_day_stops_the_views_of_the_relay_and_nothing_else() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile(directory.path(), &gate);
        let size = 1024 * 1024;
        let (credential, name) = with_sent_picture(&mobile, size);
        let ask = |id: &str| json!({"type": "still_open", "request_id": id, "sent": name});
        let ended = |frame: &Value| frame["type"] == "look_end" || frame["type"] == "look_result";
        let left = |bytes: u64| {
            mobile
                .look_budget()
                .room_for(super::super::now_ms(), bytes)
                .is_ok()
        };
        let day = super::super::look_budget::DAY_BYTES;

        let mut relay = Line::connect(&mobile, &credential, 1, Road::Relay, json!({}));
        relay.until(|frame| frame["type"] == "notices").await;
        assert!(left(day), "the lists spend nothing of the Views' share");
        let before = relay.relayed;
        relay.say(ask("r-1")).await;
        assert_eq!(relay.until(ended).await["type"], "look_end");
        // The head to the end is all that was relayed meanwhile.
        let spent = relay.relayed - before;
        assert!(spent > size as u64);
        assert!(left(day - spent) && !left(day - spent + 1), "{spent}");

        // Less is left than the picture takes.
        let _ = mobile
            .look_budget()
            .charge(super::super::now_ms(), day - spent - size as u64);
        relay.say(ask("r-2")).await;
        let answer = relay.until(|frame| frame["request_id"] == "r-2").await;
        assert_eq!(
            (&answer["type"], &answer["state"]),
            (&json!("look_result"), &json!("budget_spent"))
        );
        assert!(answer["opens_at"].as_u64().unwrap() > super::super::now_ms());

        // The conversation's connection stands: a request is answered and a
        // list that changed arrives.
        relay.say(json!({"type": "ping", "id": 9})).await;
        relay.until(|frame| frame["type"] == "pong").await;
        let change =
            json!({"schema_version": 2, "kind": "mobile_push_mode", "payload": {"mode": "always"}});
        mobile.handle_event(0, &change).unwrap();
        relay
            .until(|frame| frame["type"] == "meta" && frame["push_mode"] == "always")
            .await;

        let mut direct = Line::connect(&mobile, &credential, 2, Road::Direct, json!({}));
        direct.until(|frame| frame["type"] == "notices").await;
        direct.say(ask("r-3")).await;
        assert_eq!(direct.until(ended).await["type"], "look_end");
        assert!(left(size as u64), "the direct road spends nothing");
        mobile.shutdown().await;
    }

    /// The agents' usage goes only to a phone that says it shows it, and the
    /// core is told to read it only while one is connected.
    #[tokio::test(flavor = "multi_thread")]
    async fn usage_is_sent_to_a_phone_that_asks_and_only_while_it_is_connected() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = super::super::test_mobile(directory.path(), &gate);
        let (credential, _) = with_sent_picture(&mobile, 64);
        let options = serde_json::from_value(json!({
            "schema_version": 2, "node_id": "test-node", "app_state_path": ""
        }))
        .unwrap();
        let snapshot = hide_core::Snapshot::initial(&options);
        let rest = hide_core::RestSections::capture(&snapshot, None, 1);
        mobile.publish_usage(PhoneUsage::project(&snapshot.usage, &rest, "test-node"));

        // The usage is the last of the first lists, so what comes after them
        // for an older phone is the next thing asked.
        let mut older = Line::connect(&mobile, &credential, 1, Road::Relay, json!({}));
        older.say(json!({"type": "ping", "id": 1})).await;
        let sent = std::cell::RefCell::new(Vec::new());
        older
            .until(|frame| {
                sent.borrow_mut().push(frame["type"].clone());
                frame["type"] == "pong"
            })
            .await;
        while let Some(frame) = older.next().await {
            sent.borrow_mut().push(frame["type"].clone());
        }
        let sent = sent.into_inner();
        assert!(sent.contains(&json!("notices")), "{sent:?}");
        assert!(!sent.contains(&json!("usage")), "{sent:?}");
        assert!(!mobile.usage_announced());

        let mut line = Line::connect(&mobile, &credential, 2, Road::Relay, json!({"usage": true}));
        let usage = line.until(|frame| frame["type"] == "usage").await;
        assert!(usage["preferences"]["pinned"].is_array(), "{usage}");
        assert!(!usage["agents"].as_array().unwrap().is_empty(), "{usage}");
        assert!(mobile.usage_announced());
        // Its session over, no phone shows it any more.
        line.task.abort();
        let _ = (&mut line.task).await;
        assert!(!mobile.usage_announced());
        mobile.shutdown().await;
    }

    fn upload(mobile: &Mobile, connection: u64, stage: &str, name: &str, bytes: &[u8]) {
        let frame = |kind: &str, fields: Value| {
            let mut frame = json!({"type": kind, "stage": stage});
            frame
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            super::super::uploads::handle(mobile.attachments(), connection, "phone", kind, &frame)
                .unwrap()
        };
        use base64::Engine as _;
        assert_eq!(
            frame("attach_begin", json!({"name": name, "size": bytes.len()}))["begun"],
            json!(true)
        );
        // In chunks of the phone's own size, as a phone sends a file.
        for (seq, part) in bytes.chunks(super::super::uploads::CHUNK).enumerate() {
            let data = base64::engine::general_purpose::STANDARD.encode(part);
            assert_eq!(
                frame("attach_chunk", json!({"seq": seq, "data": data}))["seq"],
                json!(seq)
            );
        }
        assert_eq!(frame("attach_end", json!({}))["done"], json!(true));
    }

    /// A reply that attaches files types each one's path, quoted in the
    /// order the phone named them, before its words, as the desktop
    /// conversation's input does; the same reply again on its connection
    /// types the same paths, and another connection cannot name them.
    #[tokio::test]
    async fn a_reply_types_its_uploaded_files_paths_before_its_words() {
        let directory = tempfile::tempdir().unwrap();
        let gate = Arc::new(hide_core::input_gate::PaneInputGate::default());
        let mobile = mobile_with(directory.path(), &gate);
        let shot = "01234567-0123-4123-8123-0123456789ab".to_owned();
        let log = "11111111-1111-4111-8111-111111111111".to_owned();
        upload(&mobile, 7, &shot, "screen.jpg", b"jpeg");
        upload(&mobile, 7, &log, "holder.log", b"log lines");
        let stages = vec![shot.clone(), log.clone()];
        let worker = Arc::clone(&mobile);
        let words = tokio::task::spawn_blocking(move || {
            attached_words(&worker, 7, "test-node", "차이 나는 부분 봐 줘.", &stages)
        })
        .await
        .unwrap()
        .unwrap();
        let folder = directory.path().join("state").join("attachments");
        // Quoted as a terminal attachment pastes a path, which this system
        // spells.
        let quoted = |stage: &str, name: &str| {
            let path = folder.join(format!("{stage}-{name}"));
            format!("\"{}\"", path.display())
        };
        assert_eq!(
            words,
            format!(
                "{} {} 차이 나는 부분 봐 줘.",
                quoted(&shot, "screen.jpg"),
                quoted(&log, "holder.log")
            )
        );
        let again = Arc::clone(&mobile);
        let stages = vec![shot.clone(), log.clone()];
        let retried = tokio::task::spawn_blocking(move || {
            (
                attached_words(&again, 7, "test-node", "차이 나는 부분 봐 줘.", &stages),
                attached_words(&again, 8, "test-node", "", &stages),
            )
        })
        .await
        .unwrap();
        assert_eq!(retried.0.as_deref(), Ok(words.as_str()));
        assert_eq!(retried.1, Err("attachment_lost"));
    }

    /// A reply's files are named by the stages the phone made, at most as
    /// many as one input attaches, each once, and only words carry them.
    #[test]
    fn a_replys_stages_are_checked_before_anything_is_written() {
        let stage = |n: usize| format!("{n:08}-0123-4123-8123-0123456789ab");
        assert_eq!(stages_of(&json!({})), Ok(Vec::new()));
        assert_eq!(
            stages_of(&json!({"stages": [stage(1)]})),
            Ok(vec![stage(1)])
        );
        assert_eq!(
            stages_of(&json!({"stages": ["../x"]})),
            Err("invalid_request")
        );
        assert_eq!(stages_of(&json!({"stages": "x"})), Err("invalid_request"));
        assert_eq!(
            stages_of(&json!({"stages": [stage(1), stage(1)]})),
            Err("invalid_request")
        );
        let nine: Vec<String> = (0..=operator_input::MAX_FILES).map(stage).collect();
        assert_eq!(stages_of(&json!({"stages": nine})), Err("too_many_files"));
    }
}
