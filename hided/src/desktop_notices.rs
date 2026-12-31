//! The computers' side of the one notifier (`notifier.rs`, mission-126):
//! where a notice of this machine's work shows on a computer, and what each
//! computer told of its seat.
//!
//! The notifier judges what rings and what is withdrawn; this module takes
//! a ring to its one place (`hide_core::notice_place`, PRD
//! device-connect-iroh D-60, D-78): this machine's windows while someone
//! uses it and a window here has notifications on, else the computer in use
//! that may open this machine, handed over on the `core` stream
//! (`peer_core`), which says whether it showed it, else the phones. One that
//! says no, or nothing within `notice_place::TAKEN_WITHIN`, is at no seat
//! until it tells its seat again, and the notice goes to the place that is
//! next then (B71). A computer that is on and not in use gets none (B59),
//! and the phones rest exactly while a computer is the place. Whether a
//! notification shows, and in what words, is the desktop host's and the
//! window's to decide (D-10, B39).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use hide_core::agent_state::phone::AgentKey;
use hide_core::agent_state::push::{LineKind, Notice};
use hide_core::notice_place::{self, COMPUTER_WINS_WITHIN, Peer, Place, Seat, TAKEN_WITHIN};
use hide_core::recover::lock;
use hide_peer::protocol::core::{self as wire, CoreMessage};

use crate::notifier::{Recipient, Ring};
use serde_json::{Value, json};
use tokio::sync::{Notify, broadcast, watch};

use crate::demand::ObservationDemand;

/// Frames a window may fall behind by before it misses one; a missed frame
/// costs one notification, never a wrong one.
const FRAME_BACKLOG: usize = 16;

/// The computers whose seat this machine holds at once: the connected ones
/// that may open it. One more is refused and recorded.
pub(crate) const MAX_COMPUTERS: usize = 16;

/// The notices handed to other computers this machine remembers at once,
/// waiting for their answer or shown there. Past it a new one is not
/// handed over and goes to the phones.
pub(crate) const MAX_HANDED: usize = 256;

/// A seat that reads as it did is told again only after this long: a
/// computer in use says so when input resumes after a pause and never per
/// input (D-60, the desktop host's five-second rule).
const SEAT_PAUSE: Duration = Duration::from_secs(5);

/// What a window words of a notice another machine handed over (the
/// `agent_notice` frame, `contracts/hided-ws.schema.json`): the status
/// codes it knows and the longest detail it takes. A code a later build of
/// that machine sends beyond them is left out and the window says the
/// section; a longer detail is cut.
const STATUS_CODES: [&str; 16] = [
    "error",
    "question",
    "approval",
    "working",
    "done",
    "idle",
    "unknown",
    "starting",
    "waiting",
    "unfinished",
    "stopped",
    "attached",
    "sleeping",
    "waking",
    "sleep_failed",
    "look",
];
const DETAIL_CHARS: usize = 80;

/// Where another computer is written to: its `core` stream.
pub trait Computers: Send + Sync {
    /// Whether `message` was handed to the stream of the computer under
    /// `key`; false when it has none now or the stream is full.
    fn tell(&self, key: &str, message: CoreMessage) -> bool;

    /// Whether the computer under `key` reads a notice of a line no agent
    /// row carries and a batch (`hello::NOTICE_LINES`); one that does not
    /// is handed an agent's line alone, as before.
    fn reads_lines(&self, key: &str) -> bool;

    fn reads_state(&self, _key: &str) -> bool {
        false
    }
}

pub struct DesktopNotices {
    /// The desktop windows whose switch is on.
    demand: ObservationDemand,
    wanted: AtomicBool,
    computer_use: Mutex<ComputerUse>,
    resting: AtomicBool,
    frames: broadcast::Sender<Arc<str>>,
    /// Set once, before a machine connects.
    computers: OnceLock<Arc<dyn Computers>>,
    /// Taken after `computer_use`, never before it.
    handed: Mutex<Handed>,
    /// The current per-peer sets. The notifier holds the publication lock
    /// through placement so a queued ring reads the set that includes it.
    peer_notices: Mutex<watch::Sender<PeerNotices>>,
    received_peer_notices: Mutex<BTreeMap<String, Arc<str>>>,

    /// Counts the changes of this computer's seat worth telling.
    seat_moves: watch::Sender<u64>,
    /// Wakes the follower that judges: a computer that may open this
    /// machine came or went, one became the place, or a notice handed to one
    /// is the next place's.
    judge: Notify,
}

pub type PeerNotices = BTreeMap<String, Vec<String>>;

/// Only receipt times on this daemon, never a clock supplied by a phone or
/// by another computer. The existing one-second host poll cannot order
/// inputs within one second: the computer wins that interval so the
/// ambiguous case stays quiet.
#[derive(Default)]
struct ComputerUse {
    /// The desktop hosts that say someone sits here.
    hosts: HashSet<u64>,
    /// Whether someone does, as the hosts' last report said it; none before
    /// one. A host that leaves says nothing.
    sits: Option<bool>,
    computer: Option<Instant>,
    phone: Option<Instant>,
    /// What each computer that may open this machine last told of its
    /// seat, and when it arrived.
    peers: HashMap<String, (Seat, Instant)>,
    /// What this machine last told of its own seat, and when.
    told: Option<(SeatKind, Instant)>,
}

/// What of a seat decides where a notice goes: in use, shows the
/// operator's turn, and a phone acted after the last input.
type SeatKind = (bool, bool, bool);

impl ComputerUse {
    /// This machine's seat as the place rule reads it: lengths of time
    /// measured back from `now`, or from the latest receipt when that is
    /// later, so two receipts are never compared through a clamped zero.
    fn seat(&self, shows: bool, now: Instant) -> Seat {
        let now = [Some(now), self.computer, self.phone]
            .into_iter()
            .flatten()
            .max()
            .unwrap_or(now);
        let ago = |at: Instant| now.saturating_duration_since(at);
        Seat {
            input: (!self.hosts.is_empty()).then(|| self.computer.map_or(Duration::ZERO, ago)),
            shows,
            phone: self.phone.map(ago),
        }
    }

    /// The places a notification made at `now` is tried at, with a phone
    /// counted as paired: whether one is, is the phone side's to know. What
    /// another computer told is as much older as the time since it arrived.
    fn places(&self, shows: bool, now: Instant) -> Vec<Place> {
        let peers: Vec<Peer> = self
            .peers
            .iter()
            .map(|(key, (seat, at))| {
                let since = now.saturating_duration_since(*at);
                Peer {
                    key: key.clone(),
                    seat: Seat {
                        input: seat.input.map(|input| input.saturating_add(since)),
                        shows: seat.shows,
                        phone: seat.phone.map(|phone| phone.saturating_add(since)),
                    },
                }
            })
            .collect();
        notice_place::places(self.seat(shows, now), &peers, true)
    }

