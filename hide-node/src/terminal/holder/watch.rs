//! Each holder pane's facts, followed for the core's own engine (PRD
//! engine-bundle-3-core-owns D-18, D-21): one watch connection per pane the
//! node started or found running, beside its screen connection and never
//! counted against the attach cap, so a pane no screen shows is followed as
//! one that is shown.
//!
//! A watch is read on a thread of its own, which tells the engine's sink the
//! pane's facts each time the holder sends them. The node keeps each pane's
//! screen rules and gives its holder the first rule set its evaluator can
//! read; when none fits, the pane's screen reads [`NO_RULES_FOR_HOLDER`]. A
//! holder answers each rule set with its facts, so the sink hears the pane
//! read by its new rules from the watch's own thread, in order with every
//! other facts of the pane. A holder built before watches refuses the
//! opening, and its pane is told once that it reads [`UNSUPPORTED_HOLDER`].
//! A watch that ends because its pane's program exited (`ProgramExited`)
//! forgets the pane and tells the node's [`super::Ends`] watch once, so an
//! unattached pane leaves its engine just as an attached one does. A watch
//! that ends for a node-requested terminate forgets the pane without telling
//! [`super::Ends`]. A watch that ends any other way than with its pane tells
//! the pane once that its screen reads [`WATCH_LOST`], and its thread opens
//! it again after each of [`RETRY_SECONDS`], as the pane's screen connection
//! is, until its holder is heard: a holder closes a watch it could not write,
//! which is what a node that was stopped or starved for a few seconds comes
//! back to. It is not opened again where that cannot help or is not this
//! node's to do ([`super::super::final_close`]: another watch took the pane,
//! or the holder speaks a version this build does not), and never once the
//! pane's record says its holder ended ([`HolderNow`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hide_holder_protocol::{
    Capability, CloseReason, Facts, HolderMessage, LineEditing, OpenError, ScreenRead as WireRead,
    ScreenState as WireState, WatchMessage, Watching, read_watch_holder, write_watch,
};
use hide_node_link::holders::{
    ForegroundProgram, HolderError, NO_RULES_FOR_HOLDER, PaneFacts, PaneFactsSink, ScreenRead,
    ScreenRules, ScreenState, UNSUPPORTED_HOLDER, WATCH_LOST,
};
use hide_platform::ipc::{LocalStream, ShutdownHandle};
use serde_json::json;

use super::super::{RETRY_SECONDS, final_close};
use super::{Ends, OPEN_LIMIT, category};

/// How long one rule set may take to reach a holder.
const WRITE_LIMIT: Duration = Duration::from_secs(5);

/// What a pane's record says of its holder before a lost watch of it is
/// opened again.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum HolderNow {
    /// Nothing says it ended.
    Runs,
    /// The pane's program exited on its own while no watch heard it.
    ProgramExited,
    /// It ended any other way.
    Ended,
}

/// Reads [`HolderNow`] of a pane; `None` once the node that follows it is
/// gone.
type HolderRead = Box<dyn Fn(&str) -> Option<HolderNow> + Send + Sync>;

/// The watches of a node's holder panes, one entry per pane started, found
/// running or found too old, so no more than the holders the node keeps.
pub(super) struct Watches {
    panes: Mutex<BTreeMap<String, Watched>>,
    /// Told when a pane's watch gives way to a later one or to none, so a
    /// thread waiting to open it again ends.
    replaced: Condvar,
    /// The wait before each time a lost watch is opened again, until its
    /// holder is heard; past the last it is left lost.
    waits: [Duration; RETRY_SECONDS.len()],
    holder: HolderRead,
    sink: Mutex<Option<PaneFactsSink>>,
    ends: Arc<Ends>,
    /// Held across each call of the sink, so the sink hears a pane's facts
    /// in the order they were read. [`Watches::set_rules`] never takes it,
    /// so a sink may give rules from inside its call.
    order: Mutex<()>,
    /// The last generation given a watch, of any pane: one is never given
    /// twice, so a watch of a pane forgotten and watched again, or retired
    /// for a renewal, changes nothing when it ends after the next one began.
    generations: Mutex<u64>,
}

/// One pane as its watch knows it.
#[derive(Default)]
struct Watched {
    /// No core decision yet, or its explicit rules/removal. Reconnecting
    /// must not turn an undecided value into a removal on a live holder.
    rules: Option<Option<ScreenRules>>,
    /// A thread follows the pane: opening its watch or reading it. One that
    /// waits to open a lost watch again does not, so a start of the pane
    /// meanwhile opens it at once.
    following: bool,
    /// How many times its lost watch was opened again since its holder was
    /// last heard.
    tries: usize,
    /// The watch open now, if one is.
    open: Option<Open>,
    /// The generation of the pane's latest watch, never one given before
    /// ([`Watches::generations`]), so the thread of an earlier one changes
    /// nothing.
    generation: u64,
    /// The facts the holder last sent, as it sent them, which a sink set
    /// later is told again.
    last: Option<PaneFacts>,
    /// No rule set fits the holder's evaluator.
    no_fit: bool,
}

