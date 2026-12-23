//! The host's end of a guest's tap (PRD device-connect-iroh D-77 (5), B10,
//! B16): how this machine's screens draw a guest's panes and type into
//! them, whether or not the guest is connected.
//!
//! One connection to the `tap.sock` the guest's node serves. What the node
//! writes there is all this build reads of a guest's panes: which exist,
//! each one's grid, and its output. The pane list is kept in the guest's
//! `h/panes.json`, written whole on every change, so the panes show after
//! this daemon restarts with the guest away. Output goes to the screens'
//! hub under each pane's guest address
//! ([`hide_node_link::address::guest_pane_id`]); a screen's keys, sizes and
//! redraws come back through the terminal router to this tap.
//!
//! The node is the guest's build, so what it says is bounded here: at most
//! [`MAX_PANES`] panes, each under an id a list carries; a pane past that
//! is not listed and its output goes nowhere.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hide_core::guest_panes::{MAX_PANES, pane_is_listed};
use hide_node::terminal::{OutputSink, Refusal, Refusals, ReportSink};
use hide_node_link::address::guest_pane_id;
use hide_node_link::terminal::{
    GridSize, KeyTarget, ScreenInput, TerminalControl, TerminalNode, TerminalReport,
};
use hide_peer::protocol::core::Work;
use hide_peer::protocol::panes::{self, Pane, Panes};
use hide_peer::protocol::tap::{self, PaneSize, ToHost, ToNode};
use hide_platform::fs::{Access, atomic, private};
use hide_platform::ipc::{LocalStream, ShutdownHandle};
use serde_json::json;

/// How long a node that said it is ready is given to take its tap.
const TAP_WITHIN: Duration = Duration::from_secs(5);

/// How long one frame to the node may wait on a node that reads nothing.
const WRITE_WITHIN: Duration = Duration::from_secs(5);

/// How long a close waits for the node to say its pane ended: what a node
/// told to end now takes for all of its panes, and a second for the answer.
const CLOSE_WITHIN: Duration = super::END_WITHIN;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// `folder` as a caller's own folder is spelled (`pane_proof::
/// caller_directory`): through its links, in the spelling paths cross
/// machines in. `None` for a folder that is gone or cannot be spelled so.
fn same_spelling(folder: &str) -> Option<String> {
    let path =
        hide_platform::path::from_wire(&hide_platform::path::device_folder(folder.to_owned()))
            .ok()?;
    let canonical = hide_platform::fs::identity::canonical(&path).ok()?;
    hide_platform::path::to_wire(&canonical).ok()
}

#[derive(Default)]
struct State {
    /// The guest's panes as the node last said, by the node's own ids.
    panes: BTreeMap<String, Pane>,
    /// The connection to the node's tap: what is written to the node, and
    /// what ends its reader.
    writer: Option<LocalStream>,
    reader: Option<ShutdownHandle>,
    /// The connection the reader of that number serves; a later attach
    /// takes its place.
    connection: u64,
    /// The tap version the node welcomed that connection at, 0 until it
    /// did: a paste goes as one only from [`tap::PASTE_TAP`].
    version: u16,
    /// What the guest's core last told of its panes, by the node's pane
    /// ids, so a pane the node lists after it came is named as it joins;
    /// `None` until the core tells any after this daemon started, and the
    /// names and branches `panes.json` kept stand until it does. Each
    /// pane's mark is read from here and nowhere else: it is where the work
    /// stands now, which only a connected guest can say, so it is never
    /// written to the file.
    told: Option<HashMap<String, Work>>,
    /// Keys no connected tap took: one refused to the screens a window per
    /// pane, the rest counted, as the router counts keys for a device with
    /// no link.
    refused: Refusals,
    /// The guest is gone and its folder goes: nothing is written into it
    /// again ([`GuestTap::let_go`]).
    let_go: bool,
}

impl State {
    /// The mark the guest's core last told for `pane`, while it tells one.
    fn mark(&self, pane: &str) -> Option<String> {
        self.told.as_ref()?.get(pane)?.mark.clone()
    }

    /// Lists `pane` at the grid the node said, keeping when it was first
    /// seen. False for a pane the list has no room or no name for.
    fn list(&mut self, pane: PaneSize, now: u64) -> bool {
        if let Some(known) = self.panes.get_mut(&pane.pane) {
            known.rows = pane.rows;
            known.cols = pane.cols;
            return true;
        }
        if self.panes.len() >= MAX_PANES || !pane_is_listed(&pane.pane) {
            return false;
        }
        let told = self.told.as_ref().and_then(|told| told.get(&pane.pane));
        self.panes.insert(
            pane.pane.clone(),
            Pane {
                rows: pane.rows,
                cols: pane.cols,
                since_unix_ms: now,
                folder: None,
                name: told.and_then(|told| told.name.clone()),
                branch: told.and_then(|told| told.branch.clone()),
                agent: told.and_then(|told| told.agent.clone()),
                pane: pane.pane,
            },
        );
        true
    }
}

pub struct GuestTap {
    /// The guest's device id, which its panes' addresses carry.
    device: String,
    /// The guest's short key, for the log.
    guest: String,
    file: PathBuf,
    hub: Arc<dyn OutputSink>,
    /// Where a key it could not send is refused, to the screens.
    reports: Arc<dyn ReportSink>,
    /// Told after a pane joined or left the guest's list.
    changed: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
    /// Told when a pane left the list or the connection to the node ended,
    /// for a close that waits ([`GuestTap::terminate`]).
    settled: Condvar,
}