    /// The computer under `key` is at no seat until it tells its seat again.
    fn unseat(&mut self, key: &str) {
        if let Some((seat, _)) = self.peers.get_mut(key) {
            seat.input = None;
        }
    }
}

/// The notices handed to other computers.
#[derive(Default)]
struct Handed {
    next: u64,
    /// Sent to a computer that has not said yet whether it showed it.
    waiting: HashMap<u64, Waiting>,
    /// Shown by a computer, counted against the standing handoff cap.
    shown: HashMap<AgentKey, String>,
}

struct Waiting {
    key: String,
    /// The ring as it was placed, what it is handed on as if not taken.
    ring: Ring,
    /// When the ring was placed, which its age was read at.
    at: Instant,
    due: Instant,
    /// The computer said it did not show it; one that says nothing may have.
    refused: bool,
}

/// Where one ring went first.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Placed {
    /// This machine's windows were sent its frame.
    Here,
    /// Handed to the computer under this connection id, which has not said
    /// yet whether it showed it.
    Computer {
        key: String,
        tag: String,
        reads_state: bool,
    },
    /// No computer takes it: it is the phones', or nobody's while none is
    /// paired, which is the phone side's to know.
    Phone,
    /// A computer is in use, but none could be handed it (each it may be
    /// handed holds `MAX_HANDED` already): it is the phones' though they
    /// rest (PRD device-connect-iroh B71).
    Fell,
}

impl Default for DesktopNotices {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopNotices {
    pub fn new() -> Self {
        Self {
            demand: ObservationDemand::default(),
            wanted: AtomicBool::new(false),
            computer_use: Mutex::default(),
            resting: AtomicBool::new(false),
            frames: broadcast::channel(FRAME_BACKLOG).0,
            computers: OnceLock::new(),
            handed: Mutex::default(),
            peer_notices: Mutex::new(watch::channel(BTreeMap::new()).0),
            received_peer_notices: Mutex::default(),
            seat_moves: watch::channel(0).0,
            judge: Notify::new(),
        }
    }

    fn handed(&self) -> std::sync::MutexGuard<'_, Handed> {
        self.handed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn peer_notices(&self) -> std::sync::MutexGuard<'_, watch::Sender<PeerNotices>> {
        self.peer_notices
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn publish_peers(
        writer: &watch::Sender<PeerNotices>,
        sets: &BTreeMap<Recipient, Vec<String>>,
    ) {
        let next: PeerNotices = sets
            .iter()
            .filter_map(|(to, tags)| {
                let Recipient::Peer(key) = to else {
                    return None;
                };
                Some((key.clone(), tags.clone()))
            })
            .collect();
        writer.send_if_modified(|current| {
            if *current == next {
                return false;
            }
            *current = next;
            true
        });
    }

    /// One desktop window says whether its switch is on. True when the
    /// windows as a whole just turned it on, so the follower must wake.
    pub fn set(&self, connection: u64, wanted: bool) -> bool {
        self.demand.set(connection, wanted, |on| self.turned(on)) == Some(true)
    }

    /// A host reports a use transition, connection replay, or input resumed
    /// after a five-second pause. No per-keystroke work or snapshot publish.
    /// Whether anyone sits at this machine now, when that changed: the core's
    /// to look by (`computer_use`).
    pub fn activity(&self, connection: u64, in_use: bool) -> Option<bool> {
        self.activity_at(connection, in_use, Instant::now())
    }

    pub(crate) fn activity_at(&self, connection: u64, in_use: bool, at: Instant) -> Option<bool> {
        let mut use_state = lock(&self.computer_use);
        if in_use {
            use_state.hosts.insert(connection);
            use_state.computer = Some(use_state.computer.map_or(at, |old| old.max(at)));
        } else {
            use_state.hosts.remove(&connection);
        }
        self.seat_changed(&mut use_state, at);
        let sits = !use_state.hosts.is_empty();
        (use_state.sits.replace(sits) != Some(sits)).then_some(sits)
    }

    /// Called only for a newly accepted phone action, including a device pane.
    pub fn phone_input(&self, at: Instant) {
        let mut use_state = lock(&self.computer_use);
        use_state.phone = Some(use_state.phone.map_or(at, |old| old.max(at)));
        self.seat_changed(&mut use_state, at);
    }

    /// This machine's seat moved: the phones' rest follows, and the
    /// machines this computer may open are told when it reads differently
    /// or [`SEAT_PAUSE`] passed since they were.
    fn seat_changed(&self, use_state: &mut ComputerUse, now: Instant) {
        self.update_rest(use_state, now);
        let seat = use_state.seat(self.wanted(), now);
        let phone_later = match (seat.input, seat.phone) {
            (Some(input), Some(phone)) => input > phone + COMPUTER_WINS_WITHIN,
            (None, phone) => phone.is_some(),
            (Some(_), None) => false,
        };
        let kind = (seat.input.is_some(), seat.shows, phone_later);
        if use_state.told.is_some_and(|(told, at)| {
            told == kind && now.saturating_duration_since(at) < SEAT_PAUSE
        }) {
            return;
        }
        use_state.told = Some((kind, now));
        self.seat_moves.send_modify(|moves| *moves += 1);
    }

    /// The phones rest while a computer whose window shows the operator's
    /// turn is the place (`notice_place::phone_rests`). One that becomes it
    /// wakes the follower, which may hold a line that waits for a place.
    fn update_rest(&self, use_state: &ComputerUse, now: Instant) {
        let shows = self.wanted();
        let resting = notice_place::phone_rests(&use_state.places(shows, now));
        if self.resting.swap(resting, Ordering::SeqCst) != resting {
            hide_core::diagnostic!(json!({
                "component": "mobile_push", "kind": "phone.rest_changed", "resting": resting,
            }));
            if resting {
                self.judge.notify_one();
            }
        }
    }

    /// Whether a notification made now goes to this machine's windows: a
    /// window has notifications on and this computer is the place.
    fn takes_here(&self) -> bool {
        let use_state = lock(&self.computer_use);
        use_state.places(self.wanted(), Instant::now()).first() == Some(&Place::Here)
    }

    /// Resting must leave at least one desktop able to announce a person's turn.
    pub fn rests_phone(&self) -> bool {
        self.resting.load(Ordering::SeqCst)
    }

    /// A closed window takes its demand with it.
    pub fn release(&self, connection: u64) {
        self.demand.release(connection, |on| self.turned(on));
        let mut use_state = lock(&self.computer_use);
        use_state.hosts.remove(&connection);
        self.seat_changed(&mut use_state, Instant::now());
    }