struct Open {
    writer: Arc<Mutex<LocalStream>>,
    shutdown: ShutdownHandle,
    /// The holder's screen rule evaluator.
    engine: u32,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Watches {
    pub(super) fn new(
        ends: Arc<Ends>,
        holder: impl Fn(&str) -> Option<HolderNow> + Send + Sync + 'static,
    ) -> Self {
        Self {
            panes: Mutex::default(),
            replaced: Condvar::new(),
            waits: RETRY_SECONDS.map(Duration::from_secs),
            holder: Box::new(holder),
            sink: Mutex::default(),
            ends,
            order: Mutex::default(),
            generations: Mutex::default(),
        }
    }

    /// Tells `sink` each pane's facts from now on, and at once the last
    /// facts of every pane heard from before it.
    pub(super) fn set_sink(&self, sink: PaneFactsSink) {
        let _order = locked(&self.order);
        *locked(&self.sink) = Some(Arc::clone(&sink));
        let known: Vec<(String, PaneFacts)> = locked(&self.panes)
            .iter()
            .filter_map(|(pane, watched)| Some((pane.clone(), watched.told()?)))
            .collect();
        for (pane, facts) in known {
            sink(&pane, &facts);
        }
    }

    /// Changes what the node knows of `pane` by `change`, under the lock of
    /// its panes, and tells the sink the facts `change` answers, in order
    /// with every other pane's.
    fn deliver(
        &self,
        pane: &str,
        change: impl FnOnce(&mut BTreeMap<String, Watched>) -> Option<PaneFacts>,
    ) {
        let _order = locked(&self.order);
        let facts = change(&mut locked(&self.panes));
        let sink = locked(&self.sink).clone();
        if let (Some(sink), Some(facts)) = (sink, facts) {
            sink(pane, &facts);
        }
    }

    /// Follows `pane`'s holder at `socket` on a thread of its own, unless a
    /// thread already follows it.
    pub(super) fn watch(self: &Arc<Self>, pane: &str, socket: PathBuf) {
        let Some(generation) = self.begin(pane) else {
            return;
        };
        let watches = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("hide-node-pane-facts".into())
            .spawn({
                let pane = pane.to_owned();
                move || watches.follow(&pane, &socket, generation)
            });
        if let Err(error) = spawned {
            if let Some(watched) = locked(&self.panes).get_mut(pane) {
                watched.following = false;
            }
            crate::diagnostic!(json!({
                "component": "pane_holder",
                "kind": "pane_holder.watch_not_started",
                "pane_id": pane,
                "message": error.to_string(),
            }));
        }
    }

    /// The pane's holder, of `version`, sends no facts: a node too new to
    /// speak to it at all found it (`watch` none), or its watch was refused
    /// (`watch` the generation of that watch, still the pane's). Its pane is
    /// told so once.
    pub(super) fn unsupported(&self, pane: &str, watch: Option<u64>, version: u16) {
        crate::diagnostic!(json!({
            "component": "pane_holder",
            "kind": "pane_holder.facts_unsupported",
            "pane_id": pane,
            "holder_version": version,
        }));
        self.deliver(pane, |panes| {
            let watched = match watch {
                None => panes.entry(pane.to_owned()).or_default(),
                Some(generation) => panes
                    .get_mut(pane)
                    .filter(|watched| watched.generation == generation)?,
            };
            watched.no_fit = false;
            watched.last = Some(unsupported());
            watched.told()
        });
    }

    /// A thread is to follow `pane`: the generation of its watch, or `None`
    /// when a thread follows it already.
    fn begin(&self, pane: &str) -> Option<u64> {
        let mut panes = locked(&self.panes);
        let watched = panes.entry(pane.to_owned()).or_default();
        if watched.following {
            return None;
        }
        watched.following = true;
        watched.tries = 0;
        watched.generation = self.next_generation();
        self.replaced.notify_all();
        Some(watched.generation)
    }

    fn next_generation(&self) -> u64 {
        let mut last = locked(&self.generations);
        *last += 1;
        *last
    }

    /// The pane's holder is ended to be replaced (a renewal): its watch
    /// ends, what that watch's end says changes nothing of the pane, and its
    /// rules and last facts are kept for the next watch of it.
    pub(super) fn retire(&self, pane: &str) {
        let open = {
            let mut panes = locked(&self.panes);
            let Some(watched) = panes.get_mut(pane) else {
                return;
            };
            watched.following = false;
            watched.generation = self.next_generation();
            self.replaced.notify_all();
            watched.open.take()
        };
        if let Some(open) = open {
            open.shutdown.shutdown();
        }
    }

    /// The pane ended or was forgotten: its watch ends and nothing of it is
    /// kept.
    pub(super) fn forget(&self, pane: &str) {
        let removed = locked(&self.panes).remove(pane);
        self.replaced.notify_all();
        if let Some(open) = removed.and_then(|watched| watched.open) {
            open.shutdown.shutdown();
        }
    }

    /// Keeps `rules` for `pane` and gives its holder the first set it can
    /// read, when a watch is open; the holder answers with its facts, read
    /// by them. Never calls the sink.
    pub(super) fn set_rules(
        &self,
        pane: &str,
        rules: Option<ScreenRules>,
    ) -> Result<(), HolderError> {
        let send = {
            let mut panes = locked(&self.panes);
            let Some(watched) = panes.get_mut(pane) else {
                return Err(HolderError::NoPane {
                    message: format!("pane {pane} has no holder on this machine"),
                });
            };
            watched.rules = Some(rules);
            match &watched.open {
                Some(open) => {
                    let (manifest, no_fit) =
                        choose(watched.rules.as_ref().and_then(Option::as_ref), open.engine);
                    watched.no_fit = no_fit;
                    Some((Arc::clone(&open.writer), manifest))
                }
                None => None,
            }
        };
        let Some((writer, manifest)) = send else {
            return Ok(());
        };
        send_rules(&writer, manifest).map_err(|error| HolderError::Unreachable {
            message: format!("pane {pane}'s holder could not be given its screen rules: {error}"),
        })
    }

    /// One watch's thread: opens it, gives the holder its rules, and tells
    /// the sink each facts the holder sends until the watch ends, then what
    /// its end means for the pane; and all of it again after a wait, when it
    /// was lost and its holder may still run.
    fn follow(&self, pane: &str, socket: &Path, generation: u64) {
        loop {
            let ended = self.read_watch(pane, socket, generation);
            let again = matches!(ended, Ended::Lost { again: true, .. });
            self.ended(pane, generation, ended);
            if !again || !self.wait_to_follow_again(pane, generation) {
                return;
            }
            let Some(holder) = (self.holder)(pane) else {
                return;
            };
            // Taken up only now, so a watch of the pane that began while its
            // record was read is never replaced by this one.
            if !self.take_up(pane, generation) {
                return;
            }
            let ended = match holder {
                HolderNow::Runs => continue,
                HolderNow::ProgramExited => Ended::ProgramExited,
                HolderNow::Ended => Ended::Told,
            };
            not_followed_again(pane, "holder_ended");
            self.ended(pane, generation, ended);
            return;
        }
    }

    /// The thread of the pane's lost watch `generation` follows it again,
    /// unless the pane was forgotten or a later watch of it began.
    fn take_up(&self, pane: &str, generation: u64) -> bool {
        let mut panes = locked(&self.panes);
        let Some(watched) = panes
            .get_mut(pane)
            .filter(|watched| watched.generation == generation)
        else {
            return false;
        };
        watched.following = true;
        watched.tries += 1;
        true
    }

    /// Waits out the next of the waits before the pane's lost watch, of
    /// `generation`, is opened again. Answers whether it may be: not past the
    /// last wait, and not once the pane was forgotten or a later watch of it
    /// began, which ends the wait at once.
    fn wait_to_follow_again(&self, pane: &str, generation: u64) -> bool {
        let of_pane = |panes: &BTreeMap<String, Watched>| {
            panes
                .get(pane)
                .filter(|watched| watched.generation == generation)
                .map(|watched| watched.tries)
        };
        let panes = locked(&self.panes);
        let Some(tries) = of_pane(&panes) else {
            return false;
        };
        let Some(wait) = self.waits.get(tries) else {
            drop(panes);
            not_followed_again(pane, "retries_exhausted");
            return false;
        };
        self.replaced
            .wait_timeout_while(panes, *wait, |panes| of_pane(panes).is_some())
            .unwrap_or_else(PoisonError::into_inner)
            .1
            .timed_out()
    }

    /// What the end of the pane's watch of `generation` means for the pane;
    /// nothing, when a later watch of it began since.
    fn ended(&self, pane: &str, generation: u64, ended: Ended) {
        let current = locked(&self.panes)
            .get(pane)
            .is_some_and(|watched| watched.generation == generation);
        if let Ended::Lost { why, .. } = &ended
            && current
        {
            crate::diagnostic!(json!({
                "component": "pane_holder",
                "kind": "pane_holder.watch_lost",
                "pane_id": pane,
                "message": why,
            }));
        }
        let mut tell_ended = false;
        self.deliver(pane, |panes| {
            let watched = panes
                .get_mut(pane)
                .filter(|watched| watched.generation == generation)?;
            watched.following = false;
            watched.open = None;
            match ended {
                // The pane's program exited on its own: forget the watch and
                // tell the engine's end watch (deduplicated with any attached
                // screen connection in `Ends`).
                Ended::ProgramExited => {
                    panes.remove(pane);
                    tell_ended = true;
                    None
                }
                // The node asked the pane to end: forget the watch without
                // telling `Ends` (an engine close removes the pane itself; a
                // host close tells through `Holders::end_for_host`).
                Ended::Terminated => {
                    panes.remove(pane);
                    None
                }
                // What the holder last said may have moved since: the pane
                // stays known, its screen read as unknown with why, told once
                // however often opening it again fails.
                Ended::Lost { .. } => {
                    let mut last = watched.last.clone().unwrap_or_default();
                    last.program_status = None;
                    last.screen = ScreenRead::Unknown {
                        reason: WATCH_LOST.to_owned(),
                    };
                    watched.no_fit = false;
                    if watched.last.as_ref() == Some(&last) {
                        return None;
                    }
                    watched.last = Some(last);
                    watched.told()
                }
                Ended::Told => None,
            }
        });
        if tell_ended {
            self.ends.tell(pane);
        }
    }

    /// Opens the watch and reads it until it ends: how it ended.
    fn read_watch(&self, pane: &str, socket: &Path, generation: u64) -> Ended {
        let opened = hide_holder_protocol::watch(
            socket,
            vec![
                Capability::Facts,
                Capability::ProgramPackage,
                Capability::LineEditing,
                Capability::ForegroundUnread,
                Capability::AlternateScreen,
                Capability::ProgramStatus,
            ],
            Instant::now() + OPEN_LIMIT,
        );
        if let Some(version) = sends_no_facts(&opened) {
            self.unsupported(pane, Some(generation), version);
            return Ended::Told;
        }
        let (mut stream, watching) = match opened {
            Ok(opened) => opened,
            Err(OpenError::Refused(closed)) => return Ended::of(closed.reason),
            Err(error) => {
                return Ended::Lost {
                    again: !matches!(error, OpenError::Unsupported { .. }),
                    why: format!("the watch did not open: {error}"),
                };
            }
        };
        let writer = Arc::new(Mutex::new(stream.duplicate()));
        // Reserve the first write before publishing Open. A newer decision
        // may then wait on this writer, but cannot be overwritten by the
        // initial decision. No panes lock is held across the write.
        let mut initial = locked(&writer);
        let first = {
            let mut panes = locked(&self.panes);
            let Some(watched) = panes
                .get_mut(pane)
                .filter(|watched| watched.generation == generation)
            else {
                return Ended::Told;
            };
            let first = watched
                .rules
                .as_ref()
                .map(|rules| choose(rules.as_ref(), watching.rules_engine));
            watched.no_fit = first.as_ref().is_some_and(|(_, no_fit)| *no_fit);
            watched.open = Some(Open {
                writer: Arc::clone(&writer),
                shutdown: stream.shutdown_handle(),
                engine: watching.rules_engine,
            });
            first.map(|(manifest, _)| manifest)
        };
        if let Some(first) = first
            && let Err(error) = write_rules(&mut initial, first)
        {
            crate::diagnostic!(json!({
                "component": "pane_holder",
                "kind": "pane_holder.rules_unsent",
                "pane_id": pane,
                "message": error.to_string(),
            }));
        }
        drop(initial);
        loop {
            match read_watch_holder(&mut stream, &watching.sends) {
                Ok(HolderMessage::Facts(facts)) => {
                    let facts = pane_facts(pane, facts);
                    let mut current = true;
                    let mut tries = 0;
                    self.deliver(pane, |panes| {
                        let Some(watched) = panes
                            .get_mut(pane)
                            .filter(|watched| watched.generation == generation)
                        else {
                            current = false;
                            return None;
                        };
                        tries = std::mem::take(&mut watched.tries);
                        watched.last = Some(facts);
                        watched.told()
                    });
                    if !current {
                        return Ended::Told;
                    }
                    if tries > 0 {
                        crate::diagnostic!(json!({
                            "component": "pane_holder",
                            "kind": "pane_holder.watch_followed_again",
                            "pane_id": pane,
                            "tries": tries,
                        }));
                    }
                }
                Ok(HolderMessage::Closed(closed)) => return Ended::of(closed.reason),
                Ok(other) => {
                    return Ended::Lost {
                        why: format!("a watch was sent {}", message_name(&other)),
                        again: true,
                    };
                }
                Err(error) => {
                    return Ended::Lost {
                        why: format!("the watch broke: {error}"),
                        again: true,
                    };
                }
            }
        }
    }
}

/// How a pane's watch ended.
enum Ended {
    /// The pane's program exited on its own: the pane is gone and the node
    /// tells its end watch once.
    ProgramExited,
    /// The node asked the pane to end: the pane is gone and the node's own
    /// close path handles it.
    Terminated,
    /// The pane was told what it reads (its holder sends no facts), or the
    /// watch is no longer the pane's: nothing more is said.
    Told,
    /// Any other way, with why, and whether opening the watch again may
    /// help: the pane's facts are not followed meanwhile.
    Lost { why: String, again: bool },
}

impl Ended {
    fn of(reason: CloseReason) -> Self {
        match reason {
            CloseReason::ProgramExited => Self::ProgramExited,
            CloseReason::Terminated => Self::Terminated,
            other => Self::Lost {
                why: format!("the holder closed the watch: {}", other.name()),
                again: final_close(category(other)).is_none(),
            },
        }
    }
}

/// Says that the pane's lost watch is not opened again, with why.
fn not_followed_again(pane: &str, reason: &str) {
    crate::diagnostic!(json!({
        "component": "pane_holder",
        "kind": "pane_holder.watch_not_followed_again",
        "pane_id": pane,
        "reason": reason,
    }));
}

/// The version of a holder built before what a node opened a connection for,
/// as its refusal says: it read the opening, a watch or an ask, as a first
/// message it does not know. The one place a node judges that.
pub(in crate::terminal) fn too_old(error: &OpenError) -> Option<u16> {
    match error {
        OpenError::Refused(closed)
            if matches!(
                closed.reason,
                CloseReason::HelloInvalid | CloseReason::ProtocolError
            ) =>
        {
            Some(closed.version)
        }
        _ => None,
    }
}

/// The version of a holder too old to send facts, as its answer to a watch
/// says: [`too_old`] for the opening, or a watch opened without facts.
fn sends_no_facts(opened: &Result<(LocalStream, Watching), OpenError>) -> Option<u16> {
    match opened {
        Err(error) => too_old(error),
        Ok((_, watching)) if !watching.sends.contains(&Capability::Facts) => Some(watching.version),
        Ok(_) => None,
    }
}

impl Watched {
    /// The facts the sink is told: the holder's, with the screen read as no
    /// rules for the holder while none fits.
    fn told(&self) -> Option<PaneFacts> {
        let mut facts = self.last.clone()?;
        if self.no_fit {
            facts.screen = ScreenRead::Unknown {
                reason: NO_RULES_FOR_HOLDER.to_owned(),
            };
        }
        Some(facts)
    }
}

/// The rule set a holder whose evaluator is `engine` is given, and whether
/// no set fits it: the first, by priority, it can read.
fn choose(rules: Option<&ScreenRules>, engine: u32) -> (Option<String>, bool) {
    let Some(rules) = rules else {
        return (None, false);
    };
    match rules
        .sets
        .iter()
        .find(|set| set.min_engine_version <= engine)
    {
        Some(set) => (Some(set.manifest.clone()), false),
        None => (None, !rules.sets.is_empty()),
    }
}

fn send_rules(writer: &Mutex<LocalStream>, manifest: Option<String>) -> std::io::Result<()> {
    let mut writer = locked(writer);
    write_rules(&mut writer, manifest)
}

fn write_rules(writer: &mut LocalStream, manifest: Option<String>) -> std::io::Result<()> {
    writer.set_deadline(Instant::now() + WRITE_LIMIT);
    write_watch(writer, &WatchMessage::Rules(manifest))
}

fn message_name(message: &HolderMessage) -> &'static str {
    match message {
        HolderMessage::Welcome(_) => "a welcome",
        HolderMessage::Answer(_) => "an answer",
        HolderMessage::Watching(_) => "a second watching",
        _ => "a screen message",
    }
}