impl GuestTap {
    /// The tap of the guest whose host-side folder holds `file`, with the
    /// panes that file lists: the ones this machine last saw, which may
    /// still run in their holders.
    pub fn open(
        device: &str,
        guest: &str,
        file: PathBuf,
        hub: Arc<dyn OutputSink>,
        reports: Arc<dyn ReportSink>,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> Arc<Self> {
        let listed = match std::fs::read(&file) {
            Ok(bytes) => match serde_json::from_slice::<Panes>(&bytes) {
                Ok(listed) => listed.panes,
                Err(error) => {
                    hide_core::diagnostic!(json!({
                        "component": "guest_tap",
                        "kind": "guest_tap.panes_unread",
                        "guest": guest,
                        "reason": error.to_string(),
                    }));
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };
        Arc::new(Self {
            device: device.to_owned(),
            guest: guest.to_owned(),
            file,
            hub,
            reports,
            changed,
            state: Mutex::new(State {
                panes: listed
                    .into_iter()
                    .filter(|pane| pane_is_listed(&pane.pane))
                    .take(MAX_PANES)
                    .map(|pane| (pane.pane.clone(), pane))
                    .collect(),
                ..State::default()
            }),
            settled: Condvar::new(),
        })
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    /// The guest's panes on this machine, as last seen.
    pub fn panes(&self) -> Vec<Pane> {
        lock(&self.state).panes.values().cloned().collect()
    }

    /// The guest's panes with the mark its core last told each, while it
    /// tells them (B10).
    pub fn marked(&self) -> Vec<(Pane, Option<String>)> {
        let state = lock(&self.state);
        state
            .panes
            .values()
            .map(|pane| (pane.clone(), state.mark(&pane.pane)))
            .collect()
    }

    /// Names and marks the guest's panes as its core told them, whole
    /// (B10): a pane the list leaves out has no name, branch, agent or
    /// mark, and a pane the node lists later takes them as it joins. Names,
    /// branches and agents are kept in `panes.json`, so they stand while
    /// the guest is away; a mark is not, and a mark alone moving writes
    /// nothing.
    pub fn name(&self, work: &HashMap<String, Work>) {
        let mut state = lock(&self.state);
        let marked = state.panes.keys().any(|pane| {
            state.mark(pane).as_ref() != work.get(pane).and_then(|told| told.mark.as_ref())
        });
        state.told = Some(work.clone());
        let mut kept = false;
        for (pane, known) in &mut state.panes {
            let told = work.get(pane);
            let name = told.and_then(|told| told.name.as_ref());
            let branch = told.and_then(|told| told.branch.as_ref());
            let agent = told.and_then(|told| told.agent.as_ref());
            if known.name.as_ref() != name
                || known.branch.as_ref() != branch
                || known.agent.as_ref() != agent
            {
                known.name = name.cloned();
                known.branch = branch.cloned();
                known.agent = agent.cloned();
                kept = true;
            }
        }
        if kept {
            self.save(&state);
        }
        drop(state);
        if kept || marked {
            (self.changed)();
        }
    }

    /// The guest's core is away: where its panes stand is no longer known
    /// here, so each loses its mark, and keeps its name and branch until
    /// the core tells again (B10).
    pub fn away(&self) {
        let mut state = lock(&self.state);
        let marked = state.panes.keys().any(|pane| state.mark(pane).is_some());
        if let Some(told) = &mut state.told {
            for work in told.values_mut() {
                work.mark = None;
            }
        }
        drop(state);
        if marked {
            (self.changed)();
        }
    }

    fn record(&self, kind: &str, extra: serde_json::Value) {
        let mut record = json!({
            "component": "guest_tap",
            "kind": kind,
            "guest": self.guest,
        });
        if let (Some(record), Some(extra)) = (record.as_object_mut(), extra.as_object()) {
            for (key, value) in extra {
                record.insert(key.clone(), value.clone());
            }
        }
        hide_core::diagnostic!(record);
    }

    /// Connects to the tap the guest's node serves at `endpoint`, in place
    /// of an earlier connection, and reads it on a thread of its own until
    /// it ends. Called when the node says it is ready.
    pub fn attach(self: &Arc<Self>, endpoint: &Path) {
        let endpoint = endpoint.to_path_buf();
        let tap = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name(format!("guest-tap-{}", self.guest))
            .spawn(move || tap.read(&endpoint));
        if let Err(error) = spawned {
            self.record(
                "guest_tap.not_started",
                json!({"reason": error.to_string()}),
            );
        }
    }

    /// Ends the connection to the node's tap for good, before the guest's
    /// folder goes: the pane list is written into it no more. Every write
    /// runs under the state's lock, so once this returns none is running
    /// and none starts (with-hide/hide issue 2833).
    pub fn let_go(&self) {
        lock(&self.state).let_go = true;
        self.detach();
    }

    /// Hands the tap a frame as its reader would.
    #[cfg(test)]
    pub(super) fn take_frame(&self, frame: ToHost) {
        self.take(frame);
    }

    /// Whether the node's tap welcomed this host on its connection.
    #[cfg(test)]
    pub(super) fn welcomed(&self) -> bool {
        lock(&self.state).version != 0
    }

    /// Ends the connection to the node's tap. The pane list stays: the
    /// panes run in their holders whether or not their node does.
    pub fn detach(&self) {
        let mut state = lock(&self.state);
        state.connection += 1;
        state.writer = None;
        if let Some(reader) = state.reader.take() {
            reader.shutdown();
        }
        drop(state);
        self.settled.notify_all();
    }

    fn read(&self, endpoint: &Path) {
        let mut stream = match super::connect_to_node(endpoint, TAP_WITHIN) {
            Ok(stream) => stream,
            Err(error) => {
                self.record(
                    "guest_tap.unreachable",
                    json!({"reason": error.to_string()}),
                );
                return;
            }
        };
        let writer = stream.duplicate();
        let _ = writer.set_write_timeout(Some(WRITE_WITHIN));
        let connection = {
            let mut state = lock(&self.state);
            state.connection += 1;
            if let Some(earlier) = state.reader.replace(stream.shutdown_handle()) {
                earlier.shutdown();
            }
            state.writer = Some(writer);
            state.version = 0;
            for counted in state.refused.close() {
                counted.log("guest_tap");
            }
            state.connection
        };
        self.send(&ToNode::Hello {
            oldest: tap::OLDEST_TAP,
            newest: tap::NEWEST_TAP,
        });
        self.record("guest_tap.attached", json!({}));
        let ended = loop {
            match read_frame(&mut stream) {
                Ok(Some(frame)) => self.take(frame),
                Ok(None) => {}
                Err(reason) => break reason,
            }
        };
        let mut state = lock(&self.state);
        if state.connection == connection {
            state.writer = None;
            state.reader = None;
        }
        drop(state);
        self.settled.notify_all();
        self.record("guest_tap.ended", json!({"reason": ended}));
    }

    fn take(&self, frame: ToHost) {
        match frame {
            ToHost::Welcome { version, panes } => {
                let mut state = lock(&self.state);
                state.version = version;
                let earlier = std::mem::take(&mut state.panes);
                let told = state.told.is_some();
                let now = now_unix_ms();
                let mut unlisted = 0usize;
                for pane in panes {
                    let since = earlier
                        .get(&pane.pane)
                        .map_or(now, |known| known.since_unix_ms);
                    let name = pane.pane.clone();
                    if !state.list(pane, since) {
                        unlisted += 1;
                        continue;
                    }
                    // The folder a pane was started in does not change: it
                    // is kept until the node says it again, and so is the
                    // name the file kept while the core has told none.
                    if let (Some(known), Some(earlier)) =
                        (state.panes.get_mut(&name), earlier.get(&name))
                    {
                        known.folder.clone_from(&earlier.folder);
                        if !told {
                            known.name.clone_from(&earlier.name);
                            known.branch.clone_from(&earlier.branch);
                            known.agent.clone_from(&earlier.agent);
                        }
                    }
                }
                let gone: Vec<String> = earlier
                    .keys()
                    .filter(|pane| !state.panes.contains_key(*pane))
                    .cloned()
                    .collect();
                // A pane that joined, or one whose name, branch or agent
                // moved with it.
                let joined = state.panes.iter().any(|(pane, known)| {
                    earlier.get(pane).is_none_or(|earlier| {
                        (&earlier.name, &earlier.branch, &earlier.agent)
                            != (&known.name, &known.branch, &known.agent)
                    })
                });
                self.save(&state);
                drop(state);
                self.settled.notify_all();
                if unlisted > 0 {
                    self.record("guest_tap.panes_unlisted", json!({"panes": unlisted}));
                }
                for pane in &gone {
                    self.hub.forget(&guest_pane_id(&self.device, pane));
                }
                if joined || !gone.is_empty() {
                    (self.changed)();
                }
            }
            ToHost::Pane(pane) => {
                let mut state = lock(&self.state);
                let known = state.panes.contains_key(&pane.pane);
                if !state.list(pane, now_unix_ms()) {
                    drop(state);
                    self.record("guest_tap.panes_unlisted", json!({"panes": 1}));
                    return;
                }
                self.save(&state);
                drop(state);
                if !known {
                    (self.changed)();
                }
            }
            ToHost::Gone { pane } => {
                let mut state = lock(&self.state);
                if state.panes.remove(&pane).is_none() {
                    return;
                }
                self.save(&state);
                drop(state);
                self.settled.notify_all();
                self.hub.forget(&guest_pane_id(&self.device, &pane));
                (self.changed)();
            }
            ToHost::Folder { pane, folder } => {
                // The node says the folder as the pane was started in it;
                // a caller's folder is read through its links, so this one
                // is too, on this machine, before anything compares them.
                let folder = same_spelling(&folder).unwrap_or(folder);
                let mut state = lock(&self.state);
                let Some(known) = state.panes.get_mut(&pane) else {
                    return;
                };
                if known.folder.as_deref() == Some(folder.as_str()) {
                    return;
                }
                known.folder = Some(folder);
                self.save(&state);
                drop(state);
                (self.changed)();
            }
            ToHost::Refused { pane, kind } => self.refused_by_node(&pane, &kind),
            ToHost::Output {
                pane,
                full,
                rows,
                cols,
                bytes,
            } => {
                {
                    let mut state = lock(&self.state);
                    // Output of a pane the list does not hold is no one's
                    // to draw: the node names a pane before it draws it.
                    let Some(known) = state.panes.get_mut(&pane) else {
                        return;
                    };
                    // A size of zero is a pane not drawn yet, never a grid.
                    if rows > 0 && cols > 0 && (known.rows, known.cols) != (rows, cols) {
                        known.rows = rows;
                        known.cols = cols;
                        self.save(&state);
                    }
                }
                self.hub
                    .output(&guest_pane_id(&self.device, &pane), &bytes, full);
            }
        }
    }

    /// Writes the pane list whole. A list that could not be written is
    /// still the list in memory; the next change writes it again.
    fn save(&self, state: &State) {
        if state.let_go {
            return;
        }
        let listed = Panes {
            version: panes::VERSION,
            panes: state.panes.values().cloned().collect(),
        };
        let written = self
            .file
            .parent()
            .map_or(Ok(()), private::create_dir_all)
            .and_then(|()| {
                serde_json::to_vec(&listed)
                    .map_err(std::io::Error::other)
                    .and_then(|bytes| atomic::write_file(&self.file, &bytes, Access::Private))
                    .map(drop)
            });
        if let Err(error) = written {
            self.record(
                "guest_tap.panes_unsaved",
                json!({"reason": error.to_string()}),
            );
        }
    }

    /// Writes the node one frame, and says whether it was written: a node
    /// whose tap is not connected hears nothing, and one that takes no
    /// bytes in time loses the connection.
    fn send(&self, frame: &ToNode) -> bool {
        let Ok(bytes) = frame.encode() else {
            return false;
        };
        let mut state = lock(&self.state);
        let written = state.writer.as_mut().is_some_and(|writer| {
            writer
                .write_all(&bytes)
                .and_then(|()| writer.flush())
                .is_ok()
        });
        if !written
            && state.writer.take().is_some()
            && let Some(reader) = state.reader.take()
        {
            reader.shutdown();
        }
        written
    }

    /// The node refused keys this machine typed into `pane`: told to the
    /// screens in the node's words, one a window per pane and kind, the rest
    /// counted. A kind this build does not know stays in the log.
    fn refused_by_node(&self, pane: &str, kind: &str) {
        let Some(known) = hide_node::terminal::KEYS_NOT_SENT
            .iter()
            .find(|known| **known == kind)
        else {
            self.record(
                "guest_tap.refusal_unknown",
                json!({"pane": pane, "refusal": kind}),
            );
            return;
        };
        let tell = {
            let mut state = lock(&self.state);
            let now = Instant::now();
            let tell = state.refused.refuse(pane, known, now) == Refusal::Report;
            for counted in state.refused.due(now) {
                counted.log("guest_tap");
            }
            tell
        };
        if tell {
            self.reports.report(TerminalReport::Error {
                pane: guest_pane_id(&self.device, pane),
                kind: (*known).to_owned(),
                message: "The guest's node refused keys typed here into this pane".to_owned(),
            });
        }
    }

    /// A key for `pane` that no connected tap took at `now`: refused to the
    /// screens once a window per pane, and counted after that.
    fn refuse_key(&self, pane: &str, now: Instant) {
        let tell = {
            let mut state = lock(&self.state);
            let tell =
                state.refused.refuse(pane, "terminal.input_discarded", now) == Refusal::Report;
            for counted in state.refused.due(now) {
                counted.log("guest_tap");
            }
            tell
        };
        if tell {
            self.record("guest_tap.key_refused", json!({"pane": pane}));
            self.reports.report(TerminalReport::Error {
                pane: guest_pane_id(&self.device, pane),
                kind: "terminal.input_discarded".to_owned(),
                message: "The guest's terminals are not connected here, so the key was not sent"
                    .to_owned(),
            });
        }
    }

    /// Ends the guest's pane for this machine's operator (B10): its node
    /// closes it, whether or not the guest is connected, and the close is
    /// answered once the node said the pane is gone. That the frame was
    /// written proves nothing: a node that has just ended may leave the
    /// write to succeed, as a Windows pipe does (with-hide/hide#4378).
    /// Refused `node_unavailable` when the connection ended or the wait ran
    /// out first, since the pane may still run; asked again, the node ends
    /// a pane that is still there and nothing else. Blocks up to
    /// [`CLOSE_WITHIN`] after the write, itself bounded by [`WRITE_WITHIN`].
    pub fn terminate(&self, pane: &str) -> Result<(), &'static str> {
        let connection = lock(&self.state).connection;
        let told = self.send(&ToNode::Terminate {
            pane: pane.to_owned(),
        });
        let (state, _) = self
            .settled
            .wait_timeout_while(lock(&self.state), CLOSE_WITHIN, |state| {
                told && state.panes.contains_key(pane)
                    && state.connection == connection
                    && state.writer.is_some()
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.panes.contains_key(pane) {
            Err("node_unavailable")
        } else {
            Ok(())
        }
    }

    fn resize(&self, pane: &str, size: GridSize) {
        self.send(&ToNode::Resize {
            pane: pane.to_owned(),
            rows: size.rows,
            cols: size.cols,
        });
    }
}

/// The next frame the node wrote: `None` for a kind of a later build, and
/// the reason once the connection ended or wrote something no frame is.
fn read_frame(stream: &mut LocalStream) -> Result<Option<ToHost>, String> {
    let mut prefix = [0u8; 4];
    stream
        .read_exact(&mut prefix)
        .map_err(|error| error.to_string())?;
    let length = tap::frame_length(prefix).map_err(|error| error.to_string())?;
    if length == 0 {
        return Err("a frame without a kind".to_owned());
    }
    let mut body = vec![0u8; length];
    stream
        .read_exact(&mut body)
        .map_err(|error| error.to_string())?;
    ToHost::decode(body[0], &body[1..]).map_err(|error| error.to_string())
}

/// A screen of this machine reaches a guest's panes here, by the node's
/// own pane ids: the terminal router takes the guest's address apart.
impl TerminalNode for GuestTap {
    fn control(&self, control: TerminalControl) {
        match control {
            TerminalControl::Attach { pane, size, .. } => {
                if let Some(size) = size {
                    self.resize(&pane, size);
                }
                self.send(&ToNode::Redraw { pane });
            }
            TerminalControl::Resize { pane, size } => self.resize(&pane, size),
            // A screen that stops looking at the pane changes nothing at
            // the node, which keeps the pane's session for the next one.
            _ => {}
        }
    }

    /// Whether the guest's node is there to take input for a pane it
    /// lists: the tap is connected and the pane is in the list.
    fn input_permit(
        &self,
        pane: &str,
        _bytes: usize,
        reply: hide_node_link::terminal::InputPermitReply,
    ) {
        let taken = {
            let state = lock(&self.state);
            state.writer.is_some() && state.panes.contains_key(pane)
        };
        reply(if taken {
            Ok(())
        } else {
            Err(hide_node_link::terminal::InputPermitError::Unavailable)
        });
    }

    /// A paste goes to a node that reads one as a paste, for the pane's
    /// holder to wrap; to a node of an older build, which would skip it, as
    /// the keys it was before.
    fn type_into(&self, target: KeyTarget, input: ScreenInput, _typed_at_unix_ms: u64) {
        let KeyTarget::Pane(pane) = target else {
            return;
        };
        let frame = match input {
            ScreenInput::Paste(text) if lock(&self.state).version >= tap::PASTE_TAP => {
                ToNode::Paste {
                    pane: pane.clone(),
                    text,
                }
            }
            ScreenInput::Keys(bytes) | ScreenInput::Paste(bytes) => ToNode::Input {
                pane: pane.clone(),
                bytes,
            },
        };
        if !self.send(&frame) {
            self.refuse_key(&pane, Instant::now());
        }
    }

    /// A submission goes to a node that types one with the prompt's gap; to
    /// a node of an older build, which would skip it, as the text and its
    /// Enter in one write, as before (with-hide/hide issue 3903).
    fn type_prompt(&self, pane: &str, agent: &str, text: Vec<u8>) -> bool {
        let pane = pane.to_owned();
        let frame = if lock(&self.state).version >= tap::SUBMIT_TAP {
            ToNode::Submit {
                pane,
                agent: agent.to_owned(),
                text,
            }
        } else {
            let mut bytes = text;
            bytes.push(b'\r');
            ToNode::Input { pane, bytes }
        };
        self.send(&frame)
    }

    fn view(&self, pane: &str, size: GridSize, new_view: bool) {
        self.resize(pane, size);
        if new_view {
            self.redraw(pane);
        }
    }

    fn redraw(&self, pane: &str) {
        self.send(&ToNode::Redraw {
            pane: pane.to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::mpsc::{self, Receiver, Sender};

    use hide_platform::ipc::LocalListener;

    use super::*;
    use crate::peer_host::fixture::{WITHIN, short_root};

    #[derive(Debug, PartialEq, Eq)]
    enum Drawn {
        Output(String, Vec<u8>, bool),
        Forgot(String),
    }

    /// A holder reports a pane's start folder in wire spelling. Read a
    /// real child's directory independently and compare it to what a
    /// folder check on this machine would have allowed.
    #[test]
    fn a_guest_panes_working_folder_matches_the_checked_folder() {
        use std::io::BufRead;
        use std::process::{Command, Stdio};
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("Folder with a long name");
        std::fs::create_dir(&folder).unwrap();
        #[cfg(windows)]
        let mut command = {
            let mut command = Command::new("cmd.exe");
            command.args(["/d", "/q", "/k", "echo ready"]);
            command
        };
        #[cfg(unix)]
        let mut command = {
            let mut command = Command::new("sh");
            command.args(["-c", "echo ready; read done"]);
            command
        };
        let mut child = command
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        let read = std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut ready);
        let observed = hide_platform::process::observed_cwd_of(child.id());
        drop(child.stdin.take());
        let _ = child.kill();
        child.wait().unwrap();
        read.unwrap();
        assert_eq!(ready.trim(), "ready");
        let observed = observed.unwrap();
        let reported = hide_platform::path::to_wire(&observed).unwrap();
        let check = |path: &std::path::Path| {
            let root = hide_host::register::check(path, None, home.path())
                .unwrap()
                .root;
            let pane = same_spelling(&reported).unwrap();
            assert!(
                hide_platform::path::same_device_folder(&pane, &root),
                "{pane} vs {root}"
            );
            let alias = same_spelling(path.to_str().unwrap()).unwrap();
            assert!(
                hide_platform::path::same_device_folder(&alias, &root),
                "{alias} vs {root}"
            );
        };
        check(&folder);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let long = hide_platform::fs::identity::canonical(&folder).unwrap();
            let mut alternate = long.to_str().unwrap().to_owned();
            alternate[..1].make_ascii_lowercase();
            check(std::path::Path::new(&alternate));
            check(std::path::Path::new(&format!(r"\\?\{alternate}")));
            // %~fsI returns the full name when 8.3 generation is off.
            let short = Command::new("cmd.exe")
                .current_dir(&folder)
                .args(["/d", "/q", "/u", "/c"])
                .raw_arg("for %I in (.) do @echo %~fsI")
                .output()
                .unwrap();
            assert!(short.status.success());
            let units: Vec<_> = short
                .stdout
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            let short = String::from_utf16(&units).unwrap();
            check(std::path::Path::new(short.trim()));
        }
    }

    /// The screens' hub, as what reached it in order.
    struct Hub(Mutex<Sender<Drawn>>);

    impl OutputSink for Hub {
        fn key_refused(
            &self,
            _pane: &str,
            _kind: &'static str,
            _senders: hide_node::terminal::KeySenders,
        ) -> bool {
            true
        }

        fn output(&self, pane: &str, bytes: &[u8], full: bool) {
            let _ = lock(&self.0).send(Drawn::Output(pane.to_owned(), bytes.to_vec(), full));
        }
        fn forget(&self, pane: &str) {
            let _ = lock(&self.0).send(Drawn::Forgot(pane.to_owned()));
        }
        fn clipboard(&self, _pane: &str, _text: &[u8]) {}
    }

    /// The screens' refusals, as they reached them.
    struct Refusals(Mutex<Sender<TerminalReport>>);

    impl ReportSink for Refusals {
        fn report(&self, report: TerminalReport) {
            let _ = lock(&self.0).send(report);
        }
    }

    /// A tap over `file` whose hub and list changes a test reads.
    fn tap(file: &Path) -> (Arc<GuestTap>, Receiver<Drawn>, Receiver<()>) {
        let (tap, drawn, changed, _) = reporting_tap(file);
        (tap, drawn, changed)
    }

    /// [`tap`], with what it refused to the screens.
    fn reporting_tap(
        file: &Path,
    ) -> (
        Arc<GuestTap>,
        Receiver<Drawn>,
        Receiver<()>,
        Receiver<TerminalReport>,
    ) {
        let (drawn, drawn_here) = mpsc::channel();
        let (changed, changed_here) = mpsc::channel();
        let (refused, refused_here) = mpsc::channel();
        let changed = Mutex::new(changed);
        let tap = GuestTap::open(
            "macbook",
            "0123456789abcdef",
            file.to_path_buf(),
            Arc::new(Hub(Mutex::new(drawn))),
            Arc::new(Refusals(Mutex::new(refused))),
            Box::new(move || {
                let _ = lock(&changed).send(());
            }),
        );
        (tap, drawn_here, changed_here, refused_here)
    }

    /// The next frame the host wrote to the node this test plays.
    pub(crate) fn heard(node: &mut LocalStream) -> ToNode {
        let mut prefix = [0u8; 4];
        node.read_exact(&mut prefix).unwrap();
        let mut body = vec![0u8; tap::frame_length(prefix).unwrap()];
        node.read_exact(&mut body).unwrap();
        ToNode::decode(body[0], &body[1..])
            .unwrap()
            .expect("a frame this build knows")
    }

    fn say(node: &mut LocalStream, frame: &ToHost) {
        node.write_all(&frame.encode().unwrap()).unwrap();
        node.flush().unwrap();
    }

    fn size(pane: &str, rows: u16, cols: u16) -> PaneSize {
        PaneSize {
            pane: pane.to_owned(),
            rows,
            cols,
        }
    }

    fn saved(file: &Path) -> Vec<(String, u16, u16)> {
        let listed: Panes = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(listed.version, panes::VERSION);
        listed
            .panes
            .into_iter()
            .map(|pane| (pane.pane, pane.rows, pane.cols))
            .collect()
    }

    /// A key for a guest's pane while no tap of its node is connected is
    /// refused to the screens under the pane's guest address, once a window
    /// per pane; the keys after it in the window are counted.
    #[test]
    fn a_key_no_connected_tap_takes_is_refused_once_a_pane() {
        let root = short_root();
        let file = root.path().join("h").join(panes::FILE);
        let (tap, _drawn, _changed, refused) = reporting_tap(&file);
        let typed = Instant::now();
        tap.type_into(
            KeyTarget::Pane("w1:p1".into()),
            ScreenInput::Keys(b"ls\r".to_vec()),
            1,
        );
        // The keys after it are in its window by the time they are given,
        // however long the first one's refusal took to tell.
        for _ in 0..2 {
            tap.refuse_key("w1:p1", typed);
        }
        let report = refused.recv_timeout(WITHIN).expect("the key was refused");
        assert!(matches!(
            &report,
            TerminalReport::Error { pane, kind, .. }
                if *pane == guest_pane_id("macbook", "w1:p1") && kind == "terminal.input_discarded"
        ));
        assert!(refused.try_recv().is_err(), "told once, then counted");
        let counted = lock(&tap.state).refused.close();
        assert_eq!(counted.len(), 1);
        assert_eq!(counted[0].count, 2);
    }

    /// A tap let go before its guest's folder goes writes nothing into the
    /// folder again, whatever its node still sends: a frame taken after it
    /// leaves no pane list behind.
    #[test]
    fn a_tap_let_go_writes_nothing_into_the_guests_folder() {
        let root = short_root();
        let file = root.path().join("h").join(panes::FILE);
        let (tap, _drawn, _changed) = tap(&file);
        tap.let_go();
        tap.take(ToHost::Welcome {
            version: tap::NEWEST_TAP,
            panes: vec![size("w1:p1", 24, 80)],
        });
        tap.take(ToHost::Pane(size("w1:p2", 24, 80)));
        assert!(!file.exists());
        assert!(!root.path().join("h").exists());
    }

    /// The node's refusal of keys this machine typed reaches the screens
    /// under the pane's guest address, in the node's kind, once a window; a
    /// kind this build does not know stays in the log.
    #[test]
    fn a_nodes_refusal_of_the_keys_typed_here_reaches_the_screens() {
        let root = short_root();
        let file = root.path().join("h").join(panes::FILE);
        let endpoint = root.path().join("tap.sock");
        let listener = LocalListener::bind(&endpoint).unwrap();
        let (tap, _drawn, _changed, refused) = reporting_tap(&file);
        tap.attach(&endpoint);
        let mut node = listener.accept().unwrap();
        assert!(matches!(heard(&mut node), ToNode::Hello { .. }));
        for kind in [
            "terminal.input_some_later_kind",
            "terminal.input_discarded",
            "terminal.input_discarded",
        ] {
            say(
                &mut node,
                &ToHost::Refused {
                    pane: "w1:p1".to_owned(),
                    kind: kind.to_owned(),
                },
            );
        }
        let report = refused.recv_timeout(WITHIN).expect("the refusal was told");
        assert!(matches!(
            &report,
            TerminalReport::Error { pane, kind, .. }
                if *pane == guest_pane_id("macbook", "w1:p1") && kind == "terminal.input_discarded"
        ));
        assert!(
            refused.recv_timeout(Duration::from_millis(200)).is_err(),
            "told once a window"
        );
    }

    /// with-hide/hide issue 2952: a screen's paste reaches a node that welcomed
    /// the tap at its paste version as a paste, for the pane's holder to
    /// wrap, and one of an older build, which would skip that frame, as the
    /// keys it took before.
    #[test]
    fn a_paste_goes_as_one_only_to_a_node_that_reads_it() {
        let root = short_root();
        let file = root.path().join("h").join(panes::FILE);
        let endpoint = root.path().join("tap.sock");
        let listener = LocalListener::bind(&endpoint).unwrap();
        let (tap, _drawn, changed) = tap(&file);
        // Each node lists a pane of its own, so its welcome changes the list.
        for (version, pane, pasted_as) in [
            (tap::OLDEST_TAP, "w1:p1", "input"),
            (tap::PASTE_TAP, "w2:p1", "paste"),
        ] {
            tap.attach(&endpoint);
            let mut node = listener.accept().unwrap();
            assert!(matches!(heard(&mut node), ToNode::Hello { .. }));
            say(
                &mut node,
                &ToHost::Welcome {
                    version,
                    panes: vec![size(pane, 24, 80)],
                },
            );
            changed.recv_timeout(WITHIN).expect("the welcome was read");
            tap.type_into(
                KeyTarget::Pane(pane.into()),
                ScreenInput::Paste(b"a\rb".to_vec()),
                1,
            );
            let expected = match pasted_as {
                "input" => ToNode::Input {
                    pane: pane.to_owned(),
                    bytes: b"a\rb".to_vec(),
                },
                _ => ToNode::Paste {
                    pane: pane.to_owned(),
                    text: b"a\rb".to_vec(),
                },
            };
            assert_eq!(heard(&mut node), expected, "a node on tap {version}");
        }
    }

    /// with-hide/hide issue 3903: a send's text and Enter reach a node that
    /// welcomed the tap at its submit version as one submission, which the
    /// node types with the prompt's gap, and one of an older build, which
    /// would skip that frame, as the keys they were before.
    #[test]
    fn a_prompt_goes_as_a_submission_only_to_a_node_that_reads_one() {
        let root = short_root();
        let file = root.path().join("h").join(panes::FILE);
        let endpoint = root.path().join("tap.sock");
        let listener = LocalListener::bind(&endpoint).unwrap();
        let (tap, _drawn, changed) = tap(&file);
        for (version, pane, submitted) in [
            (tap::PASTE_TAP, "w1:p1", false),
            (tap::SUBMIT_TAP, "w2:p1", true),
        ] {
            tap.attach(&endpoint);
            let mut node = listener.accept().unwrap();
            assert!(matches!(heard(&mut node), ToNode::Hello { .. }));
            say(
                &mut node,
                &ToHost::Welcome {
                    version,
                    panes: vec![size(pane, 24, 80)],
                },
            );
            changed.recv_timeout(WITHIN).expect("the welcome was read");
            assert!(tap.type_prompt(pane, "codex", b"/status".to_vec()));
            let expected = if submitted {
                ToNode::Submit {
                    pane: pane.to_owned(),
                    agent: "codex".to_owned(),
                    text: b"/status".to_vec(),
                }
            } else {
                ToNode::Input {
                    pane: pane.to_owned(),
                    bytes: b"/status\r".to_vec(),
                }
            };
            assert_eq!(heard(&mut node), expected, "a node on tap {version}");
        }
        // No node is connected: nothing took it.
        tap.detach();
        assert!(!tap.type_prompt("w2:p1", "codex", b"/status".to_vec()));
    }

    #[test]
    fn a_guests_panes_are_listed_drawn_and_typed_into_and_the_list_outlives_the_tap() {
        let root = short_root();
        let file = root.path().join("h").join(panes::FILE);
        let endpoint = root.path().join("tap.sock");
        let listener = LocalListener::bind(&endpoint).unwrap();
        let (tap, drawn, changed) = tap(&file);
        assert!(tap.panes().is_empty());

        tap.attach(&endpoint);
        let mut node = listener.accept().unwrap();
        assert_eq!(
            heard(&mut node),
            ToNode::Hello {
                oldest: tap::OLDEST_TAP,
                newest: tap::NEWEST_TAP,
            }
        );
        say(
            &mut node,
            &ToHost::Welcome {
                version: tap::NEWEST_TAP,
                panes: vec![size("w1:p1", 24, 80)],
            },
        );
        changed.recv_timeout(WITHIN).expect("the list changed");
        assert_eq!(saved(&file), [("w1:p1".to_owned(), 24, 80)]);
        let first_seen = tap.panes()[0].since_unix_ms;

        // Output of a pane the list never held goes nowhere; a listed
        // pane's reaches the hub under the guest's address, and the grid it
        // was drawn at is kept.
        say(
            &mut node,
            &ToHost::Output {
                pane: "w9:p9".to_owned(),
                full: true,
                rows: 24,
                cols: 80,
                bytes: b"stray".to_vec(),
            },
        );
        say(
            &mut node,
            &ToHost::Output {
                pane: "w1:p1".to_owned(),
                full: true,
                rows: 30,
                cols: 100,
                bytes: b"hello".to_vec(),
            },
        );
        assert_eq!(
            drawn.recv_timeout(WITHIN).unwrap(),
            Drawn::Output(
                "guest:macbook:pane:w1:p1".to_owned(),
                b"hello".to_vec(),
                true
            )
        );
        assert_eq!(saved(&file), [("w1:p1".to_owned(), 30, 100)]);
        assert!(
            changed.try_recv().is_err(),
            "a grid is no change of the list"
        );

        // A send from this machine's CLI asks first whether the node is
        // there for the pane.
        let permitted = |pane: &str| {
            hide_node_link::terminal::wait_for_input_permit(tap.as_ref(), pane, 3).is_ok()
        };
        assert!(permitted("w1:p1"));
        assert!(!permitted("w9:p9"), "a pane the guest does not have");

        // What a screen of this machine does reaches the node by the
        // node's own pane id.
        tap.type_into(
            KeyTarget::Pane("w1:p1".to_owned()),
            ScreenInput::Keys(b"ls\n".to_vec()),
            0,
        );
        assert_eq!(
            heard(&mut node),
            ToNode::Input {
                pane: "w1:p1".to_owned(),
                bytes: b"ls\n".to_vec(),
            }
        );
        tap.view(
            "w1:p1",
            GridSize {
                rows: 40,
                cols: 120,
            },
            true,
        );
        assert_eq!(
            heard(&mut node),
            ToNode::Resize {
                pane: "w1:p1".to_owned(),
                rows: 40,
                cols: 120,
            }
        );
        assert_eq!(
            heard(&mut node),
            ToNode::Redraw {
                pane: "w1:p1".to_owned()
            }
        );
        // A close is answered once the node said the pane is gone.
        let closing = std::thread::spawn({
            let tap = Arc::clone(&tap);
            move || tap.terminate("w1:p1")
        });
        assert_eq!(
            heard(&mut node),
            ToNode::Terminate {
                pane: "w1:p1".to_owned()
            }
        );

        say(&mut node, &ToHost::Pane(size("w1:p2", 0, 0)));
        changed.recv_timeout(WITHIN).expect("a pane joined");
        // D-55: the folder a pane was started in joins the list, spelled as
        // a caller's own folder is on this machine; one for a pane the
        // list does not hold is dropped.
        let started_in = hide_platform::path::to_wire(root.path()).unwrap();
        for pane in ["w9:p9", "w1:p2"] {
            say(
                &mut node,
                &ToHost::Folder {
                    pane: pane.to_owned(),
                    folder: started_in.clone(),
                },
            );
        }
        changed.recv_timeout(WITHIN).expect("a folder was told");
        let folder = hide_platform::path::to_wire(
            &hide_platform::fs::identity::canonical(root.path()).unwrap(),
        )
        .unwrap();
        let folder_of = |tap: &GuestTap, pane: &str| {
            tap.panes()
                .into_iter()
                .find(|listed| listed.pane == pane)
                .and_then(|listed| listed.folder)
        };
        assert_eq!(folder_of(&tap, "w1:p2"), Some(folder.clone()));
        assert_eq!(folder_of(&tap, "w1:p1"), None);
        say(
            &mut node,
            &ToHost::Gone {
                pane: "w1:p1".to_owned(),
            },
        );
        assert_eq!(
            drawn.recv_timeout(WITHIN).unwrap(),
            Drawn::Forgot("guest:macbook:pane:w1:p1".to_owned())
        );
        changed.recv_timeout(WITHIN).expect("a pane left");
        assert_eq!(saved(&file), [("w1:p2".to_owned(), 0, 0)]);
        assert_eq!(closing.join().unwrap(), Ok(()));

        // The node ends with the close written to it and not carried out:
        // no close is claimed for a pane that still runs.
        let closing = std::thread::spawn({
            let tap = Arc::clone(&tap);
            move || tap.terminate("w1:p2")
        });
        assert_eq!(
            heard(&mut node),
            ToNode::Terminate {
                pane: "w1:p2".to_owned()
            }
        );
        drop(node);
        assert_eq!(
            closing.join().unwrap(),
            Err("node_unavailable"),
            "a close its node did not carry out is no close"
        );
        assert_eq!(
            tap.terminate("w1:p2"),
            Err("node_unavailable"),
            "a close its node could not hear is no close"
        );

        // The node ends; the list is the file's, for the next start of
        // this daemon.
        tap.detach();
        assert!(
            !hide_node_link::terminal::wait_for_input_permit(tap.as_ref(), "w1:p2", 3).is_ok(),
            "a pane whose node is away takes no input"
        );
        assert_eq!(tap.terminate("w1:p2"), Err("node_unavailable"));
        let (again, _drawn, _changed) = self::tap(&file);
        let listed = again.panes();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].pane, "w1:p2");
        assert!(listed[0].since_unix_ms >= first_seen);
        assert_eq!(
            listed[0].folder,
            Some(folder.clone()),
            "the folder is the file's too"
        );
        // The host must keep the folder through the first list, before
        // the node repeats its Folder frame, even for an undrawn pane.
        again.take(ToHost::Welcome {
            version: tap::NEWEST_TAP,
            panes: vec![size("w1:p2", 0, 0)],
        });
        let restored = again.panes();
        assert_eq!(restored[0].folder.as_ref(), Some(&folder));
        assert_eq!(restored[0].since_unix_ms, listed[0].since_unix_ms);
    }

    fn names(tap: &GuestTap) -> Vec<(String, Option<String>)> {
        tap.panes()
            .into_iter()
            .map(|pane| (pane.pane, pane.name))
            .collect()
    }

    fn told(names: &[(&str, &str)]) -> HashMap<String, Work> {
        names
            .iter()
            .map(|(pane, name)| {
                let work = Work {
                    pane: (*pane).to_owned(),
                    name: Some((*name).to_owned()),
                    branch: None,
                    mark: None,
                    agent: None,
                };
                ((*pane).to_owned(), work)
            })
            .collect()
    }

    fn standing(tap: &GuestTap) -> Vec<(String, Option<String>, Option<String>)> {
        tap.marked()
            .into_iter()
            .map(|(pane, mark)| (pane.pane, pane.branch, mark))
            .collect()
    }

    /// B10: a pane's branch, agent and mark come with its name; the branch
    /// and agent are kept through a restart with the guest away, the mark
    /// is not, and the guest's core going away takes the marks and leaves
    /// the rest.
    #[test]
    fn a_guests_panes_take_the_branch_agent_and_mark_its_core_told_and_lose_the_mark_when_it_is_away()
     {
        let root = short_root();
        let file = root.path().join("h").join(panes::FILE);
        let endpoint = root.path().join("tap.sock");
        let listener = LocalListener::bind(&endpoint).unwrap();
        let (tap, _drawn, changed) = tap(&file);
        tap.attach(&endpoint);
        let mut node = listener.accept().unwrap();
        heard(&mut node);
        say(
            &mut node,
            &ToHost::Welcome {
                version: tap::NEWEST_TAP,
                panes: vec![size("w1:p1", 24, 80)],
            },
        );
        changed.recv_timeout(WITHIN).expect("the list changed");
        let work = |mark: &str| -> HashMap<String, Work> {
            HashMap::from([(
                "w1:p1".to_owned(),
                Work {
                    pane: "w1:p1".to_owned(),
                    name: None,
                    branch: Some("m75-relay".to_owned()),
                    mark: Some(mark.to_owned()),
                    agent: Some("codex".to_owned()),
                },
            )])
        };
        tap.name(&work("going"));
        changed
            .recv_timeout(WITHIN)
            .expect("the branch and mark were told");
        let going = [(
            "w1:p1".to_owned(),
            Some("m75-relay".to_owned()),
            Some("going".to_owned()),
        )];
        assert_eq!(standing(&tap), going);
        tap.name(&work("going"));
        assert!(changed.try_recv().is_err(), "the same work is no change");
        // The mark alone moves: the rows change.
        tap.name(&work("turn"));
        changed.recv_timeout(WITHIN).expect("a mark moved");
        assert_eq!(standing(&tap)[0].2.as_deref(), Some("turn"));

        // The guest's core goes away: the mark goes, the branch stays.
        tap.away();
        changed.recv_timeout(WITHIN).expect("the mark went");
        let away = [("w1:p1".to_owned(), Some("m75-relay".to_owned()), None)];
        assert_eq!(standing(&tap), away);
        tap.away();
        assert!(changed.try_recv().is_err(), "nothing more to take");

        // The file keeps the branch and no mark.
        tap.name(&work("going"));
        changed.recv_timeout(WITHIN).expect("told again");
        tap.detach();
        let (read, _drawn, _changed) = self::tap(&file);
        assert_eq!(standing(&read), away);
        assert_eq!(
            read.panes()[0].agent.as_deref(),
            Some("codex"),
            "the file keeps the agent"
        );
    }

    /// B10: a pane reads by the name the guest's core told, whether the
    /// name came before the node listed the pane or after; the file keeps
    /// the names while the guest is away and through a new welcome, and a
    /// pane the next list leaves out loses its name.
    #[test]
    fn a_guests_panes_take_the_names_its_core_told_and_keep_them_while_it_is_away() {
        let root = short_root();
        let file = root.path().join("h").join(panes::FILE);
        let endpoint = root.path().join("tap.sock");
        let listener = LocalListener::bind(&endpoint).unwrap();
        let (tap, _drawn, changed) = tap(&file);
        tap.attach(&endpoint);
        let mut node = listener.accept().unwrap();
        heard(&mut node);
        say(
            &mut node,
            &ToHost::Welcome {
                version: tap::NEWEST_TAP,
                panes: vec![size("w1:p1", 24, 80)],
            },
        );
        changed.recv_timeout(WITHIN).expect("the list changed");

        tap.name(&told(&[("w1:p1", "로그인 고치기"), ("w1:p2", "배포 확인")]));
        changed.recv_timeout(WITHIN).expect("a name was told");
        assert_eq!(
            names(&tap),
            [("w1:p1".to_owned(), Some("로그인 고치기".to_owned()))]
        );
        // The node lists the pane after its name came.
        say(&mut node, &ToHost::Pane(size("w1:p2", 24, 80)));
        changed.recv_timeout(WITHIN).expect("a pane joined");
        let both = [
            ("w1:p1".to_owned(), Some("로그인 고치기".to_owned())),
            ("w1:p2".to_owned(), Some("배포 확인".to_owned())),
        ];
        assert_eq!(names(&tap), both);
        tap.name(&told(&[("w1:p1", "로그인 고치기"), ("w1:p2", "배포 확인")]));
        assert!(changed.try_recv().is_err(), "the same names are no change");

        // The guest is away and this daemon starts again: the file's names
        // stand, through the welcome of the node that comes back.
        tap.detach();
        let (again, _drawn, changed) = self::tap(&file);
        assert_eq!(names(&again), both);
        let endpoint = root.path().join("tap-2.sock");
        let listener = LocalListener::bind(&endpoint).unwrap();
        again.attach(&endpoint);
        let mut node = listener.accept().unwrap();
        heard(&mut node);
        say(
            &mut node,
            &ToHost::Welcome {
                version: tap::NEWEST_TAP,
                panes: vec![
                    size("w1:p1", 24, 80),
                    size("w1:p2", 24, 80),
                    size("w1:p3", 24, 80),
                ],
            },
        );
        changed.recv_timeout(WITHIN).expect("a pane joined");
        assert_eq!(
            names(&again),
            [
                ("w1:p1".to_owned(), Some("로그인 고치기".to_owned())),
                ("w1:p2".to_owned(), Some("배포 확인".to_owned())),
                ("w1:p3".to_owned(), None),
            ]
        );

        // The core's next list is whole: a pane it leaves out has no name.
        again.name(&told(&[("w1:p2", "배포 다시 확인")]));
        changed.recv_timeout(WITHIN).expect("a name moved");
        let renamed = [
            ("w1:p1".to_owned(), None),
            ("w1:p2".to_owned(), Some("배포 다시 확인".to_owned())),
            ("w1:p3".to_owned(), None),
        ];
        assert_eq!(names(&again), renamed);
        let (read, _drawn, _changed) = self::tap(&file);
        assert_eq!(names(&read), renamed, "the file holds the names told");
    }

    #[test]
    fn a_node_that_names_more_panes_than_a_list_holds_has_the_rest_unlisted() {
        let root = short_root();
        let file = root.path().join("h").join(panes::FILE);
        let endpoint = root.path().join("tap.sock");
        let listener = LocalListener::bind(&endpoint).unwrap();
        let (tap, _drawn, changed) = tap(&file);
        tap.attach(&endpoint);
        let mut node = listener.accept().unwrap();
        heard(&mut node);

        // The frame itself refuses a pane id too long to list; the count
        // is this end's to hold.
        say(
            &mut node,
            &ToHost::Welcome {
                version: tap::NEWEST_TAP,
                panes: (0..=MAX_PANES)
                    .map(|index| size(&format!("w1:p{index}"), 24, 80))
                    .collect(),
            },
        );
        changed.recv_timeout(WITHIN).expect("the list changed");
        assert_eq!(tap.panes().len(), MAX_PANES);
        say(&mut node, &ToHost::Pane(size("w2:p1", 24, 80)));
        say(
            &mut node,
            &ToHost::Gone {
                pane: "w1:p0".to_owned(),
            },
        );
        changed.recv_timeout(WITHIN).expect("a pane left");
        let listed = saved(&file);
        assert_eq!(listed.len(), MAX_PANES - 1);
        assert!(
            listed.iter().all(|(pane, ..)| pane != "w2:p1"),
            "a pane named while the list was full is not listed"
        );
    }
}