    /// The windows' switch turned: this computer's seat shows notices or not.
    fn turned(&self, on: bool) {
        self.wanted.store(on, Ordering::SeqCst);
        {
            let mut use_state = lock(&self.computer_use);
            self.seat_changed(&mut use_state, Instant::now());
        }
        hide_core::diagnostic!(json!({
            "component": "desktop_notices", "kind": "desktop_notices.demand", "on": on,
        }));
    }

    pub fn wanted(&self) -> bool {
        self.wanted.load(Ordering::SeqCst)
    }

    /// Whether this machine holds the seat of a computer that may open it.
    pub(crate) fn has_computers(&self) -> bool {
        !lock(&self.computer_use).peers.is_empty()
    }

    /// Whether a computer could show a notice of this machine's work: a
    /// window here has the switch on, or a computer that may open this
    /// machine is connected. The follower reads the core while it holds.
    pub fn judging(&self) -> bool {
        self.wanted() || self.has_computers()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<str>> {
        self.frames.subscribe()
    }

    /// Completes when the follower has something new to judge.
    pub async fn judge_wanted(&self) {
        self.judge.notified().await;
    }

    /// Where the other computers are written to. Called once, at start.
    pub fn set_computers(&self, computers: Arc<dyn Computers>) {
        let _ = self.computers.set(computers);
    }

    fn tell(&self, key: &str, message: CoreMessage) -> bool {
        self.computers
            .get()
            .is_some_and(|computers| computers.tell(key, message))
    }

    /// This computer's seat as it tells the machines it may open.
    pub fn seat(&self) -> Seat {
        let use_state = lock(&self.computer_use);
        use_state.seat(self.wanted(), Instant::now())
    }

    /// Moves whenever [`Self::seat`] is worth telling again.
    pub fn seat_moves(&self) -> watch::Receiver<u64> {
        self.seat_moves.subscribe()
    }

    /// The computer under `key`, which may open this machine, told its seat.
    pub fn peer_seat(&self, key: &str, seat: Seat) {
        let now = Instant::now();
        let first = {
            let mut use_state = lock(&self.computer_use);
            if !use_state.peers.contains_key(key) && use_state.peers.len() >= MAX_COMPUTERS {
                hide_core::diagnostic!(json!({
                    "component": "desktop_notices", "kind": "desktop_notices.computers_capped",
                    "peer": key, "cap": MAX_COMPUTERS,
                }));
                return;
            }
            let first = use_state.peers.is_empty();
            use_state.peers.insert(key.to_owned(), (seat, now));
            self.update_rest(&use_state, now);
            first
        };
        if first {
            // The follower may have nothing to judge for until now.
            self.judge.notify_one();
        }
    }

    /// The computer under `key` may open this machine no longer, or left:
    /// what it was sent and has not answered is the next place's now.
    pub fn peer_gone(&self, key: &str) {
        let now = Instant::now();
        {
            let mut use_state = lock(&self.computer_use);
            if use_state.peers.remove(key).is_none() {
                return;
            }
            self.update_rest(&use_state, now);
            let mut handed = self.handed();
            for waiting in handed.waiting.values_mut() {
                if waiting.key == key {
                    waiting.due = now;
                }
            }
            handed.shown.retain(|_, computer| computer != key);
        };
        self.judge.notify_one();
    }

    /// Takes one ring to its one place now (D-60): this machine's windows as
    /// one frame, another computer on its stream, or the phones. A computer
    /// that cannot be written to is at no seat, and the place that is next
    /// then is tried. The ring's `lead` is what a computer that reads no
    /// batch or no line of its kind is handed instead.
    #[cfg(test)]
    pub fn ring(&self, ring: &Ring, at: Instant) -> Placed {
        self.route(ring, at, |_, _| true)
    }

    pub fn route(
        &self,
        ring: &Ring,
        at: Instant,
        admit: impl Fn(&AgentKey, &str) -> bool,
    ) -> Placed {
        let placed = {
            let mut use_state = lock(&self.computer_use);
            let mut handed = self.handed();
            let placed = self.place(&mut use_state, &mut handed, ring, at, at, &admit);
            self.update_rest(&use_state, at);
            placed
        };
        if placed == Placed::Here {
            self.frame(std::slice::from_ref(&ring.notice), &[]);
        }
        placed
    }

    /// Sends `notice` to the first place that takes it. The ring is spent
    /// either way: a notice this computer did not take is another place's,
    /// never shown here late.
    fn place(
        &self,
        use_state: &mut ComputerUse,
        handed: &mut Handed,
        ring: &Ring,
        rung: Instant,
        at: Instant,
        admit: &impl Fn(&AgentKey, &str) -> bool,
    ) -> Placed {
        let notice = &ring.notice;
        let record = |place: &str, peer: Option<&str>| {
            hide_core::diagnostic!(json!({
                "component": "desktop_notices", "kind": "desktop_notice.not_here",
                "line_id": crate::notifier::opaque(&notice.key), "place": place, "peer": peer,
            }));
        };
        loop {
            let key = match use_state.places(self.wanted(), at).into_iter().next() {
                Some(Place::Here) => return Placed::Here,
                Some(Place::Peer(key)) => key,
                Some(Place::Phone) | None => {
                    record("phone", None);
                    return Placed::Phone;
                }
            };
            let reads_lines = self
                .computers
                .get()
                .is_some_and(|computers| computers.reads_lines(&key));
            let Some(message) = wire_notice(notice, &ring.lead, reads_lines) else {
                // A computer of an older build cannot open this line: it is
                // at no seat for it, and the next place is tried.
                record("not_read", Some(&key));
                use_state.unseat(&key);
                continue;
            };
            let replacing = handed.shown.contains_key(&notice.key);
            if !admit(&notice.key, &key)
                || (!replacing && handed.waiting.len() + handed.shown.len() >= MAX_HANDED)
            {
                hide_core::diagnostic!(json!({
                    "component": "desktop_notices", "kind": "desktop_notice.handed_capped",
                    "line_id": crate::notifier::opaque(&notice.key), "cap": MAX_HANDED,
                }));
                return Placed::Fell;
            }
            let id = handed.next;
            handed.next += 1;
            let reads_state = self
                .computers
                .get()
                .is_some_and(|computers| computers.reads_state(&key));
            let tag = message.tag();
            if self.tell(
                &key,
                CoreMessage::Notice {
                    id,
                    notice: message,
                    notice_state: None,
                },
            ) {
                record("computer", Some(&key));
                handed.shown.remove(&notice.key);
                handed
                    .waiting
                    .retain(|_, waiting| waiting.ring.notice.key != notice.key);
                handed.waiting.insert(
                    id,
                    Waiting {
                        key: key.clone(),
                        ring: ring.clone(),
                        at: rung,
                        due: at + TAKEN_WITHIN,
                        refused: false,
                    },
                );
                return Placed::Computer {
                    key,
                    tag,
                    reads_state,
                };
            }
            use_state.unseat(&key);
        }
    }

    /// The computer under `key` said whether it showed notice `id`. One
    /// that did not is the next place's at the follower's next pass.
    pub fn answered(&self, key: &str, id: u64, taken: bool) {
        {
            let mut handed = self.handed();
            if handed
                .waiting
                .get(&id)
                .is_none_or(|waiting| waiting.key != key)
            {
                return;
            }
            if taken {
                if let Some(waiting) = handed.waiting.remove(&id) {
                    handed.shown.insert(waiting.ring.notice.key, waiting.key);
                }
                return;
            }
            if let Some(waiting) = handed.waiting.get_mut(&id) {
                waiting.due = Instant::now();
                waiting.refused = true;
            }
        }
        self.judge.notify_one();
    }

    /// When the next handed notice stops waiting for its answer.
    pub fn next_due(&self) -> Option<Instant> {
        self.handed()
            .waiting
            .values()
            .map(|waiting| waiting.due)
            .min()
    }

    pub fn awaits_notice(&self, key: &str, id: u64) -> bool {
        self.handed()
            .waiting
            .get(&id)
            .is_some_and(|waiting| waiting.key == key)
    }

    /// The handed notices whose computer did not say by `at` that it showed
    /// them (B71): that computer is at no seat until it tells its seat
    /// again, and each notice goes to the place that is next now. Returns
    /// each ring placed again, its age as of `at`, with where it went, for
    /// the caller to send a phone's and record every one. A notice whose
    /// line no longer `stands` in the list read this pass goes nowhere: the
    /// caller withdraws what left before it expires what was not taken.
    #[cfg(test)]
    pub fn expire(&self, at: Instant, stands: impl Fn(&AgentKey) -> bool) -> Vec<(Ring, Placed)> {
        let expired = self.expire_routed(at, stands, |_, _| true);
        expired
            .into_iter()
            .map(|(ring, placed, _)| (ring, placed))
            .collect()
    }

    /// [`Self::expire`], also with whether its computer said it did not show
    /// it.
    pub fn expire_routed(
        &self,
        at: Instant,
        stands: impl Fn(&AgentKey) -> bool,
        admit: impl Fn(&AgentKey, &str) -> bool,
    ) -> Vec<(Ring, Placed, bool)> {
        let mut here = Vec::new();
        let mut placed = Vec::new();
        {
            let mut use_state = lock(&self.computer_use);
            let mut handed = self.handed();
            let mut due: Vec<u64> = handed
                .waiting
                .iter()
                .filter(|(_, waiting)| waiting.due <= at)
                .map(|(id, _)| *id)
                .collect();
            if due.is_empty() {
                return Vec::new();
            }
            due.sort_unstable();
            for id in due {
                let Some(waiting) = handed.waiting.remove(&id) else {
                    continue;
                };
                hide_core::diagnostic!(json!({
                    "component": "desktop_notices", "kind": "desktop_notice.not_taken",
                    "line_id": crate::notifier::opaque(&waiting.ring.notice.key), "peer": waiting.key,
                }));
                use_state.unseat(&waiting.key);
                if !stands(&waiting.ring.notice.key) {
                    continue;
                }
                let place = self.place(
                    &mut use_state,
                    &mut handed,
                    &waiting.ring,
                    waiting.at,
                    at,
                    &admit,
                );
                if place == Placed::Here {
                    here.push(waiting.ring.notice.clone());
                }
                let mut ring = waiting.ring;
                ring.age = ring
                    .age
                    .map(|age| age.saturating_add(at.saturating_duration_since(waiting.at)));
                placed.push((ring, place, waiting.refused));
            }
            self.update_rest(&use_state, at);
        }
        self.frame(&here, &[]);
        placed
    }

    /// The notices under `keys` are over: this machine's windows close them,
    /// and none is waited on or placed again.
    pub fn withdraw_notices(&self, keys: &[AgentKey]) {
        if keys.is_empty() {
            return;
        }
        {
            let mut handed = self.handed();
            for key in keys {
                handed.shown.remove(key);
                handed
                    .waiting
                    .retain(|_, waiting| waiting.ring.notice.key != *key);
            }
        }
        self.frame(&[], keys);
    }

    /// An older computer can take an immediate, best-effort explicit clear.
    pub fn clear_legacy(&self, computer: &str, tags: Vec<String>) {
        if self
            .computers
            .get()
            .is_some_and(|computers| computers.reads_state(computer))
        {
            return;
        }
        for tags in tags.chunks(wire::MAX_CLEAR_TAGS) {
            self.tell(
                computer,
                CoreMessage::NoticeClear {
                    tags: tags.to_vec(),
                },
            );
        }
    }

    /// One `agent_notice` frame for this machine's windows.
    fn frame(&self, notices: &[Notice], clear: &[AgentKey]) {
        if notices.is_empty() && clear.is_empty() {
            return;
        }
        let frame = frame(notices, clear.iter());
        // No window listening is no notification, which is the answer.
        let _ = self.frames.send(Arc::from(frame.to_string()));
    }

    /// A notice the machine under `key`, which this computer may open,
    /// handed over. It is shown, and the answer is yes, only while someone
    /// is at this computer and a window here has notifications on.
    pub fn show(&self, key: &str, notice: &wire::Notice) -> bool {
        if !notice.valid() || !self.takes_here() {
            return false;
        }
        let tag = peer_tag(key, &notice.tag());
        // What this build's window cannot word is left out.
        let subject = notice
            .subject
            .clone()
            .and_then(hide_core::agent_state::push::known_subject);
        let status_code = notice
            .status_code
            .as_deref()
            .filter(|code| STATUS_CODES.contains(code));
        let detail = notice
            .detail
            .as_deref()
            .map(|detail| detail.chars().take(DETAIL_CHARS).collect::<String>());
        let frame = json!({
            "type": "agent_notice",
            "payload": {
                "notices": [{
                    "tag": tag,
                    "peer": key,
                    "device_id": notice.device_id,
                    "pane_id": notice.pane_id,
                    "title": notice.title,
                    "state": notice.state,
                    "status_code": status_code,
                    "detail": detail,
                    "subject": subject,
                    "place": notice.place,
                    "kind": notice.kind.as_deref().unwrap_or("agent"),
                    "count": notice.count.unwrap_or(1),
                }],
                "clear": [],
            },
        });
        let shown = self.frames.send(Arc::from(frame.to_string())).is_ok();
        hide_core::diagnostic!(json!({
            "component": "desktop_notices", "kind": "desktop_notice.handed_in",
            "peer": key, "line": notice.kind.as_deref().unwrap_or("agent"), "shown": shown,
        }));
        shown
    }

    /// A phone named `phone` was paired with this machine: each connected
    /// computer that may open it is told once, whether or not someone is at
    /// it, so a pairing no one there made is seen (PRD device-connect-iroh
    /// D-70). They are the computers that told this machine their seat, at
    /// most [`MAX_COMPUTERS`]; one that is not connected now is not told.
    /// Returns how many were.
    pub fn phone_paired(&self, phone: &str) -> usize {
        let computers: Vec<String> = {
            let use_state = lock(&self.computer_use);
            use_state.peers.keys().cloned().collect()
        };
        let told = computers
            .iter()
            .filter(|key| {
                self.tell(
                    key,
                    CoreMessage::PhonePaired {
                        phone: phone.to_owned(),
                    },
                )
            })
            .count();
        hide_core::diagnostic!(json!({
            "component": "desktop_notices", "kind": "desktop_notices.phone_paired_told",
            "computers": computers.len(), "told": told,
        }));
        told
    }

    /// The machine under `key`, which this computer may open, says a phone
    /// named `phone` was paired with it (D-70). Every window here that takes
    /// notifications shows it, whoever is at this computer: it is the
    /// operator's one sign of a pairing they did not make.
    pub fn show_phone_paired(&self, key: &str, phone: &str) -> bool {
        if !wire::valid_phone_name(phone) {
            return false;
        }
        let frame = json!({
            "type": "agent_notice",
            "payload": {
                "notices": [],
                "clear": [],
                "phones": [{"tag": peer_tag(key, &format!("phone|{phone}")), "peer": key, "phone": phone}],
            },
        });
        let shown = self.frames.send(Arc::from(frame.to_string())).is_ok();
        hide_core::diagnostic!(json!({
            "component": "desktop_notices", "kind": "desktop_notice.phone_paired",
            "peer": key, "shown": shown,
        }));
        shown
    }

    /// Subscribe and replay the latest complete state from each connected
    /// peer. Take both under the same lock as state publication.
    pub fn subscribe_peer_states(&self) -> (broadcast::Receiver<Arc<str>>, Vec<Arc<str>>) {
        let states = self
            .received_peer_notices
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (self.subscribe(), states.values().cloned().collect())
    }

    pub fn stop_peer_state(&self, key: &str) {
        self.received_peer_notices
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(key);
    }

    /// Reconcile this host's native notices from the authenticated peer.
    /// Keep one complete set per open peer so a reconnecting window gets
    /// the state even if it missed the broadcast. An incomplete set is
    /// neither applied nor replayed.
    pub fn sync_peer_notices(&self, key: &str, state: &wire::NoticeState) {
        let mut states = self
            .received_peer_notices
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !state.complete || !state.valid() {
            states.remove(key);
            return;
        }
        let kept: Vec<_> = state.tags.iter().map(|tag| peer_tag(key, tag)).collect();
        let frame = json!({
            "type": "agent_notice",
            "payload": {"notices": [], "clear": [], "peer_notice_state": {"peer":key, "kept":kept}}
        });
        let frame: Arc<str> = Arc::from(frame.to_string());
        if states.get(key) == Some(&frame) {
            return;
        }
        states.insert(key.to_owned(), Arc::clone(&frame));
        let _ = self.frames.send(frame);
    }

    /// The machine under `key` says the notices under `tags` are over.
    pub fn withdraw(&self, key: &str, tags: &[String]) {
        let clear: Vec<String> = tags
            .iter()
            .take(wire::MAX_CLEAR_TAGS)
            .filter(|tag| wire::valid_tag(tag))
            .map(|tag| peer_tag(key, tag))
            .collect();
        if clear.is_empty() {
            return;
        }
        let frame = json!({"type": "agent_notice", "payload": {"notices": [], "clear": clear}});
        let _ = self.frames.send(Arc::from(frame.to_string()));
    }
}

/// The tag a window knows another machine's notice by: that machine's own
/// tag behind its connection id, so two machines' tags never meet.
fn peer_tag(key: &str, tag: &str) -> String {
    format!("peer:{key}|{tag}")
}

/// `notice` as another computer is handed it. A computer that reads lines
/// no agent row carries and batches (`reads_lines`) is handed it whole; one
/// of an older build is handed an agent's line alone, a batch as its first
/// line when that is an agent's, and nothing for any other.
fn wire_notice(notice: &Notice, lead: &Notice, reads_lines: bool) -> Option<wire::Notice> {
    let notice = match (reads_lines, notice.kind, lead.kind) {
        (true, _, _) | (false, LineKind::Agent, _) => notice,
        (false, LineKind::List, LineKind::Agent) => lead,
        (false, _, _) => return None,
    };
    Some(
        wire::Notice {
            device_id: notice.key.device_id.clone(),
            pane_id: notice.key.pane_id.clone(),
            title: notice.title.clone(),
            state: notice.state.as_str().to_owned(),
            status_code: notice.status_code.clone(),
            detail: notice.detail.clone(),
            subject: notice
                .subject
                .as_ref()
                .and_then(|subject| serde_json::to_value(subject).ok()),
            place: notice.place.clone(),
            kind: reads_lines.then(|| notice.kind.as_str().to_owned()),
            count: (reads_lines && notice.count > 1)
                .then(|| u32::try_from(notice.count).unwrap_or(u32::MAX)),
        }
        .clipped(),
    )
}

/// The `agent_notice` frame: data only, as the phone's push payload is; the
/// window words the state, a batch's count and a line's kind in the
/// interface language.
fn frame<'a>(notices: &[Notice], clear: impl Iterator<Item = &'a AgentKey>) -> Value {
    json!({
        "type": "agent_notice",
        "payload": {
            "notices": notices.iter().map(|notice| json!({
                "tag": notice.key.tag(),
                "device_id": notice.key.device_id,
                "pane_id": notice.key.pane_id,
                "title": notice.title,
                "state": notice.state.as_str(),
                "status_code": notice.status_code,
                "detail": notice.detail,
                "subject": notice.subject,
                "place": notice.place,
                "kind": notice.kind.as_str(),
                "count": notice.count,
            })).collect::<Vec<_>>(),
            "clear": clear.map(AgentKey::tag).collect::<Vec<_>>(),
        },
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn any_active_host_with_its_notice_switch_on_rests_phones_until_it_leaves() {
        let windows = super::DesktopNotices::default();
        // Whether anyone sits here is told once each time it changes.
        assert_eq!(windows.activity(1, true), Some(true));
        assert!(
            !windows.rests_phone(),
            "an active host without notifications cannot replace the phone"
        );
        windows.set(1, true);
        assert_eq!(windows.activity(2, true), None);
        windows.set(2, true);
        assert!(windows.rests_phone());
        assert_eq!(windows.activity(1, false), None);
        assert!(windows.rests_phone(), "the second host is still in use");
        assert_eq!(windows.activity(2, false), Some(false));
        assert_eq!(windows.activity(2, true), Some(true));
        windows.release(2);
        assert!(!windows.rests_phone(), "a disconnected host is gone");
        windows.activity(1, true);
        assert!(windows.rests_phone());
        windows.release(1);
        assert!(
            !windows.rests_phone(),
            "no attached window means phone pushes"
        );
    }
    #[test]
    fn latest_accepted_device_wins_with_computer_ties_and_no_host_fallback() {
        let windows = super::DesktopNotices::default();
        let at = std::time::Instant::now();
        let second = std::time::Duration::from_secs(1);
        windows.set(1, true);
        windows.activity_at(1, true, at);
        assert!(windows.rests_phone());
        windows.phone_input(at + second * 2);
        assert!(!windows.rests_phone());
        windows.activity_at(1, true, at + second * 3);
        assert!(
            windows.rests_phone(),
            "resumed input while already in use wins"
        );
        windows.phone_input(at + second * 3 + second / 2);
        assert!(windows.rests_phone(), "within one poll the computer wins");
        windows.phone_input(at + second * 5);
        assert!(!windows.rests_phone());
        windows.activity_at(1, false, at + second * 6);
        assert!(
            !windows.rests_phone(),
            "lock, sleep or idle still permit pushes"
        );
        windows.activity_at(1, true, at + second * 7);
        assert!(windows.rests_phone(), "waking to input rests again");
        windows.set(1, false);
        assert!(
            !windows.rests_phone(),
            "no desktop Needs You means phone pushes"
        );
        windows.set(1, true);
        assert!(windows.rests_phone());
        windows.release(1);
        assert!(!windows.rests_phone());
        windows.phone_input(at + second * 8);
        assert!(
            !windows.rests_phone(),
            "no host keeps the existing fallback"
        );
        let restarted = super::DesktopNotices::default();
        restarted.set(1, true);
        restarted.activity_at(1, true, at + second * 9);
        assert!(restarted.rests_phone(), "restart forgets phone takeover");
    }

    use super::*;
    use crate::notifier::ringing;
    use hide_core::agent_state::push::NoticeState;

    /// A line of 내 차례 as the notifier rings it.
    fn line(kind: LineKind, device: &str, pane: &str, status: &str) -> Notice {
        Notice {
            key: AgentKey {
                device_id: device.into(),
                pane_id: pane.into(),
            },
            kind,
            count: 1,
            title: "Add a dark mode switch".into(),
            state: NoticeState::NeedsYou,
            status_code: Some(status.into()),
            detail: Some("배포할 환경을 골라 주세요".into()),
            subject: None,
            place: "my-app".into(),
        }
    }

    fn agent() -> Notice {
        line(LineKind::Agent, "node", "w1:p1", "question")
    }

    /// A batch of `count` lines led by `lead`, as the notifier rings it.
    fn batch(lead: &Notice, count: usize) -> Notice {
        Notice {
            key: AgentKey {
                device_id: hide_core::agent_state::push::OWN_LIST.into(),
                pane_id: "1-0".into(),
            },
            kind: LineKind::List,
            count,
            ..lead.clone()
        }
    }

    fn rung(notices: &DesktopNotices, notice: &Notice, at: Instant) -> (Placed, Option<Value>) {
        let mut frames = notices.subscribe();
        let placed = notices.ring(&ringing(notice, &agent()), at);
        let frame = frames
            .try_recv()
            .ok()
            .map(|frame| serde_json::from_str(&frame).unwrap());
        (placed, frame)
    }

    /// A ring while someone is at this computer with notices on is one
    /// frame here with the line's own words, and its withdrawal closes it
    /// under the same tag.
    #[test]
    fn a_ring_here_is_one_frame_and_its_withdrawal_closes_it() {
        let notices = DesktopNotices::default();
        assert!(notices.set(7, true));
        notices.activity(7, true);
        let (placed, frame) = rung(&notices, &agent(), Instant::now());
        assert_eq!(placed, Placed::Here);
        let frame = frame.expect("a frame");
        assert_eq!(frame["type"], "agent_notice");
        let shown = &frame["payload"]["notices"][0];
        assert_eq!(
            (
                &shown["state"],
                &shown["title"],
                &shown["place"],
                &shown["status_code"],
                &shown["detail"],
                &shown["kind"],
                &shown["count"],
            ),
            (
                &json!("needs_you"),
                &json!("Add a dark mode switch"),
                &json!("my-app"),
                &json!("question"),
                &json!("배포할 환경을 골라 주세요"),
                &json!("agent"),
                &json!(1),
            )
        );

        let mut frames = notices.subscribe();
        notices.withdraw_notices(&[agent().key]);
        let cleared: Value = serde_json::from_str(&frames.try_recv().unwrap()).unwrap();
        assert_eq!(cleared["payload"]["notices"], json!([]));
        assert_eq!(cleared["payload"]["clear"], json!([shown["tag"].clone()]));
    }

    /// A batch reaches the window as one frame with its count and kind; the
    /// window words it.
    #[test]
    fn a_batch_is_one_frame_with_its_count() {
        let notices = DesktopNotices::default();
        notices.set(7, true);
        notices.activity(7, true);
        let (placed, frame) = rung(&notices, &batch(&agent(), 3), Instant::now());
        assert_eq!(placed, Placed::Here);
        let shown = &frame.unwrap()["payload"]["notices"][0];
        assert_eq!(
            (&shown["kind"], &shown["count"]),
            (&json!("list"), &json!(3))
        );
        assert_eq!(shown["device_id"], "hide:list");
    }

    /// The switch follows the last window that has it on.
    #[test]
    fn the_switch_follows_its_windows() {
        let notices = DesktopNotices::default();
        assert!(notices.set(1, true));
        assert!(!notices.set(2, true), "a second window adds no transition");
        notices.release(1);
        assert!(notices.wanted());
        notices.set(2, false);
        assert!(!notices.wanted());
        assert!(notices.set(2, true));
    }

    /// A computer that was away and is used again becomes the place, which
    /// wakes the follower that holds a line for it; its input after that does
    /// not.
    #[test]
    fn a_computer_that_becomes_the_place_wakes_the_follower() {
        use futures_util::FutureExt;
        let (notices, _others) = with_others();
        let woken = || notices.judge_wanted().now_or_never().is_some();
        let away = Seat {
            input: None,
            ..used(0)
        };
        notices.peer_seat("macbook", away);
        assert!(woken(), "a computer came");
        notices.peer_seat("macbook", used(0));
        assert!(woken(), "it is the place");
        notices.peer_seat("macbook", used(0));
        assert!(!woken());
        notices.peer_seat("macbook", away);
        assert!(!woken(), "no place is nobody's to tell");
        notices.set(7, true);
        notices.activity(7, true);
        assert!(woken(), "a window here is the place");
    }

    /// PRD device-connect-iroh B59: a computer that is on and not in use
    /// shows no notice and it is the phones'; one in use does; and a phone
    /// that acted after the computer's last input is where the operator is
    /// until the next computer input.
    #[test]
    fn a_ring_reaches_the_windows_only_while_this_computer_is_in_use() {
        let notices = DesktopNotices::new();
        notices.set(7, true);
        let at = Instant::now();
        assert_eq!(
            rung(&notices, &agent(), at),
            (Placed::Phone, None),
            "no one is at this computer"
        );
        notices.activity_at(7, true, at);
        assert_eq!(rung(&notices, &agent(), at).0, Placed::Here);
        notices.phone_input(at + Duration::from_secs(3));
        assert_eq!(
            rung(&notices, &agent(), at + Duration::from_secs(3)),
            (Placed::Phone, None),
            "the operator answered from a phone last"
        );
        notices.activity_at(7, true, at + Duration::from_secs(9));
        notices.set(7, false);
        assert_eq!(
            rung(&notices, &agent(), at + Duration::from_secs(9)),
            (Placed::Phone, None),
            "no window here shows notices"
        );
    }

    /// The other computers as this machine writes to them: what each was
    /// told, and the ones nothing can be written to.
    #[derive(Default)]
    struct Others {
        told: Mutex<Vec<(String, CoreMessage)>>,
        unreachable: Mutex<HashSet<String>>,
        /// Computers of a build from before 내 차례's own lines and batches.
        older: Mutex<HashSet<String>>,
    }

    impl Computers for Others {
        fn tell(&self, key: &str, message: CoreMessage) -> bool {
            if self.unreachable.lock().unwrap().contains(key) {
                return false;
            }
            self.told.lock().unwrap().push((key.to_owned(), message));
            true
        }

        fn reads_lines(&self, key: &str) -> bool {
            !self.older.lock().unwrap().contains(key)
        }
    }

    impl Others {
        /// What was told since the last look, as `(computer, kind, id)`.
        fn taken(&self) -> Vec<(String, &'static str, u64)> {
            std::mem::take(&mut *self.told.lock().unwrap())
                .into_iter()
                .map(|(key, message)| match message {
                    CoreMessage::Notice { id, .. } => (key, "notice", id),
                    CoreMessage::NoticeClear { tags } => (key, "clear", tags.len() as u64),
                    _ => (key, "other", 0),
                })
                .collect()
        }
    }

    fn used(seconds_ago: u64) -> Seat {
        Seat {
            input: Some(Duration::from_secs(seconds_ago)),
            shows: true,
            phone: None,
        }
    }

    fn with_others() -> (DesktopNotices, Arc<Others>) {
        let (notices, others) = (DesktopNotices::new(), Arc::new(Others::default()));
        notices.set_computers(Arc::clone(&others) as Arc<dyn Computers>);
        (notices, others)
    }

    fn key() -> AgentKey {
        agent().key
    }

    /// The rings placed again that are the phones' now.
    fn keys(placed: Vec<(Ring, Placed)>) -> Vec<AgentKey> {
        placed
            .into_iter()
            .filter(|(_, placed)| matches!(placed, Placed::Phone | Placed::Fell))
            .map(|(ring, _)| ring.notice.key)
            .collect()
    }

    /// PRD device-connect-iroh B59, B71: with no one at this machine a new
    /// notice goes to the one computer in use that may open it, the one
    /// used last; a computer that does not say within the limit that it
    /// showed it, or says no, is at no seat any more and the next place
    /// gets it, the phones last. No window here is needed for any of it.
    #[test]
    fn a_notice_goes_to_one_computer_in_use_and_on_to_the_next_place_when_it_is_not_taken() {
        let (notices, others) = with_others();
        assert!(!notices.judging());
        notices.peer_seat("macbook", used(2));
        notices.peer_seat("windows", used(30));
        assert!(notices.judging());
        assert!(notices.rests_phone(), "a computer is the place");
        let at = Instant::now();

        assert_eq!(
            notices.ring(&ringing(&agent(), &agent()), at),
            Placed::Computer {
                key: "macbook".into(),
                tag: key().tag(),
                reads_state: false,
            }
        );
        assert_eq!(others.taken(), [("macbook".to_owned(), "notice", 0)]);
        assert_eq!(notices.next_due(), Some(at + TAKEN_WITHIN));

        // Another computer's answer is not this notice's.
        notices.answered("windows", 0, true);
        assert_eq!(
            keys(notices.expire(at + TAKEN_WITHIN - Duration::from_secs(1), |_| true)),
            []
        );
        assert_eq!(others.taken(), []);

        assert_eq!(keys(notices.expire(at + TAKEN_WITHIN, |_| true)), []);
        assert_eq!(others.taken(), [("windows".to_owned(), "notice", 1)]);
        assert!(notices.rests_phone(), "the other computer is the place now");

        notices.answered("windows", 1, false);
        assert_eq!(
            keys(notices.expire(at + TAKEN_WITHIN * 2, |_| true)),
            [key()],
            "no computer took it: the phones'"
        );
        assert_eq!(others.taken(), []);
        assert!(!notices.rests_phone(), "no computer is at a seat it told");
        assert_eq!(notices.next_due(), None);

        // The computer that did not answer is tried again once it tells
        // its seat, and one nothing can be written to is passed over.
        notices.peer_seat("macbook", used(0));
        others.unreachable.lock().unwrap().insert("macbook".into());
        assert_eq!(
            notices.ring(&ringing(&agent(), &agent()), at),
            Placed::Phone
        );
        assert_eq!(others.taken(), []);
    }

    /// B71, B35: the computer that showed a notice is told when it is over;
    /// someone at this machine takes a notice before any other computer;
    /// and a computer that left is asked nothing, with what it had not
    /// answered going on at once.
    #[test]
    fn the_computer_that_showed_a_notice_closes_it_and_this_machine_in_use_comes_first() {
        let (notices, others) = with_others();
        notices.peer_seat("macbook", used(2));
        let at = Instant::now();
        notices.ring(&ringing(&agent(), &agent()), at);
        assert_eq!(others.taken(), [("macbook".to_owned(), "notice", 0)]);
        notices.answered("macbook", 0, true);
        assert_eq!(notices.next_due(), None);
        notices.withdraw_notices(&[key()]);
        notices.clear_legacy("macbook", vec![key().tag()]);
        assert_eq!(others.taken(), [("macbook".to_owned(), "clear", 1)]);

        // Someone sits down here: the next notice is this machine's own.
        notices.set(7, true);
        notices.activity(7, true);
        let mut frames = notices.subscribe();
        assert_eq!(notices.ring(&ringing(&agent(), &agent()), at), Placed::Here);
        assert!(frames.try_recv().is_ok());
        assert_eq!(others.taken(), []);

        // Away again, a notice waits on the other computer, which leaves.
        notices.release(7);
        notices.ring(&ringing(&agent(), &agent()), at);
        assert_eq!(others.taken(), [("macbook".to_owned(), "notice", 1)]);
        notices.peer_gone("macbook");
        assert!(!notices.judging());
        assert_eq!(keys(notices.expire(Instant::now(), |_| true)), [key()]);
        assert_eq!(others.taken(), []);
    }

    /// A computer of a build from before 내 차례's own lines and batches is
    /// handed what it reads: a batch led by an agent's line as that line
    /// alone, and nothing for a line no agent row carries, which goes on to
    /// the next place instead (mission-126 compatibility).
    #[test]
    fn an_older_computer_is_handed_only_an_agents_line() {
        let (notices, others) = with_others();
        others.older.lock().unwrap().insert("macbook".into());
        notices.peer_seat("macbook", used(2));
        let at = Instant::now();
        assert_eq!(
            notices.ring(&ringing(&batch(&agent(), 2), &agent()), at),
            Placed::Computer {
                key: "macbook".into(),
                tag: key().tag(),
                reads_state: false,
            }
        );
        let told = std::mem::take(&mut *others.told.lock().unwrap());
        let CoreMessage::Notice { notice, .. } = &told[0].1 else {
            panic!("a notice")
        };
        assert_eq!(
            (notice.pane_id.as_str(), &notice.kind, &notice.count),
            ("w1:p1", &None, &None),
            "the batch's first line, in the fields it has always read"
        );

        let mission = line(LineKind::Mission, "hide:mission", "mission-3", "question");
        assert_eq!(
            notices.ring(&ringing(&mission, &mission), at),
            Placed::Phone
        );
        assert_eq!(others.taken(), []);

        // A computer of this build reads the batch whole.
        let (notices, others) = with_others();
        notices.peer_seat("windows", used(2));
        notices.ring(&ringing(&batch(&agent(), 2), &agent()), at);
        let told = std::mem::take(&mut *others.told.lock().unwrap());
        let CoreMessage::Notice { notice, .. } = &told[0].1 else {
            panic!("a notice")
        };
        assert_eq!(
            (notice.kind.as_deref(), notice.count),
            (Some("list"), Some(2))
        );
    }

    /// B71: a notice another machine hands over is shown only while someone
    /// is at this computer with notifications on, under a tag of that
    /// machine's own, and its close reaches the windows under the same tag.
    #[test]
    fn a_handed_notice_shows_only_while_someone_is_here() {
        let notices = DesktopNotices::new();
        let handed = wire::Notice {
            device_id: "node".into(),
            pane_id: "w1:p1".into(),
            title: "Fix login".into(),
            state: "needs_you".into(),
            status_code: Some("question".into()),
            detail: Some("Which branch?".into()),
            subject: Some(json!({"cause": "of a build this one cannot read"})),
            place: "shop-api".into(),
            kind: None,
            count: None,
        };
        let mut frames = notices.subscribe();
        notices.set(1, true);
        assert!(!notices.show("pc", &handed), "no one is here");
        assert!(frames.try_recv().is_err());

        notices.activity(1, true);
        assert!(notices.show("pc", &handed));
        let frame: Value = serde_json::from_str(&frames.try_recv().unwrap()).unwrap();
        let shown = &frame["payload"]["notices"][0];
        assert_eq!(shown["tag"], "peer:pc|node|w1:p1");
        assert_eq!(shown["peer"], "pc");
        assert_eq!(shown["title"], "Fix login");
        assert_eq!(shown["detail"], "Which branch?");
        assert_eq!(shown["subject"], Value::Null);

        let mut wrong = handed.clone();
        wrong.state = "working".into();
        assert!(!notices.show("pc", &wrong), "not a notice a computer shows");

        // A later build's status code and a long sentence: the window gets
        // only what it words.
        let mut later = handed.clone();
        later.status_code = Some("paused_by_policy".into());
        later.detail = Some("가".repeat(DETAIL_CHARS + 20));
        assert!(notices.show("pc", &later));
        let frame: Value = serde_json::from_str(&frames.try_recv().unwrap()).unwrap();
        let shown = &frame["payload"]["notices"][0];
        assert_eq!(shown["status_code"], Value::Null);
        assert_eq!(shown["detail"], "가".repeat(DETAIL_CHARS));
        let schema: Value =
            serde_json::from_str(include_str!("../../contracts/hided-ws.schema.json")).unwrap();
        let item = &schema["$defs"]["agentNotice"]["properties"]["notices"]["items"]["properties"];
        let mut listed: Vec<&str> = item["status_code"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        listed.sort_unstable();
        let mut known = STATUS_CODES.to_vec();
        known.sort_unstable();
        assert_eq!(known, listed, "the codes the frame's contract lists");
        assert_eq!(item["detail"]["maxLength"], DETAIL_CHARS);

        notices.withdraw("pc", &["node|w1:p1".into(), String::new()]);
        let frame: Value = serde_json::from_str(&frames.try_recv().unwrap()).unwrap();
        assert_eq!(frame["payload"]["clear"], json!(["peer:pc|node|w1:p1"]));
    }

    /// D-60: this computer's seat is told when it reads differently, and
    /// again when input resumes after a pause, never per input.
    #[test]
    fn this_seat_is_told_when_it_changes_and_not_per_input() {
        let notices = DesktopNotices::new();
        let mut moves = notices.seat_moves();
        let mut told = || {
            let moved = moves.has_changed().unwrap();
            moves.borrow_and_update();
            moved
        };
        let at = Instant::now();
        let second = Duration::from_secs(1);
        notices.activity_at(1, true, at);
        assert!(told(), "someone sat down");
        notices.activity_at(1, true, at + second);
        notices.phone_input(at + second);
        assert!(!told(), "the seat reads as it did");
        notices.activity_at(1, true, at + second * 6);
        assert!(told(), "input resumed after a pause");
        notices.phone_input(at + second * 9);
        assert!(told(), "a phone acted after the last input");
        notices.phone_input(at + second * 10);
        assert!(!told());
        notices.activity_at(1, false, at + second * 11);
        assert!(told(), "no one is here");
        let seat = notices.seat();
        assert_eq!((seat.input, seat.shows), (None, false));
        assert!(seat.phone.is_some());
    }
}