fn unsupported() -> PaneFacts {
    PaneFacts {
        screen: ScreenRead::Unknown {
            reason: UNSUPPORTED_HOLDER.to_owned(),
        },
        ..PaneFacts::default()
    }
}

/// The holder's facts in the engine's words: its folder in the wire
/// spelling, which a folder that is not a whole path has none of.
fn pane_facts(pane: &str, facts: Facts) -> PaneFacts {
    let cwd = facts
        .cwd
        .and_then(|cwd| match hide_platform::path::to_wire(Path::new(&cwd)) {
            Ok(wire) => Some(wire),
            Err(error) => {
                crate::diagnostic!(json!({
                    "component": "pane_holder",
                    "kind": "pane_holder.cwd_unusable",
                    "pane_id": pane,
                    "message": error.to_string(),
                }));
                None
            }
        });
    PaneFacts {
        program_status: facts.program_status.flatten().map(|status| {
            Box::new(hide_node_link::holders::ProgramStatus {
                app: status.app,
                state: match status.state {
                    hide_holder_protocol::ProgramState::Idle => {
                        hide_node_link::holders::ProgramState::Idle
                    }
                    hide_holder_protocol::ProgramState::Working => {
                        hide_node_link::holders::ProgramState::Working
                    }
                    hide_holder_protocol::ProgramState::Blocked => {
                        hide_node_link::holders::ProgramState::Blocked
                    }
                    hide_holder_protocol::ProgramState::Done => {
                        hide_node_link::holders::ProgramState::Done
                    }
                    hide_holder_protocol::ProgramState::Error => {
                        hide_node_link::holders::ProgramState::Error
                    }
                },
            })
        }),
        cwd,
        title: facts.title,
        bells: facts.bells,
        prompts: facts.prompts,
        bracketed_paste: facts.bracketed_paste,
        line_editing: facts.line_editing.and_then(|editing| match editing {
            LineEditing::Edits => Some(true),
            LineEditing::ReadsKeys => Some(false),
            LineEditing::Unknown => None,
        }),
        foreground_unread: facts.foreground_unread == Some(true),
        shell_foreground: facts.foreground_unread == Some(false) && facts.foreground.is_none(),
        alternate_screen: facts.alternate_screen.unwrap_or(false),
        foreground: facts.foreground.map(|program| ForegroundProgram {
            pid: program.pid,
            name: program.name,
            package: program.package,
            argv: program.argv,
        }),
        screen: match facts.screen {
            WireRead::NoRules => ScreenRead::NoRules,
            WireRead::Read { state, rule } => ScreenRead::Read {
                state: match state {
                    WireState::Idle => ScreenState::Idle,
                    WireState::Working => ScreenState::Working,
                    WireState::Blocked => ScreenState::Blocked,
                    WireState::Unknown => ScreenState::Unknown,
                },
                rule,
            },
            WireRead::Unknown { reason } => ScreenRead::Unknown { reason },
        },
    }
}

#[cfg(test)]
mod tests {
    use hide_node_link::holders::{MAX_FOREGROUND_ARGS, MAX_FOREGROUND_ARGV_BYTES, RuleSet};

    use super::*;

    fn set(min_engine_version: u32, manifest: &str) -> RuleSet {
        RuleSet {
            source: "built-in".to_owned(),
            version: "1".to_owned(),
            min_engine_version,
            manifest: manifest.to_owned(),
        }
    }

    /// A renewal retires a pane's watch and its next watch begins before the
    /// earlier watch's thread hears its holder end; a pane forgotten and
    /// watched again is the same. That late end leaves the pane known, with
    /// its rules, and tells the sink nothing.
    #[test]
    fn an_earlier_watch_that_ends_late_leaves_the_next_watch_of_its_pane_alone() {
        let watches = Watches::new(Arc::default(), |_| Some(HolderNow::Runs));
        let told = Arc::new(Mutex::new(Vec::<String>::new()));
        watches.set_sink(Arc::new({
            let told = Arc::clone(&told);
            move |pane: &str, _: &PaneFacts| locked(&told).push(pane.to_owned())
        }));
        let rules = ScreenRules {
            agent: "claude".to_owned(),
            sets: vec![set(1, "rules")],
        };

        let earlier = watches.begin("w1:p1").expect("a first watch begins");
        watches
            .set_rules("w1:p1", Some(rules.clone()))
            .expect("a watched pane takes rules");
        watches.retire("w1:p1");
        let next = watches
            .begin("w1:p1")
            .expect("a renewed pane is watched again");
        watches.ended("w1:p1", earlier, Ended::ProgramExited);
        {
            let panes = locked(&watches.panes);
            let watched = panes.get("w1:p1").expect("the pane is still known");
            assert!(watched.following);
            assert_eq!(watched.generation, next);
            assert_eq!(watched.rules, Some(Some(rules)));
        }

        watches.forget("w1:p1");
        let again = watches
            .begin("w1:p1")
            .expect("a forgotten pane is watched again");
        watches.ended("w1:p1", next, Ended::ProgramExited);
        assert!(
            locked(&watches.panes)
                .get("w1:p1")
                .is_some_and(|watched| watched.generation == again)
        );
        assert!(locked(&told).is_empty());

        watches.ended("w1:p1", again, Ended::ProgramExited);
        assert!(locked(&watches.panes).get("w1:p1").is_none());
    }

    /// What a holder does with one opening of its watch.
    #[derive(Clone, Copy)]
    enum Opens {
        /// Sends the pane's facts, and ends the connection once they are
        /// told, or closes it with a reason.
        Breaks,
        Closes(CloseReason),
        /// Ends the connection before it answers.
        Unanswered,
    }

    /// A holder's watch end on this thread's clock: it does with each
    /// opening, in order, what `opens` says, and answers the rules each
    /// answered one was given. The nth answered opening titles the pane `n`.
    struct FakeHolder {
        socket: PathBuf,
        closer: hide_platform::ipc::ListenerCloser,
        serving: Option<thread::JoinHandle<Vec<Option<String>>>>,
        _folder: tempfile::TempDir,
    }

    impl FakeHolder {
        fn start(opens: Vec<Opens>, told: Arc<Told>) -> Self {
            use hide_holder_protocol::{Closed, read_opening, read_watch, write_holder};
            let folder = tempfile::tempdir().unwrap();
            let socket = folder.path().join("h");
            let listener = hide_platform::ipc::LocalListener::bind(&socket).unwrap();
            let closer = listener.closer();
            let serving = thread::spawn(move || {
                let mut rules = Vec::new();
                for opens in opens {
                    let Ok(mut stream) = listener.accept() else {
                        break;
                    };
                    let ends = match opens {
                        Opens::Unanswered => continue,
                        Opens::Breaks => None,
                        Opens::Closes(reason) => Some(reason),
                    };
                    read_opening(&mut stream).unwrap();
                    let watching = HolderMessage::Watching(Watching {
                        version: hide_holder_protocol::PROTOCOL_VERSION,
                        rules_engine: 1,
                        sends: vec![Capability::Facts],
                    });
                    write_holder(&mut stream, &watching).unwrap();
                    let Ok(WatchMessage::Rules(given)) = read_watch(&mut stream) else {
                        panic!("a watch gave no rules");
                    };
                    rules.push(given);
                    let title = rules.len().to_string();
                    let facts = Facts {
                        title: Some(title.clone()),
                        ..Facts::default()
                    };
                    write_holder(&mut stream, &HolderMessage::Facts(facts)).unwrap();
                    told.wait(&title);
                    if let Some(reason) = ends {
                        let closed = HolderMessage::Closed(Closed::new(reason, ""));
                        write_holder(&mut stream, &closed).unwrap();
                        // The node reads the reason before the stream ends.
                        let _ = read_watch(&mut stream);
                    }
                }
                rules
            });
            Self {
                socket,
                closer,
                serving: Some(serving),
                _folder: folder,
            }
        }

        /// The rules each answered opening was given.
        fn given(mut self) -> Vec<Option<String>> {
            self.closer.close();
            self.serving.take().unwrap().join().unwrap()
        }
    }

    /// What the sink was told, in order: each facts' title, or `lost`.
    #[derive(Default)]
    struct Told {
        said: Mutex<Vec<String>>,
        changed: Condvar,
    }

    impl Told {
        fn sink(self: &Arc<Self>) -> PaneFactsSink {
            let told = Arc::clone(self);
            Arc::new(move |_: &str, facts: &PaneFacts| {
                let lost = ScreenRead::Unknown {
                    reason: WATCH_LOST.to_owned(),
                };
                locked(&told.said).push(if facts.screen == lost {
                    "lost".to_owned()
                } else {
                    facts.title.clone().unwrap_or_default()
                });
                told.changed.notify_all();
            })
        }

        fn wait(&self, what: &str) {
            let said = locked(&self.said);
            let waited = self
                .changed
                .wait_timeout_while(said, Duration::from_secs(30), |said| {
                    !said.iter().any(|said| said == what)
                })
                .unwrap_or_else(PoisonError::into_inner)
                .1;
            assert!(!waited.timed_out(), "{what} was never told");
        }

        fn said(&self) -> Vec<String> {
            locked(&self.said).clone()
        }
    }

    /// Follows `w1:p1` on this thread until its watch ends for good: what
    /// the sink was told, the rules each answered opening was given, and
    /// the panes told ended.
    fn followed(
        opens: &[Opens],
        holder: HolderNow,
    ) -> (Vec<String>, Vec<Option<String>>, Vec<String>) {
        let told = Arc::new(Told::default());
        let fake = FakeHolder::start(opens.to_vec(), Arc::clone(&told));
        let ends = Arc::new(Ends::default());
        let ended = Arc::new(Mutex::new(Vec::<String>::new()));
        ends.track("w1:p1");
        ends.set(Arc::new({
            let ended = Arc::clone(&ended);
            move |pane: &str| locked(&ended).push(pane.to_owned())
        }));
        let mut watches = Watches::new(ends, move |_| Some(holder));
        watches.waits = [Duration::from_millis(1); RETRY_SECONDS.len()];
        watches.set_sink(told.sink());
        let generation = watches.begin("w1:p1").expect("a watch begins");
        let rules = ScreenRules {
            agent: "x".to_owned(),
            sets: vec![set(1, "rules")],
        };
        watches.set_rules("w1:p1", Some(rules)).unwrap();
        watches.follow("w1:p1", &fake.socket, generation);
        let ended = locked(&ended).clone();
        (told.said(), fake.given(), ended)
    }

    /// A watch that broke, or that its holder closed for a reason that may
    /// pass, is opened again and given the pane's rules again; one whose
    /// pane is another's now or whose holder this build cannot speak to is
    /// opened once.
    #[test]
    fn a_lost_watch_is_opened_again_only_where_that_can_help() {
        use Opens::{Breaks, Closes, Unanswered};
        let end = Closes(CloseReason::Terminated);
        for (first, again) in [
            (Breaks, true),
            (Closes(CloseReason::HolderFailed), true),
            (Closes(CloseReason::TakenOver), false),
            (Closes(CloseReason::UnsupportedVersion), false),
        ] {
            let (told, given, ended) = followed(&[first, Unanswered, end], HolderNow::Runs);
            let rules = Some("rules".to_owned());
            if again {
                assert_eq!(told, ["1", "lost", "2"]);
                assert_eq!(given, [rules.clone(), rules]);
            } else {
                assert_eq!(told, ["1", "lost"]);
                assert_eq!(given, [rules]);
            }
            assert!(ended.is_empty(), "{ended:?}");
        }
    }

    /// A holder that never answers is asked once and once more after each
    /// wait, and one that is heard has every wait before it again.
    #[test]
    fn a_holder_that_stays_unheard_is_asked_a_bounded_number_of_times() {
        use Opens::{Breaks, Unanswered};
        let unheard = [Unanswered; RETRY_SECONDS.len()];
        let opens = [
            &[Breaks][..],
            &unheard[1..],
            &[Breaks],
            &unheard,
            // Never opened: the waits are over.
            &[Breaks],
        ]
        .concat();
        let (told, given, _) = followed(&opens, HolderNow::Runs);
        assert_eq!(told, ["1", "lost", "2", "lost"]);
        assert_eq!(given.len(), 2);
    }

    /// A pane whose record says its holder ended is never opened again, and
    /// one whose program exited while no watch heard it is told ended.
    #[test]
    fn a_lost_watch_of_an_ended_holder_is_not_opened_again() {
        for (holder, ends) in [
            (HolderNow::Ended, vec![]),
            (HolderNow::ProgramExited, vec!["w1:p1".to_owned()]),
        ] {
            let (told, given, ended) = followed(&[Opens::Breaks, Opens::Breaks], holder);
            assert_eq!(told, ["1", "lost"], "{holder:?}");
            assert_eq!(given.len(), 1, "{holder:?}");
            assert_eq!(ended, ends, "{holder:?}");
        }
    }

    /// A pane forgotten, renewed or started again while its lost watch waits
    /// to be opened again ends that wait at once: nothing of the wait
    /// outlives the pane, and the next watch is not held up by it.
    #[test]
    fn a_pane_forgotten_renewed_or_started_again_ends_the_wait_of_its_lost_watch() {
        let mut watches = Watches::new(Arc::default(), |_| Some(HolderNow::Runs));
        watches.waits = [Duration::from_secs(60); RETRY_SECONDS.len()];
        let next: [fn(&Watches); 3] = [
            |watches| watches.retire("w1:p1"),
            |watches| assert!(watches.begin("w1:p1").is_some(), "its start waits"),
            |watches| watches.forget("w1:p1"),
        ];
        for next in next {
            watches.forget("w1:p1");
            let told = Arc::new(Told::default());
            watches.set_sink(told.sink());
            let generation = watches.begin("w1:p1").expect("a watch begins");
            let folder = tempfile::tempdir().unwrap();
            let nobody = folder.path().join("h");
            thread::scope(|scope| {
                let (done, finished) = std::sync::mpsc::channel();
                let watches = &watches;
                scope.spawn(move || {
                    watches.follow("w1:p1", &nobody, generation);
                    let _ = done.send(());
                });
                told.wait("lost");
                next(watches);
                finished
                    .recv_timeout(Duration::from_secs(30))
                    .expect("the wait went on");
            });
        }
    }

    /// A watch of the pane that begins while the record is read before an
    /// attempt is the pane's: the earlier thread opens nothing over it.
    #[test]
    fn a_watch_begun_while_the_record_is_read_is_not_replaced() {
        let told = Arc::new(Told::default());
        let fake = FakeHolder::start(vec![Opens::Breaks; 2], Arc::clone(&told));
        let watches = Arc::new_cyclic(|own: &std::sync::Weak<Watches>| {
            let own = own.clone();
            let mut watches = Watches::new(Arc::default(), move |pane: &str| {
                own.upgrade()?.begin(pane).expect("a start begins a watch");
                Some(HolderNow::Runs)
            });
            watches.waits = [Duration::from_millis(1); RETRY_SECONDS.len()];
            watches
        });
        watches.set_sink(told.sink());
        let generation = watches.begin("w1:p1").expect("a watch begins");
        watches.set_rules("w1:p1", None).unwrap();
        watches.follow("w1:p1", &fake.socket, generation);
        assert_eq!(told.said(), ["1", "lost"]);
        assert_eq!(fake.given().len(), 1);
    }

    #[test]
    fn a_holder_gets_the_first_rule_set_its_evaluator_reads_and_none_when_none_fits() {
        let rules = ScreenRules {
            agent: "x".to_owned(),
            sets: vec![set(5, "user"), set(3, "built-in")],
        };
        assert_eq!(choose(Some(&rules), 5), (Some("user".to_owned()), false));
        assert_eq!(
            choose(Some(&rules), 3),
            (Some("built-in".to_owned()), false)
        );
        assert_eq!(choose(Some(&rules), 2), (None, true));
        assert_eq!(choose(None, 2), (None, false));
    }

    #[test]
    fn the_holders_bounds_are_the_engines() {
        assert_eq!(hide_holder_protocol::MAX_ARGS, MAX_FOREGROUND_ARGS);
        assert_eq!(
            hide_holder_protocol::MAX_ARGV_BYTES,
            MAX_FOREGROUND_ARGV_BYTES
        );
    }

    #[test]
    fn a_watch_whose_program_exited_tells_ends_once_and_a_terminated_or_retired_watch_does_not() {
        let ends = Arc::new(Ends::default());
        let told = Arc::new(Mutex::new(Vec::<String>::new()));
        ends.set(Arc::new({
            let told = Arc::clone(&told);
            move |pane: &str| locked(&told).push(pane.to_owned())
        }));
        let watches = Watches::new(Arc::clone(&ends), |_| Some(HolderNow::Runs));

        // Active watch ending with ProgramExited removes the pane and tells Ends once.
        ends.track("w1:p1");
        let gen1 = watches.begin("w1:p1").expect("watch begins");
        watches.ended("w1:p1", gen1, Ended::ProgramExited);
        assert!(locked(&watches.panes).get("w1:p1").is_none());
        assert_eq!(*locked(&told), ["w1:p1"]);

        // Active watch ending with Terminated removes the pane without telling Ends.
        ends.track("w1:p2");
        let gen2 = watches.begin("w1:p2").expect("watch begins");
        watches.ended("w1:p2", gen2, Ended::Terminated);
        assert!(locked(&watches.panes).get("w1:p2").is_none());
        assert_eq!(*locked(&told), ["w1:p1"]);

        // A retired watch that ends late with ProgramExited tells nothing and keeps the next watch.
        ends.track("w1:p3");
        let gen3 = watches.begin("w1:p3").expect("watch begins");
        watches.retire("w1:p3");
        let next3 = watches.begin("w1:p3").expect("next watch begins");
        watches.ended("w1:p3", gen3, Ended::ProgramExited);
        assert!(
            locked(&watches.panes)
                .get("w1:p3")
                .is_some_and(|watched| watched.generation == next3)
        );
        assert_eq!(*locked(&told), ["w1:p1"]);

        // A forgotten watch that ends late with ProgramExited tells nothing.
        watches.forget("w1:p3");
        watches.ended("w1:p3", next3, Ended::ProgramExited);
        assert_eq!(*locked(&told), ["w1:p1"]);

        // A lost watch keeps the pane known and tells Ends nothing.
        ends.track("w1:p4");
        let gen4 = watches.begin("w1:p4").expect("watch begins");
        watches.ended(
            "w1:p4",
            gen4,
            Ended::Lost {
                why: "broken".to_owned(),
                again: false,
            },
        );
        assert!(locked(&watches.panes).contains_key("w1:p4"));
        assert_eq!(*locked(&told), ["w1:p1"]);
    }

    #[test]
    fn only_a_confirmed_empty_foreground_means_the_shell() {
        for (read, shell) in [(None, false), (Some(true), false), (Some(false), true)] {
            let facts = Facts {
                foreground_unread: read,
                ..Facts::default()
            };
            assert_eq!(pane_facts("w1:p1", facts).shell_foreground, shell);
        }
    }
}
