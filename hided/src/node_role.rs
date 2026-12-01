//! This daemon in the node role (PRD core-host-node-remote-core D-02, D-04,
//! D-08, D-09): the core runs on another machine, which the placement record
//! names, and this daemon keeps one link to it. It dials the core's machine
//! over SSH, runs the attach role there, trades the handshake, and answers
//! the core's calls on that channel exactly as a device the core dialed
//! answers them.
//!
//! While the core cannot be reached the node waits and tries again, two
//! seconds after the first failure and doubling to a minute; a link that
//! lived a while starts the wait over. A watch thread looks every two
//! seconds for what makes the wait wrong (D-09): when the machine slept or
//! its network addresses changed, a node waiting on what a move may change
//! (the core's machine unreachable, a connection that failed on the way, a
//! link that was lost) tries at once, a node the core refused or that has
//! something to fix keeps its wait, and a live link must answer a ping
//! through its connection within three seconds or is dropped and dialed
//! again; while the core's
//! machine is unreachable, its SSH port is probed and the node tries at once
//! when the port answers again. Dropping the role ends the link, its `ssh`
//! and both threads.

use std::collections::BTreeSet;
use std::io::BufReader;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use hide_host::kit::Installation;
use hide_node::ssh::session::{SessionError, SshTarget};
use hide_node::ssh::upstream::Upstream;
use hide_node::terminal::OutputSink;
use hide_node::terminal::device::NodeTerminals;
use hide_node_link::device::{ShownSignIn, SignIn, SignInReply, SshFailure};
use hide_platform::ipc::{LocalStream, ShutdownHandle};
use serde_json::json;
use tokio::sync::watch;

use crate::attach::{self, Accepted, AttachOutcome, Line, NodeHello};
use crate::backoff::Backoff;
use crate::placement::Placement;
use crate::screen_sign_in::{NotOwner, ScreenSignIn, Shown};
use hide_peer::mux::Mux;

/// A link that lived this long starts the wait over.
const SETTLED: Duration = Duration::from_secs(30);
/// How long the core's machine has to answer the handshake.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
/// How often the watch looks at the clocks, the network and, while the
/// core's machine is unreachable, its SSH port.
const WATCH_EVERY: Duration = Duration::from_secs(2);
/// The wall clock moving this much further than the monotonic clock, which
/// stops while the machine sleeps, between two looks means it slept.
const SLEPT: Duration = Duration::from_secs(5);
/// How long a live link's connection has to answer a ping after a wake.
const ANSWER_WITHIN: Duration = Duration::from_secs(3);
/// How long one probe of the core machine's SSH port may take in all:
/// resolving its name, taking the connection and greeting it.
const PROBE_WITHIN: Duration = Duration::from_secs(1);

/// Who this node is, as it tells its core.
#[derive(Clone, Debug)]
pub struct NodeIdentity {
    pub node: String,
    pub label: String,
    pub build: String,
    /// This build's version and order, which the core's are compared with.
    pub release: crate::build_order::Release,
    /// Where this node keeps what it measured of each repository's
    /// worktrees across links and restarts; none keeps them for one link.
    pub worktree_facts: Option<PathBuf>,
}

/// A link the core took, as the node's screens reach the core through it.
pub struct LiveLink {
    /// Counts links since the role started: a screen that opened on one
    /// link ends with it.
    pub generation: u64,
    pub accepted: Accepted,
    /// The loopback port on this machine whose connections reach the
    /// core's port through the link's connection.
    pub relay_port: u16,
    /// This node's terminals for the link's life: the node's screens send
    /// its own panes' keys here, without the link.
    pub terminals: Arc<NodeTerminals>,
    /// The link's connection, which the screens' relay and a page of the
    /// core's machine reach that machine's loopback through (`node_pages`).
    pub core: Arc<Mux>,
}

/// Where the node's link is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Phase {
    /// Dialing the core's machine and trading the handshake.
    Connecting,
    /// The core took the link.
    Live(Accepted),
    /// The core runs an older build, and this node is updating it to its
    /// own (B10); `machine` is the core machine's name as its hello gave
    /// it.
    Updating {
        machine: String,
        core: crate::build_order::Release,
    },
    /// The last attempt failed or the link ended; the next one waits.
    Waiting { reason: LinkFailure },
    /// The operator ended the link from this machine's window (PRD
    /// core-host-node-move B16): nothing dials until they reconnect, and the
    /// placement record keeps the choice across restarts.
    Disconnected,
}

/// Why the node's last attempt failed or its link ended. Its text is the
/// `core_link_reason` the node's health reports.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LinkFailure {
    /// The core's machine could not be reached over SSH: the watch probes
    /// its SSH port and tries at once when it answers again.
    Unreachable(String),
    /// The core's machine answered, and its attach role reached no core.
    Attach(AttachOutcome),
    /// The core's machine answers as another core than the placement names.
    WrongCore(String),
    /// The core refused the node, with its reason (`other_build`,
    /// `own_node`, ...).
    Refused(String),
    /// The core runs a newer build than this node's (B11): the core is left
    /// as it is and this machine's app is the one to update. `machine` is
    /// the core machine's name as its hello gave it.
    CoreNewer {
        machine: String,
        release: crate::build_order::Release,
    },
    /// The core runs an older build than this node's: the node updates it
    /// to its own once per connection (B10, B20), and links once it runs
    /// this build. `machine` is the core machine's name as its hello gave
    /// it.
    CoreOlder {
        machine: String,
        release: crate::build_order::Release,
    },
    /// The core was updated to this node's build, which `program` names on
    /// its machine: the next dial goes at once.
    CoreUpdated { program: String },
    /// This connection's update of the core failed, and the core on
    /// `machine` runs the build it ran before (`core`): its reason. The
    /// next connection tries once more ([`NodeRole::connect_again`]).
    UpdateFailed {
        reason: String,
        machine: String,
        core: crate::build_order::Release,
    },
    /// The connection to the core's machine failed after its SSH server
    /// answered and before the core took the link: a reset or timeout in the
    /// key exchange, a channel that failed, or the handshake cut off or left
    /// unanswered. A move may change it.
    Transport(String),
    /// `ssh` failed on what only the operator can change (an
    /// [`SshProblem`](hide_node_link::device::SshProblem) Hide does not
    /// retry): a sign-in it could not ask, a refused sign-in or access
    /// policy, a changed server key, this computer's `ssh`, or a Hide an
    /// update replaced on disk. Nothing
    /// dials again until a window connects ([`NodeRole::connect_again`]),
    /// so no background attempt repeats it at the server.
    Operator(SshFailure),
    /// Anything else on the way to a link, which no move changes (an
    /// answer this build does not read, a step the machine refused): its
    /// reason.
    Ended(String),
    /// A link the core had taken ended: its reason.
    Lost(String),
    /// The two machines were split (PRD device-connect-iroh B45): this
    /// role is over and the process runs a core of its own next.
    Split,
    /// The role is stopping.
    Stopping,
}

impl LinkFailure {
    /// Whether only the operator ends this wait: no backoff, sleep, network
    /// move or port coming back dials again.
    fn waits_for_operator(&self) -> bool {
        matches!(self, Self::Operator(_))
    }

    /// Whether a sleep or a network move may change this answer, so the
    /// wait is cut short when one is seen: a dial that never reached the
    /// core's machine, a connection that failed on the way, and a link that
    /// was lost. A refusal, an attach outcome, a wrong core, or what the
    /// operator must fix answers the same from any network.
    fn a_move_can_change(&self) -> bool {
        matches!(
            self,
            Self::Unreachable(_) | Self::Transport(_) | Self::Lost(_)
        )
    }
}

impl Phase {
    /// The phase as a held screen is told it (`core_link` frame), with the
    /// core machine's name when its hello gave it and `alias`, the SSH alias
    /// this machine dials it by, which a screen that has not drawn the core
    /// yet names instead of an empty machine; `None` while live, when the
    /// core draws the screen itself.
    ///
    /// A wait only the operator ends is `stopped`, with `problem`, the
    /// ssh failure as the device row groups it (`DeviceProblem`), for the
    /// screen to offer the row's action.
    /// `sign_in` is what the dial their Retry or connect started asks them
    /// now (PRD system-ssh-device-link B33), which the strip shows.
    /// `splits` is whether this machine becomes a Hide of its own once it
    /// reaches its core (`NodeRole::splits`), so the screen says what the
    /// wait is for (PRD device-connect-iroh B45).
    pub fn link_frame(
        &self,
        alias: &str,
        sign_in: Option<&ShownSignIn>,
        splits: bool,
    ) -> Option<serde_json::Value> {
        let (phase, machine, problem) = match self {
            Self::Live(_) => return None,
            Self::Connecting => ("connecting", None, None),
            Self::Updating { machine, .. } => ("updating", Some(machine), None),
            Self::Disconnected => ("disconnected", None, None),
            Self::Waiting {
                reason: LinkFailure::Operator(failure),
            } => (
                "stopped",
                None,
                Some(hide_core::DeviceProblem::of(failure.problem).code()),
            ),
            Self::Waiting { reason } => (
                "waiting",
                match reason {
                    LinkFailure::CoreNewer { machine, .. }
                    | LinkFailure::CoreOlder { machine, .. }
                    | LinkFailure::UpdateFailed { machine, .. } => Some(machine),
                    _ => None,
                },
                None,
            ),
        };
        Some(json!({
            "type": "core_link",
            "payload": {
                "phase": phase,
                "machine": machine,
                "alias": alias,
                "problem": problem,
                "sign_in": sign_in,
                "splits": splits,
            },
        }))
    }
}

impl std::fmt::Display for LinkFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(error) => write!(formatter, "unreachable: {error}"),
            Self::Attach(outcome) => formatter.write_str(outcome.code()),
            Self::WrongCore(node) => write!(formatter, "wrong_core: the machine answers as {node}"),
            Self::Operator(failure) => {
                write!(
                    formatter,
                    "ssh: {}: {}",
                    failure.problem.code(),
                    failure.detail
                )
            }
            Self::Refused(reason)
            | Self::Transport(reason)
            | Self::Ended(reason)
            | Self::Lost(reason) => formatter.write_str(reason),
            Self::CoreNewer { .. } => formatter.write_str("core_newer"),
            Self::CoreOlder { .. } => formatter.write_str("core_older"),
            Self::CoreUpdated { .. } => formatter.write_str("core_updated"),
            Self::UpdateFailed { .. } => formatter.write_str("update_failed"),
            Self::Split => formatter.write_str("split"),
            Self::Stopping => formatter.write_str("stopping"),
        }
    }
}

struct State {
    phase: Phase,
    stopping: bool,
    /// Set by [`NodeRole::wake`]: the next attempt does not wait.
    woken: bool,
    /// Set by a window's connect ([`NodeRole::connect_again`]) during a wait
    /// on the operator: the only end of that wait.
    asked: bool,
    /// The sign-in of that connect when a held window's Retry made it: the
    /// one attempt that may ask the operator what ssh asks, on that window
    /// only (PRD system-ssh-device-link D-06, B33). A connect no screen made
    /// (`hide connect`, a launch) asks nobody.
    press: Option<Arc<dyn SignIn>>,
    /// The live link's stream, ended to end the link.
    link: Option<ShutdownHandle>,
    /// This connection's one update of the core (B20).
    update: Update,
    /// The operator ended the link (B16); the link thread parks.
    disconnected: bool,
    /// The core on `machine` runs an older build and its update stopped on
    /// a sign-in nobody could be asked for: the operator's next connect
    /// signs in for the update first and attaches on that same session, so
    /// one press is one sign-in.
    update_owed: Option<OwedUpdate>,
    /// Why this connection's try at splitting from the core did not
    /// happen; none while it has not tried (B45). One try per connection,
    /// as the core's update has: a failed one leaves the node linked as
    /// before until the operator's Retry or the next start.
    split_failed: Option<&'static str>,
}

/// What the next attempt owes: the update a sign-in stopped, run first
/// with the one sign-in the operator's press allows.
type OwedUpdate = (String, crate::build_order::Release);

impl State {
    /// The next attempt: a connect that ended the last wait is spent by it,
    /// with the sign-in of the window that pressed, the only one that may
    /// ask the operator (D-06), and it runs first the update a sign-in
    /// stopped. Without a connect nothing is asked and the update stays
    /// owed.
    fn next_attempt(&mut self) -> (Option<Arc<dyn SignIn>>, Option<OwedUpdate>) {
        if std::mem::take(&mut self.asked) {
            (self.press.take(), self.update_owed.take())
        } else {
            (None, None)
        }
    }

    /// A window's connect (`NodeRole::connect_again`): whether it starts an
    /// attempt, which it then sets up, with `lease` handing the press of
    /// the window whose Retry it is.
    fn connects_again(
        &mut self,
        screen: Option<u64>,
        lease: impl FnOnce(u64) -> Arc<dyn SignIn>,
    ) -> bool {
        // The operator ended the link; only their reconnect dials again.
        if self.disconnected {
            return false;
        }
        let owed = matches!(&self.phase, Phase::Waiting { reason } if reason.waits_for_operator());
        let update_failed = matches!(self.update, Update::Failed(_));
        // Only a window's own Retry ends a live link to try the split
        // again; a connect no screen made leaves the link as it is. That
        // dial holds no press: the screen that pressed is drawn through
        // the link and ends with it, and a press ends with its screen. A
        // login that asks then stops as any dial nobody pressed for does,
        // and the press on that wait signs in for the split too.
        let split_failed = screen.is_some() && self.split_failed.take().is_some();
        if !owed && !update_failed && !split_failed {
            return false;
        }
        self.asked = owed;
        // Taken with the press, so the window leaving before the dial ends
        // it as surely as after.
        self.press = screen.filter(|_| owed).map(lease);
        self.update = Update::Untried;
        self.phase = Phase::Connecting;
        true
    }

    /// Whether the wait after a failure ends now: one on the operator ends
    /// only on their connect, never on a wake from the watch or a retry, so
    /// nothing dials while it waits.
    fn wait_over(&self, on_operator: bool) -> bool {
        self.stopping || self.disconnected || if on_operator { self.asked } else { self.woken }
    }
}

/// Where a connection's one update of the core stands (B10, B20).
#[derive(Clone, Debug, Eq, PartialEq)]
enum Update {
    /// The connection may update a core that runs an older build.
    Untried,
    /// The core reported this build running and no link has gone live
    /// since: a core still older is this update not holding.
    Unproven,
    /// Spent, with its reason: the core is refused as older until the next
    /// connection.
    Failed(String),
}

/// Why a connection updates its core no more.
#[derive(Debug, Eq, PartialEq)]
struct Spent {
    reason: String,
    /// It was spent by this attempt, not before it.
    now: bool,
}

/// The reason an update spends itself when it did not hold.
const UPDATE_NOT_KEPT: &str = "not_kept: the core runs an older build again after its update";

impl Update {
    /// A core older than this build asks for an update: `Ok` when this
    /// connection may run one. An update that did not hold until a live
    /// link is spent here rather than run again, so a core that keeps going
    /// back is updated once per connection, not once per dial.
    fn attempt(&mut self) -> Result<(), Spent> {
        match self {
            Self::Untried => Ok(()),
            Self::Unproven => {
                *self = Self::Failed(UPDATE_NOT_KEPT.to_owned());
                Err(Spent {
                    reason: UPDATE_NOT_KEPT.to_owned(),
                    now: true,
                })
            }
            Self::Failed(reason) => Err(Spent {
                reason: reason.clone(),
                now: false,
            }),
        }
    }

    /// A link went live: an update before it held, and a core older again
    /// later is a new reason to update.
    fn held(&mut self) {
        if *self == Self::Unproven {
            *self = Self::Untried;
        }
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    upstream: Mutex<Option<Arc<Upstream>>>,
    live: watch::Sender<Option<Arc<LiveLink>>>,
    /// The phase as it changes, for the screens the node holds while the
    /// core cannot draw them.
    phases: watch::Sender<Phase>,
    /// Where the node's own panes' output goes besides the link.
    screen: Arc<dyn OutputSink>,
    /// This machine's desktop windows' browser gateways, which the core
    /// asks over each link (`node_browser`).
    browser: Option<Arc<crate::node_browser::NodeBrowser>>,
    /// Told the checkout roots the core opened on this node over the live
    /// link each time they change, and none when a link starts: the
    /// node's screens read files under them without the core.
    roots_changed: Option<RootsChanged>,
    /// How this node updates an older core to its build; none leaves an
    /// older core refused as another build.
    updates: Option<Updates>,
    /// What the dial the operator's Retry started asks, on the held window
    /// that pressed it (`core_link` frame's `sign_in`).
    sign_in: Arc<ScreenSignIn>,
    sign_ins: watch::Receiver<Option<Shown>>,
    /// Set once this machine was split from its core: the role is over.
    became_core: watch::Sender<bool>,
    /// The installation this node is, decided once at its start
    /// ([`node_installation`]): the kit its core keeps through each link and
    /// the name its panes carry.
    install: Installation,
}

/// What a node needs to update its core to this build (PRD
/// core-host-node-move B10): the folder this build's programs ship in, and
/// the node's state folder, whose placement record names the program the
/// core's machine runs.
#[derive(Clone, Debug)]
pub struct Updates {
    pub packages: PathBuf,
    pub state_dir: PathBuf,
    /// The endpoint this machine's core role would open
    /// (`peer_host::Settings::of`), which is the one that meets its core's
    /// machine before a split commits.
    pub peer: crate::peer_host::Settings,
}

/// Hears the checkout roots the core opened on this node over the live link.
pub type RootsChanged = Arc<dyn Fn(&[String]) + Send + Sync>;

/// The node role's link to its core, held for as long as the daemon runs.
pub struct NodeRole {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    watch: Option<JoinHandle<()>>,
}

impl NodeRole {
    /// Starts keeping the link to the core `placement` names; `home` is
    /// the account whose `~/.ssh/config` names its alias.
    /// Its own panes' output reaches `screen`, the node's screens.
    pub fn start(
        home: &Path,
        placement: Placement,
        identity: NodeIdentity,
        screen: Arc<dyn OutputSink>,
    ) -> Result<Self, String> {
        Self::start_for_screens(home, placement, identity, screen, None, None, None)
    }

    /// [`NodeRole::start`] for a daemon whose screens work on this machine:
    /// its links also answer the core for this machine's desktop windows
    /// (`browser`), and the roots the core opens on each are told to
    /// `roots_changed`.
    pub fn start_for_screens(
        home: &Path,
        placement: Placement,
        identity: NodeIdentity,
        screen: Arc<dyn OutputSink>,
        browser: Option<Arc<crate::node_browser::NodeBrowser>>,
        roots_changed: Option<RootsChanged>,
        updates: Option<Updates>,
    ) -> Result<Self, String> {
        let program = std::env::current_exe()
            .map_err(|error| format!("the node could not tell where it runs from: {error}"))?;
        // A node the operator disconnected stays so from its first look.
        let first = if placement.disconnected {
            Phase::Disconnected
        } else {
            Phase::Connecting
        };
        let (shown, sign_ins) = watch::channel(None);
        let sign_in = Arc::new(ScreenSignIn::new(
            "core_link",
            Box::new(move |wait| {
                shown.send_replace(wait);
            }),
        ));
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                phase: first.clone(),
                stopping: false,
                woken: false,
                asked: false,
                press: None,
                link: None,
                update: Update::Untried,
                disconnected: placement.disconnected,
                update_owed: None,
                split_failed: None,
            }),
            changed: Condvar::new(),
            upstream: Mutex::new(None),
            live: watch::Sender::new(None),
            phases: watch::Sender::new(first),
            screen,
            browser,
            roots_changed,
            updates,
            sign_in,
            sign_ins,
            became_core: watch::Sender::new(false),
            install: node_installation(&program, hide_platform::host::home_dir().ok().as_deref()),
        });
        let home = home.to_owned();
        let thread = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("node-role-link".to_owned())
                .spawn(move || keep_linked(&shared, &home, &placement, &identity))
                .map_err(|error| format!("the node link thread could not start: {error}"))?
        };
        let mut role = Self {
            shared,
            thread: Some(thread),
            watch: None,
        };
        // Dropping `role` on a failure here ends the link thread.
        let shared = Arc::clone(&role.shared);
        role.watch = Some(
            std::thread::Builder::new()
                .name("node-role-watch".to_owned())
                .spawn(move || watch(&shared))
                .map_err(|error| format!("the node watch thread could not start: {error}"))?,
        );
        Ok(role)
    }

    /// Turns true once this machine was split from its core (B45): the
    /// link thread has ended, and the process runs a core of its own next.
    pub fn became_core(&self) -> watch::Receiver<bool> {
        self.shared.became_core.subscribe()
    }

    /// Whether this machine becomes a Hide of its own once it reaches its
    /// core: a node a window started, which knows its state folder, so each
    /// connection tries the split.
    pub fn splits(&self) -> bool {
        splits(self.shared.updates.as_ref())
    }

    /// Why this connection's split from the core did not happen, as the
    /// code the window's device tile says; none when none was tried or
    /// none failed.
    pub fn split_failed(&self) -> Option<&'static str> {
        lock(&self.shared.state).split_failed
    }

    pub fn phase(&self) -> Phase {
        lock(&self.shared.state).phase.clone()
    }

    /// The live link, as it changes: `None` while there is none.
    pub fn live(&self) -> watch::Receiver<Option<Arc<LiveLink>>> {
        self.shared.live.subscribe()
    }

    /// The phase, as it changes.
    pub fn phases(&self) -> watch::Receiver<Phase> {
        self.shared.phases.subscribe()
    }

    /// What the dial asks the operator, and the window it asks, as it
    /// changes.
    pub fn sign_ins(&self) -> watch::Receiver<Option<Shown>> {
        self.shared.sign_ins.clone()
    }

    /// The window `screen`'s answer to what the dial asks; one for a
    /// question no longer asked reaches nothing, and another window's is
    /// `NotOwner`.
    pub fn answer_sign_in(
        &self,
        screen: u64,
        question: Option<u64>,
        reply: SignInReply,
    ) -> Result<bool, NotOwner> {
        self.shared.sign_in.answer(screen, question, reply)
    }

    /// The window `screen` went away: the dial its Retry started ends as a
    /// cancelled sign-in, whether or not it asked anything yet (B8).
    pub fn release_sign_in(&self, screen: u64) {
        self.shared.sign_in.release(screen);
    }

    /// The operator ends the link from this machine's window (B16): the
    /// live link closes now and nothing dials until [`NodeRole::reconnect`].
    /// The core refuses this machine's panes, files and pages from then on
    /// as it does for any node whose link ended.
    pub fn disconnect(&self) {
        let mut state = lock(&self.shared.state);
        state.disconnected = true;
        if let Some(link) = state.link.take() {
            link.shutdown();
        }
        drop(state);
        let upstream = lock(&self.shared.upstream).clone();
        if let Some(upstream) = upstream {
            upstream.close();
        }
        self.shared.changed.notify_all();
    }

    /// The operator links this machine to its core again: the next attempt
    /// goes at once.
    pub fn reconnect(&self) {
        let mut state = lock(&self.shared.state);
        if !std::mem::take(&mut state.disconnected) {
            return;
        }
        // A new connection: a core update that failed gets its attempt,
        // and so does a split.
        state.update = Update::Untried;
        state.split_failed = None;
        state.woken = true;
        drop(state);
        self.shared.changed.notify_all();
    }

    /// Waits up to `timeout` for the phase to satisfy `done`, and answers
    /// the phase it ended on.
    pub fn wait_for(&self, timeout: Duration, done: impl Fn(&Phase) -> bool) -> Phase {
        let deadline = Instant::now() + timeout;
        let mut state = lock(&self.shared.state);
        while !done(&state.phase) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = self
                .shared
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
        state.phase.clone()
    }

    /// The machine woke or its network changed: a link that may be dead is
    /// dropped and the next attempt goes at once.
    pub fn wake(&self) {
        wake(&self.shared);
    }

    /// A window connects (`hide connect`, a launch, or a Retry on its
    /// window or strip): a core update that failed on the last connection
    /// gets this one's attempt (B10, B20), and a wait on what only the
    /// operator could fix dials again; either starts at once. Anything else
    /// is left as it is: a connect while an attempt is in flight joins that
    /// attempt, so a cold launch dials once however its window connects.
    /// `screen` is the held window whose Retry it is: the attempt asks it,
    /// and only it, what ssh asks.
    pub fn connect_again(&self, screen: Option<u64>) {
        let mut state = lock(&self.shared.state);
        let lease = |screen| self.shared.sign_in.lease(screen) as Arc<dyn SignIn>;
        if !state.connects_again(screen, lease) {
            return;
        }
        self.shared.phases.send_replace(Phase::Connecting);
        drop(state);
        wake(&self.shared);
    }
}

fn wake(shared: &Shared) {
    let mut state = lock(&shared.state);
    state.woken = true;
    if let Some(link) = state.link.take() {
        link.shutdown();
    }
    drop(state);
    // Closed outside the slot's lock: a close waits for a dial in progress,
    // which must not hold the next attempt or the role's end behind it.
    let upstream = lock(&shared.upstream).clone();
    if let Some(upstream) = upstream {
        upstream.close();
    }
    shared.changed.notify_all();
}

impl Drop for NodeRole {
    fn drop(&mut self) {
        {
            let mut state = lock(&self.shared.state);
            state.stopping = true;
            if let Some(link) = state.link.take() {
                link.shutdown();
            }
        }
        let upstream = lock(&self.shared.upstream).take();
        if let Some(upstream) = upstream {
            upstream.close();
        }
        self.shared.changed.notify_all();
        for thread in [self.thread.take(), self.watch.take()]
            .into_iter()
            .flatten()
        {
            let _ = thread.join();
        }
    }
}

fn keep_linked(shared: &Shared, home: &Path, placement: &Placement, identity: &NodeIdentity) {
    let mut placement = placement.clone();
    let mut backoff = Backoff::default();
    let mut generation = 0;
    loop {
        if parked(shared) {
            return;
        }
        generation += 1;
        let (press, owed) = lock(&shared.state).next_attempt();
        if set_phase(shared, Phase::Connecting) {
            return;
        }
        let started = Instant::now();
        let reason = link_once(shared, home, &placement, identity, generation, press, owed);
        // The core now runs this build: the next dial reaches it at once.
        if let LinkFailure::CoreUpdated { program } = reason {
            placement.program = program;
            backoff.reset();
            continue;
        }
        // Split from its core: the process runs a core next, and nothing
        // here dials again.
        if matches!(reason, LinkFailure::Split) {
            shared.live.send_replace(None);
            shared.became_core.send_replace(true);
            return;
        }
        // The operator ended the link: the role parks at the loop's top.
        if lock(&shared.state).disconnected {
            backoff.reset();
            continue;
        }
        shared.live.send_replace(None);
        if started.elapsed() >= SETTLED {
            backoff.reset();
        }
        // A wait on the operator has no retry: only their connect ends it.
        let on_operator = reason.waits_for_operator();
        let wait = (!on_operator).then(|| backoff.failed());
        hide_core::diagnostic!(json!({
            "component": "node_role",
            "kind": "link.ended",
            "core": placement.node,
            "reason": reason.to_string(),
            "lived_ms": started.elapsed().as_millis() as u64,
            "retry_ms": wait.map(|wait| wait.as_millis() as u64),
        }));
        if set_phase(shared, Phase::Waiting { reason }) {
            return;
        }
        let deadline = wait.map(|wait| Instant::now() + wait);
        let mut state = lock(&shared.state);
        while !state.wait_over(on_operator) {
            state = match deadline {
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    shared
                        .changed
                        .wait_timeout(state, left)
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .0
                }
                None => shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            };
        }
        if state.stopping {
            return;
        }
        // Woken or asked, the wait starts over.
        if std::mem::take(&mut state.woken) || on_operator {
            backoff.reset();
        }
    }
}

/// Looks every [`WATCH_EVERY`] for a sleep, a network change, or the core
/// machine's SSH port coming back, until the role stops.
fn watch(shared: &Shared) {
    let mut look = Look::new(SystemTime::now(), Instant::now(), network_addresses());
    let mut port = PortProbe::default();
    loop {
        {
            let state = lock(&shared.state);
            let (state, _) = shared
                .changed
                .wait_timeout_while(state, WATCH_EVERY, |state| !state.stopping)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if state.stopping {
                return;
            }
        }
        let moved = look.moved(SystemTime::now(), Instant::now(), network_addresses());
        let phase = lock(&shared.state).phase.clone();
        let upstream = lock(&shared.upstream).clone();
        if let Some(moved) = moved {
            port.moved();
            let live = shared.live.borrow().clone();
            let answered = match (&phase, &live) {
                (Phase::Live(_), Some(live)) => Some(live.core.alive(ANSWER_WITHIN)),
                _ => None,
            };
            hide_core::diagnostic!(json!({
                "component": "node_role",
                "kind": "machine.moved",
                "moved": moved,
                "live_link_answered": answered,
            }));
            if wakes_on_move(&phase, answered) {
                wake(shared);
            }
            continue;
        }
        let came_back = match &upstream {
            Some(upstream) => port.look(&phase, || upstream.reachable(PROBE_WITHIN)),
            None => port.look(&phase, || false),
        };
        if came_back {
            hide_core::diagnostic!(json!({
                "component": "node_role",
                "kind": "core.reachable_again",
            }));
            wake(shared);
        }
    }
}

/// Whether a sleep or network move seen in `phase` starts the next attempt
/// now: a live link that no longer answers (`answered`), or a wait on a
/// failure a move may change. A refused node keeps its backoff.
fn wakes_on_move(phase: &Phase, answered: Option<bool>) -> bool {
    match phase {
        Phase::Connecting | Phase::Updating { .. } | Phase::Disconnected => false,
        Phase::Live(_) => answered != Some(true),
        Phase::Waiting { reason } => reason.a_move_can_change(),
    }
}

/// Whether the watch probes the core machine's SSH port: only while the
/// node waits after a dial that could not reach the machine, and not again
/// in that outage once the port answered. A port that answers while the dial
/// still fails says the failure is past the port, and the wait's own retry
/// tries it again.
fn probes_port(phase: &Phase, port: &PortWatch) -> bool {
    matches!(
        phase,
        Phase::Waiting {
            reason: LinkFailure::Unreachable(_)
        }
    ) && port.last != Some(true)
}

fn network_addresses() -> Option<BTreeSet<IpAddr>> {
    hide_platform::host::network_addresses().ok()
}

/// What the watch saw at its last look.
struct Look {
    wall: SystemTime,
    monotonic: Instant,
    addresses: Option<BTreeSet<IpAddr>>,
}

impl Look {
    fn new(wall: SystemTime, monotonic: Instant, addresses: Option<BTreeSet<IpAddr>>) -> Self {
        Self {
            wall,
            monotonic,
            addresses: addresses.map(routable),
        }
    }

    /// Takes a new look, and answers what moved since the last one:
    /// `"slept"` when the wall clock ran [`SLEPT`] past the monotonic one,
    /// `"network"` when the address set changed. An address set that could
    /// not be read says nothing. Link-local addresses (IPv4 169.254/16,
    /// IPv6 fe80::/10) do not count: macOS gives and takes them on its own
    /// (awdl0, llw0, utun), and no route to a core machine named by an SSH
    /// alias moves with them.
    fn moved(
        &mut self,
        wall: SystemTime,
        monotonic: Instant,
        addresses: Option<BTreeSet<IpAddr>>,
    ) -> Option<&'static str> {
        let walked = wall.duration_since(self.wall).unwrap_or_default();
        let ran = monotonic.saturating_duration_since(self.monotonic);
        let slept = walked.saturating_sub(ran) >= SLEPT;
        let addresses = addresses.map(routable);
        let network = match (&self.addresses, &addresses) {
            (Some(before), Some(now)) => before != now,
            _ => false,
        };
        self.wall = wall;
        self.monotonic = monotonic;
        if addresses.is_some() {
            self.addresses = addresses;
        }
        if slept {
            Some("slept")
        } else if network {
            Some("network")
        } else {
            None
        }
    }
}

/// The addresses a move of the network shows in: all but link-local ones.
fn routable(addresses: BTreeSet<IpAddr>) -> BTreeSet<IpAddr> {
    addresses
        .into_iter()
        .filter(|address| match address {
            IpAddr::V4(v4) => !v4.is_link_local(),
            IpAddr::V6(v6) => !v6.is_unicast_link_local(),
        })
        .collect()
}

/// The watch's probes of the core machine's SSH port, look by look, over
/// one outage: the unreachable waits and the dials between them. What the
/// port said holds for the whole outage, so a port silent in one wait and
/// answering at the first look of the next still wakes the node, and a port
/// that answers is probed once, not every other look. It starts over when
/// the outage ends (a link, or a failure past the port) or the machine
/// moves.
#[derive(Default)]
struct PortProbe {
    port: PortWatch,
}

impl PortProbe {
    /// One look in `phase`: probes when [`probes_port`] says so, and answers
    /// whether the port came back.
    fn look(&mut self, phase: &Phase, probe: impl FnOnce() -> bool) -> bool {
        let outage = matches!(
            phase,
            Phase::Connecting
                | Phase::Waiting {
                    reason: LinkFailure::Unreachable(_)
                }
        );
        if !outage {
            self.port = PortWatch::default();
            return false;
        }
        probes_port(phase, &self.port) && self.port.came_back(probe())
    }

    /// A sleep or a network move: what the port said before says nothing now.
    fn moved(&mut self) {
        self.port = PortWatch::default();
    }
}

/// The core machine's SSH port across the probes of one unreachable wait.
#[derive(Default)]
struct PortWatch {
    last: Option<bool>,
}

impl PortWatch {
    /// Records a probe; `true` when the port answers after a probe it did
    /// not. A port that answers from the first probe on says nothing: the
    /// dial failed on something a new attempt at once would not change.
    fn came_back(&mut self, answers: bool) -> bool {
        let came_back = self.last == Some(false) && answers;
        self.last = Some(answers);
        came_back
    }
}

/// Sets the phase; `true` when the role is stopping.
fn set_phase(shared: &Shared, phase: Phase) -> bool {
    let mut state = lock(&shared.state);
    if let Phase::Live(_) = phase {
        state.update.held();
        state.update_owed = None;
    }
    if state.phase != phase {
        state.phase = phase.clone();
        shared.phases.send_replace(phase);
        shared.changed.notify_all();
    }
    state.stopping
}

/// Waits while the operator keeps the link ended (B16); `true` when the
/// role is stopping.
fn parked(shared: &Shared) -> bool {
    {
        let state = lock(&shared.state);
        if !state.disconnected {
            return state.stopping;
        }
    }
    shared.live.send_replace(None);
    if set_phase(shared, Phase::Disconnected) {
        return true;
    }
    hide_core::diagnostic!(json!({"component": "node_role", "kind": "link.disconnected"}));
    let mut state = lock(&shared.state);
    while state.disconnected && !state.stopping {
        state = shared
            .changed
            .wait(state)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
    }
    state.woken = false;
    state.stopping
}

/// One link: the handshake, then the core's calls until the link ends.
/// Answers why it ended.
fn link_once(
    shared: &Shared,
    home: &Path,
    placement: &Placement,
    identity: &NodeIdentity,
    generation: u64,
    press: Option<Arc<dyn SignIn>>,
    owed: Option<OwedUpdate>,
) -> LinkFailure {
    match try_link(shared, home, placement, identity, generation, press, owed) {
        Ok(ended) | Err(ended) => ended,
    }
}

fn try_link(
    shared: &Shared,
    home: &Path,
    placement: &Placement,
    identity: &NodeIdentity,
    generation: u64,
    press: Option<Arc<dyn SignIn>>,
    owed: Option<OwedUpdate>,
) -> Result<LinkFailure, LinkFailure> {
    // `ssh` reads the alias at every dial, so a fix the operator makes to
    // it reaches the next one; a connection the watch or the operator
    // ended is replaced.
    let upstream = {
        let mut slot = lock(&shared.upstream);
        match slot.as_ref() {
            Some(upstream) if !upstream.closed() => Arc::clone(upstream),
            _ => {
                let upstream = Arc::new(Upstream::new(SshTarget::new(home, &placement.alias)));
                *slot = Some(Arc::clone(&upstream));
                upstream
            }
        }
    };
    // Only the attempt their Retry started may ask, and only at its first
    // dial: the update that follows an attach dials again and asks nobody.
    upstream.may_ask(press);
    // That press is owed to an update that stopped on a sign-in: it signs in
    // for the update, and the attach takes the session the update left.
    // A press that step did not dial for, on a session already open, is
    // spent with it: no later dial of this connection asks.
    if let Some((machine, core)) = owed {
        let updated = update_core(shared, &upstream, placement, identity, machine, core);
        upstream.may_ask(None);
        return Err(updated);
    }
    // The split runs on this connection's one sign-in, before the attach
    // takes the session: a login that asks (a password, a key's passphrase)
    // is answered once, by the press that started this dial.
    if split_due(shared) {
        let signed_in = upstream.system();
        upstream.may_ask(None);
        signed_in.map_err(attach_failure)?;
        if split_from_core(shared, &upstream, home, placement, identity) {
            return Err(LinkFailure::Split);
        }
    }
    let channel = upstream.attach(&placement.program, placement.state_dir.as_deref());
    upstream.may_ask(None);
    let channel = channel.map_err(attach_failure)?;
    let stream = channel.stream;
    {
        let mut state = lock(&shared.state);
        if state.stopping {
            return Err(LinkFailure::Stopping);
        }
        // Ended by the operator while it was dialled: it is never served.
        if state.disconnected {
            return Err(LinkFailure::Ended("disconnected".to_owned()));
        }
        state.link = Some(stream.shutdown_handle());
    }
    let ended = serve_link(
        &stream,
        placement,
        identity,
        shared,
        &channel.stderr,
        generation,
    );
    lock(&shared.state).link = None;
    stream.shutdown_handle().shutdown();
    match ended {
        Err(LinkFailure::CoreOlder { machine, release }) => Err(update_core(
            shared, &upstream, placement, identity, machine, release,
        )),
        ended => ended,
    }
}

/// Whether this connection still owes its one try at the split: a node
/// that knows its state folder, which every node a window starts does.
fn split_due(shared: &Shared) -> bool {
    splits(shared.updates.as_ref()) && lock(&shared.state).split_failed.is_none()
}

/// Whether a node with these `updates` is split from its core at all
/// (`NodeRole::splits`).
fn splits(updates: Option<&Updates>) -> bool {
    updates.is_some()
}

/// The words that run the `hide` beside the core's program on its machine,
/// with the core's state folder when it is not that account's own. A core
/// was only ever moved between Macs, so the words are a POSIX shell's.
fn core_hide(placement: &Placement) -> Vec<String> {
    let folder = placement
        .program
        .rsplit_once('/')
        .map_or("", |(folder, _)| folder);
    let hide = format!("{folder}/hide");
    match &placement.state_dir {
        Some(state_dir) => vec![
            "env".to_owned(),
            format!("HIDE_STATE_DIR={state_dir}"),
            hide,
        ],
        None => vec![hide],
    }
}

/// How long this machine's endpoint has to meet its core's machine on the
/// connection two Hides use, before the split is given up for this
/// connection: past a dial's own bound and its hello's, so the dial says
/// why first.
const MEET_WITHIN: Duration = Duration::from_secs(
    hide_peer::limits::DIAL_WITHIN.as_secs() + hide_peer::limits::HELLO_WITHIN.as_secs() + 5,
);

/// Splits this machine from its core when that core runs this build (PRD
/// device-connect-iroh D-46, B45): the two pair over the SSH login the
/// move used, without a question, meet once on the connection two Hides
/// use, and this machine's placement record is set aside
/// (`moved_core::split`). All of it runs on the session `upstream` holds,
/// signed in already, which the attach takes after a split that did not
/// happen. Answers whether the two were split. A split that failed changes
/// nothing and is recorded for the window, so the node links as before; a
/// core of another build is asked nothing and records nothing, since the
/// link's handshake updates or refuses it as it always did, and an updated
/// core is split from on the dial that follows.
fn split_from_core(
    shared: &Shared,
    upstream: &Upstream,
    home: &Path,
    placement: &Placement,
    identity: &NodeIdentity,
) -> bool {
    let failed = |code: &'static str, detail: String| {
        lock(&shared.state).split_failed = Some(code);
        hide_core::diagnostic!(json!({
            "component": "node_role",
            "kind": "split.failed",
            "core": placement.node,
            "code": code,
            "detail": detail,
        }));
        false
    };
    let Some(updates) = shared.updates.as_ref() else {
        return failed(
            "split_not_saved",
            "the node knows no state folder".to_owned(),
        );
    };
    let machine = match hide_platform::host::machine_id() {
        Ok(machine) => machine,
        Err(error) => return failed("split_not_saved", format!("the machine id: {error}")),
    };
    let me = hide_peer::pairing::Me {
        name: hide_peer::link::clean_name(&identity.label).unwrap_or_else(|| identity.node.clone()),
        device: identity.node.clone(),
    };
    let reach = crate::pairing_ssh::Reach {
        home: home.to_owned(),
        command_folder: None,
        hide: Some(core_hide(placement)),
    };
    // Read before anything is asked of the core, and changing nothing
    // there: only the core the placement names, running this build, is
    // split from (D-46). Any other is the link's handshake's to answer, as
    // it always was: an older one is updated first, a newer or another
    // build refused, and so is another node.
    let there = crate::pairing_ssh::core_on(upstream, &reach);
    let this_build = matches!(
        &there,
        Ok(Some(core)) if core.node == placement.node
            && crate::build_order::standing(
                (&identity.build, &identity.release),
                (&core.build, &core.release),
            ) == crate::build_order::Standing::Same
    );
    if !this_build {
        hide_core::diagnostic!(json!({
            "component": "node_role",
            "kind": "split.not_this_build",
            "core": placement.node,
            "there": match &there {
                Ok(Some(core)) => json!({"node": core.node, "release": core.release}),
                Ok(None) => json!(null),
                Err(error) => json!(error),
            },
        }));
        return false;
    }
    let ask = |request: &str, key: &hide_peer::protocol::PeerKey, grant: Option<&str>| {
        crate::pairing_ssh::accept_on(
            &crate::pairing_ssh::Ssh(upstream),
            &reach,
            &crate::pairing_ssh::Accept {
                request,
                me: &me,
                key,
                helper: None,
                grant,
            },
        )
    };
    let install = shared.install.panes.clone();
    let splitting = crate::moved_core::Splitting {
        home,
        state_dir: &updates.state_dir,
        machine: &machine,
        me: &me,
        core: &placement.node,
        panes: hide_kit::layout::PanesInstall {
            id: install.as_ref().map(|install| install.id.clone()),
            cli: install.map(|install| install.cli),
        },
    };
    hide_core::diagnostic!(json!({
        "component": "node_role",
        "kind": "split.started",
        "core": placement.node,
    }));
    let meet = |core: &hide_peer::pairing::Accepted| {
        crate::peer_host::meets(
            &updates.peer,
            &hide_peer::protocol::PeerAddr::new(core.key, core.candidates.clone()),
            MEET_WITHIN,
        )
    };
    match crate::moved_core::split(&splitting, &ask, &meet) {
        Ok(()) => true,
        Err(failure) => failed(failure.code, failure.detail),
    }
}

/// Updates the core, which runs an older build, to this node's (PRD
/// core-host-node-move B10): this build goes into a version folder beside
/// the core's on its machine, and its own `hided core-update` replaces the
/// core and goes back to the previous build when the new one does not take
/// links. Once per connection (B20): a failed update is not tried again
/// until the next one, and the core is then refused as older; an update the
/// core reported done is failed too when the core answers as older again
/// before a link went live.
fn update_core(
    shared: &Shared,
    upstream: &Upstream,
    placement: &Placement,
    identity: &NodeIdentity,
    machine: String,
    core: crate::build_order::Release,
) -> LinkFailure {
    let Some(updates) = shared.updates.as_ref() else {
        return LinkFailure::Refused("other_build".to_owned());
    };
    // Spent: refused as older until the next connection.
    let spent = lock(&shared.state).update.attempt();
    if let Err(Spent { reason, now }) = spent {
        if now {
            hide_core::diagnostic!(json!({
                "component": "node_role",
                "kind": "update.failed",
                "core": placement.node,
                "reason": reason,
            }));
        }
        return LinkFailure::UpdateFailed {
            reason,
            machine,
            core,
        };
    }
    let updating = Phase::Updating {
        machine: machine.clone(),
        core: core.clone(),
    };
    if set_phase(shared, updating) {
        return LinkFailure::Stopping;
    }
    let intent = crate::core_update::new_intent();
    let log = |kind: &str, fields: serde_json::Value| {
        let mut record = json!({
            "component": "node_role",
            "kind": kind,
            "intent": intent,
            "core": placement.node,
        });
        if let (Some(record), serde_json::Value::Object(fields)) = (record.as_object_mut(), fields)
        {
            record.extend(fields);
        }
        hide_core::diagnostic!(record);
    };
    let failed = |reason: String| {
        lock(&shared.state).update = Update::Failed(reason.clone());
        log("update.failed", json!({"reason": reason}));
        LinkFailure::UpdateFailed {
            reason,
            machine: machine.clone(),
            core: core.clone(),
        }
    };
    log("update.started", json!({"core_release": core}));
    let root = match hide_kit::build_of(&placement.program) {
        Ok(build) => build.root,
        Err(reason) => return failed(reason),
    };
    let packages = hide_node::ssh::host::HelperPackages::new(
        Some(updates.packages.clone()),
        crate::cli::RELEASE,
    );
    let program = match upstream.install_build(&packages, &root) {
        Ok(program) => program,
        // A dial that stopped on a sign-in or a server key waits for the
        // operator's Retry like the link's own, and leaves this
        // connection's update untried for it.
        Err(SessionError::Ssh(failure)) if !failure.problem.retried() => {
            lock(&shared.state).update_owed = Some((machine, core));
            return LinkFailure::Operator(failure);
        }
        Err(reason) => return failed(format!("upload: {reason}")),
    };
    log("update.uploaded", json!({"program": program}));
    let mut command = vec![
        program.clone(),
        "core-update".to_owned(),
        "--previous".to_owned(),
        placement.program.clone(),
        "--intent".to_owned(),
        intent.clone(),
    ];
    if let Some(state_dir) = &placement.state_dir {
        command.extend(["--state-dir".to_owned(), state_dir.clone()]);
    }
    let output = match upstream.run(
        &command,
        crate::core_update::OUTPUT_CAP,
        crate::core_update::WITHIN,
    ) {
        Ok(output) => output,
        Err(error) => return failed(format!("core-update: {error}")),
    };
    if let Err(reason) = crate::core_update::outcome(
        &String::from_utf8_lossy(&output.stdout),
        &output.status.to_string(),
        &String::from_utf8_lossy(&output.stderr),
    ) {
        return failed(reason);
    }
    // The node's record names the program its next dials run there.
    let recorded = crate::placement::update(&updates.state_dir, &identity.node, |record| {
        record.program = program.clone();
    });
    let unrecorded = match recorded {
        Ok(true) => None,
        Ok(false) => Some("the placement record is gone".to_owned()),
        Err(reason) => Some(reason),
    };
    if let Some(reason) = unrecorded {
        // The core runs this build; the record keeps naming the previous
        // build's program, which the update kept.
        log("update.record_failed", json!({"reason": reason}));
    }
    log("update.done", json!({"program": program}));
    lock(&shared.state).update = Update::Unproven;
    LinkFailure::CoreUpdated { program }
}

/// Why a dial for the attach role failed. Only a dial that never reached
/// the machine's SSH server is unreachable, and only it is probed; one that
/// failed on the way after the server answered is a transport failure a move
/// may change; a host key, a sign-in or this computer's `ssh` waits for the
/// operator.
fn attach_failure(error: SessionError) -> LinkFailure {
    if let SessionError::Ssh(failure) = &error
        && !failure.problem.retried()
    {
        return LinkFailure::Operator(failure.clone());
    }
    if error.never_reached_server() {
        LinkFailure::Unreachable(error.to_string())
    } else if error.a_move_can_change() {
        LinkFailure::Transport(format!("ssh: {error}"))
    } else {
        LinkFailure::Ended(format!("ssh: {error}"))
    }
}

/// Why the handshake on the attach channel failed: cut off or unanswered is
/// the connection's failure, an unreadable line is not.
fn handshake_failure(error: attach::HandshakeError) -> LinkFailure {
    match error {
        attach::HandshakeError::Lost(message) => LinkFailure::Transport(message),
        attach::HandshakeError::Unreadable(message) => LinkFailure::Ended(message),
    }
}

fn serve_link(
    stream: &LocalStream,
    placement: &Placement,
    identity: &NodeIdentity,
    shared: &Shared,
    stderr: &Mutex<Vec<u8>>,
    generation: u64,
) -> Result<LinkFailure, LinkFailure> {
    let ended = LinkFailure::Ended;
    let mut reader = BufReader::new(stream.duplicate());
    let mut writer = stream.duplicate();
    reader
        .get_ref()
        .set_read_timeout(Some(HANDSHAKE_TIMEOUT))
        .map_err(|error| ended(error.to_string()))?;
    // What the attach role said on its standard error, beside why its
    // channel gave no handshake.
    let silent = |error: attach::HandshakeError| {
        let said = String::from_utf8_lossy(&lock(stderr)).trim().to_owned();
        handshake_failure(if said.is_empty() {
            error
        } else {
            match error {
                attach::HandshakeError::Lost(message) => {
                    attach::HandshakeError::Lost(format!("{message} ({said})"))
                }
                attach::HandshakeError::Unreadable(message) => {
                    attach::HandshakeError::Unreadable(format!("{message} ({said})"))
                }
            }
        })
    };
    match attach::read_line(&mut reader).map_err(silent)? {
        Line::Attach(outcome) => return Err(LinkFailure::Attach(outcome)),
        Line::Core(core) if core.node != placement.node => {
            return Err(LinkFailure::WrongCore(core.node));
        }
        Line::Core(core) => {
            let standing = crate::build_order::standing(
                (&identity.build, &identity.release),
                (&core.build, &core.release),
            );
            let refused = match standing {
                crate::build_order::Standing::Same => None,
                crate::build_order::Standing::Older => Some(LinkFailure::CoreNewer {
                    machine: core.label.clone(),
                    release: core.release.clone(),
                }),
                crate::build_order::Standing::Newer => Some(LinkFailure::CoreOlder {
                    machine: core.label.clone(),
                    release: core.release.clone(),
                }),
                crate::build_order::Standing::Unordered => {
                    Some(LinkFailure::Refused("other_build".to_owned()))
                }
            };
            if let Some(refused) = refused {
                hide_core::diagnostic!(json!({
                    "component": "node_role",
                    "kind": "link.build_refused",
                    "core": placement.node,
                    "reason": refused.to_string(),
                    "node_build": identity.build,
                    "core_build": core.build,
                    "node_release": identity.release,
                    "core_release": core.release,
                }));
                return Err(refused);
            }
        }
        _ => {
            return Err(ended(
                "the core's machine answered another line than its core's".to_owned(),
            ));
        }
    }
    attach::write_line(
        &mut writer,
        &Line::Node(NodeHello {
            node: identity.node.clone(),
            label: identity.label.clone(),
            build: identity.build.clone(),
            release: identity.release.clone(),
        }),
    )
    .map_err(LinkFailure::Transport)?;
    let accepted = match attach::read_line(&mut reader).map_err(handshake_failure)? {
        Line::Accepted(accepted) => accepted,
        Line::Refused(refusal) => return Err(LinkFailure::Refused(refusal.reason)),
        _ => {
            return Err(ended(
                "the core answered another line than its answer".to_owned(),
            ));
        }
    };
    reader
        .get_ref()
        .set_read_timeout(None)
        .map_err(|error| ended(error.to_string()))?;
    hide_core::diagnostic!(json!({
        "component": "node_role",
        "kind": "link.accepted",
        "core": placement.node,
        "port": accepted.port,
    }));
    // From here the connection carries the link and the screens' streams;
    // what the reader read past the acceptance is the core's first frames.
    let pending = reader.buffer().to_vec();
    drop(reader);
    drop(writer);
    let (core, link) = Mux::start(stream.duplicate(), pending)
        .map_err(|error| LinkFailure::Transport(format!("link_mux: {error}")))?;
    let core = Arc::new(core);
    let carried = carry_link(shared, identity, accepted, generation, &core, link);
    core.close();
    carried
}

/// Serves the core's calls on `link` once the core took the node, with the
/// screens' way to the core held for the link's life and ended with it.
fn carry_link(
    shared: &Shared,
    identity: &NodeIdentity,
    accepted: Accepted,
    generation: u64,
    core: &Arc<Mux>,
    link: LocalStream,
) -> Result<LinkFailure, LinkFailure> {
    let forward = core
        .forward(accepted.port)
        .map_err(|error| LinkFailure::Transport(format!("relay_forward: {error}")))?;
    let terminals = Arc::new(NodeTerminals::for_screen(
        Arc::clone(&shared.screen),
        shared.install.clone(),
    ));
    let roots = match &shared.roots_changed {
        Some(changed) => {
            changed(&[]);
            let changed = Arc::clone(changed);
            hide_host::serve::OpenedRoots::telling(move |roots| changed(roots))
        }
        None => hide_host::serve::OpenedRoots::telling(|_| {}),
    };
    if set_phase(shared, Phase::Live(accepted.clone())) {
        return Err(LinkFailure::Stopping);
    }
    shared.live.send_replace(Some(Arc::new(LiveLink {
        generation,
        accepted,
        relay_port: forward.port(),
        terminals: Arc::clone(&terminals),
        core: Arc::clone(core),
    })));
    let browser = shared
        .browser
        .as_ref()
        .map(|browser| crate::node_browser::LinkBrowser {
            browser: Arc::clone(browser),
            generation,
        });
    let link_end = serve(
        link.duplicate(),
        link,
        identity,
        &terminals,
        &roots,
        browser
            .as_ref()
            .map(|browser| browser as &dyn hide_host::browser_gateway::BrowserGateway),
    );
    shared.live.send_replace(None);
    if let Some(changed) = &shared.roots_changed {
        changed(&[]);
    }
    drop(forward);
    Ok(LinkFailure::Lost(match link_end {
        Ok(reason) | Err(reason) => reason,
    }))
}

/// Answers the core's calls until the link ends. The link carries what the
/// handshake read past its end (`Mux::start`): the core's first call.
fn serve(
    reader: LocalStream,
    writer: LocalStream,
    identity: &NodeIdentity,
    terminals: &NodeTerminals,
    roots: &hide_host::serve::OpenedRoots,
    browser: Option<&dyn hide_host::browser_gateway::BrowserGateway>,
) -> Result<String, String> {
    // The link's end closes its stream (`LinkEnd::Shut`), whichever end
    // ended the link.
    let ending = writer.shutdown_handle();
    let carrier_end = writer.shutdown_handle();
    let relay = browser.map(|browser| browser.relay_address());
    crate::node_streams::serve(
        reader,
        writer,
        move || carrier_end.shutdown(),
        relay,
        |input, output| {
            hide_host::serve::serve_with(
                input,
                output,
                hide_host::serve::Services {
                    end: hide_host::serve::LinkEnd::Shut(Box::new(move || ending.shutdown())),
                    terminals: Some(terminals),
                    checkout_callers: true,
                    opened_roots: Some(roots),
                    browser,
                    worktree_facts: identity.worktree_facts.clone(),
                    panes: None,
                },
            )
        },
    )
    .map(|()| "link_closed".to_owned())
    .map_err(|error| format!("link_failed: {error}"))
}

/// The installation a node-role daemon running `program` is, for the
/// account at `home`: its kit takes its parts from the app or the build Hide
/// placed that it runs (a development build installs nothing), and its
/// panes name the installation that kit writes the hooks of. A call from a
/// pane an earlier start named by its folder is answered when it holds the
/// node's reference (`Installation::also`); bridge discovery finds the
/// node by its own name only.
fn node_installation(program: &Path, home: Option<&Path>) -> Installation {
    Installation::of(
        hide_host::serve::KitPlace::of_program(program, home),
        program,
        &[],
    )
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A node-role daemon's panes name the installation its kit writes and
    /// judges the hooks of, decided once at its start
    /// (`node_installation`): a whole build in an install root names that
    /// root, and a program that installs nothing (a lone `hided` in a build
    /// folder, a copy anywhere else) names none while it still answers the
    /// panes an earlier start named by its folder. Before, its panes named
    /// the folder while its kit, decided again per link, installed nothing
    /// (with-hide/hide#3034).
    #[test]
    fn a_node_roles_panes_name_the_installation_its_kit_writes_the_hooks_of() {
        let dir = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
        let home = root.join("home");
        let exe = |folder: &Path, name: &str| {
            folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
        };
        let place = |folder: &Path, names: &[&str]| {
            std::fs::create_dir_all(folder).unwrap();
            for name in names {
                std::fs::write(exe(folder, name), b"stand-in").unwrap();
            }
            exe(folder, names[0])
        };
        struct NoScreen;
        impl hide_node::terminal::OutputSink for NoScreen {
            fn key_refused(
                &self,
                _pane: &str,
                _kind: &'static str,
                _senders: hide_node::terminal::KeySenders,
            ) -> bool {
                true
            }

            fn output(&self, _: &str, _: &[u8], _: bool) {}
            fn forget(&self, _: &str) {}
            fn clipboard(&self, _: &str, _: &[u8]) {}
        }
        // What its panes are handed and what its link's kit writes, both read
        // from the terminals a link of the role serves with (`serve_link`).
        let agrees = |program: &Path| {
            let terminals = NodeTerminals::for_screen(
                Arc::new(NoScreen),
                node_installation(program, Some(&home)),
            );
            let install = hide_host::serve::Terminals::installation(&terminals).clone();
            let written = hide_host::kit::kit_target(&install.kit, &home, Default::default())
                .ok()
                .map(|target| target.install);
            assert_eq!(
                terminals.pane_install().map(|pane| pane.id.clone()),
                written,
                "{}",
                program.display()
            );
            install
        };
        let whole = ["hided", "hide", "hide-agent-hooks"];
        let core_root = hide_kit::layout::core_root(&home);
        let named = format!("root:{}", core_root.display());

        let placed = agrees(&place(&core_root.join("0123456789abcdef"), &whole));
        assert_eq!(placed.id(), Some(named.as_str()));
        let lone = agrees(&place(&core_root.join("fedcba9876543210"), &["hided"]));
        assert_eq!(lone.id(), None);
        assert_eq!(lone.also, [named]);
        let stray = agrees(&place(&root.join("Downloads/0123456789abcdef"), &whole));
        assert_eq!(stray.id(), None);
    }

    fn addresses(last: u8) -> Option<BTreeSet<IpAddr>> {
        Some(BTreeSet::from([IpAddr::from([192, 168, 1, last])]))
    }

    /// A core that goes back to an older build after its update is updated
    /// once per connection, not once per dial: the second ask before a live
    /// link is the failed answer, and only a live link or a new connection
    /// gives the next update its try.
    #[test]
    fn an_update_that_does_not_hold_until_a_live_link_is_spent() {
        let mut update = Update::Untried;
        assert_eq!(update.attempt(), Ok(()));
        update = Update::Unproven;
        assert_eq!(
            update.attempt(),
            Err(Spent {
                reason: UPDATE_NOT_KEPT.to_owned(),
                now: true,
            })
        );
        assert_eq!(
            update.attempt(),
            Err(Spent {
                reason: UPDATE_NOT_KEPT.to_owned(),
                now: false,
            })
        );
        // A failure stays spent across a live link; a new connection ends it.
        update.held();
        assert!(update.attempt().is_err());

        let mut update = Update::Unproven;
        update.held();
        assert_eq!(update.attempt(), Ok(()));
    }

    #[test]
    fn a_sleep_or_a_new_address_set_is_seen_and_an_ordinary_look_is_not() {
        let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let monotonic = Instant::now();
        let mut look = Look::new(wall, monotonic, addresses(2));
        let step = WATCH_EVERY;
        assert_eq!(
            look.moved(wall + step, monotonic + step, addresses(2)),
            None
        );
        // The monotonic clock stood still for a minute the wall clock ran.
        let wall = wall + step + Duration::from_secs(60);
        let monotonic = monotonic + step * 2;
        assert_eq!(look.moved(wall, monotonic, addresses(2)), Some("slept"));
        let (wall, monotonic) = (wall + step, monotonic + step);
        assert_eq!(look.moved(wall, monotonic, addresses(3)), Some("network"));
        // An unreadable set says nothing and keeps the last one.
        let (wall, monotonic) = (wall + step, monotonic + step);
        assert_eq!(look.moved(wall, monotonic, None), None);
        let (wall, monotonic) = (wall + step, monotonic + step);
        assert_eq!(look.moved(wall, monotonic, addresses(3)), None);
        // A wall clock set back is not a sleep.
        assert_eq!(
            look.moved(
                wall - Duration::from_secs(3600),
                monotonic + step,
                addresses(3)
            ),
            None
        );
    }

    /// A screen opened while the link is down has drawn no core: the frame
    /// gives it the alias the node dials, and no machine name the core's
    /// hello has not given.
    #[test]
    fn a_held_screen_is_told_the_alias_the_core_is_dialed_by() {
        let frame = Phase::Waiting {
            reason: LinkFailure::Unreachable("connection refused".to_owned()),
        }
        .link_frame("mini", None, true)
        .unwrap();
        assert_eq!(
            frame["payload"],
            json!({"phase": "waiting", "machine": null, "alias": "mini", "problem": null, "sign_in": null, "splits": true})
        );
        let frame = Phase::Disconnected.link_frame("mini", None, false).unwrap();
        assert_eq!(frame["payload"]["splits"], false);
        assert_eq!(frame["payload"]["alias"], "mini");
    }

    /// A dial that failed on what only the operator can change waits for
    /// them, and the held screen is told which failure it is; what a network
    /// or a server coming back can change keeps its retry.
    #[test]
    fn a_dial_the_operator_must_fix_stops_and_names_its_problem() {
        use hide_node_link::device::{SshFailure, SshProblem};
        for problem in [
            SshProblem::SignInNeeded,
            SshProblem::SignInRefused,
            SshProblem::HostKeyChanged,
            SshProblem::PolicyRefused,
            SshProblem::SshMissing,
            SshProblem::OpenSshOld,
            SshProblem::HideUpdated,
        ] {
            let reason = attach_failure(SessionError::Ssh(SshFailure {
                problem,
                detail: "detail".to_owned(),
            }));
            assert!(reason.waits_for_operator(), "{problem:?}");
            let frame = Phase::Waiting { reason }
                .link_frame("mini", None, false)
                .unwrap();
            assert_eq!(frame["payload"]["phase"], "stopped");
            assert_eq!(
                frame["payload"]["problem"],
                hide_core::DeviceProblem::of(problem).code()
            );
        }
        for (error, _) in dial_outcomes() {
            let owed = matches!(&error, SessionError::Ssh(failure) if !failure.problem.retried());
            assert_eq!(
                attach_failure(error.clone()).waits_for_operator(),
                owed,
                "{error}"
            );
        }
    }

    /// An update that stopped on a sign-in waits for the operator: no wake
    /// from the watch or a retry ends that wait, so no press means no dial.
    /// Their connect runs the update first, with the sign-in of the window
    /// that pressed, and the attach after it asks nobody and takes the
    /// session the update signed in (PRD system-ssh-device-link B33).
    #[test]
    fn an_update_stopped_on_a_sign_in_runs_first_on_the_next_press() {
        use hide_node_link::device::{SshFailure, SshProblem};
        let core = crate::build_order::Release {
            version: "1.0.0".to_owned(),
            order: 1010,
            commit: None,
        };
        let screen = Arc::new(ScreenSignIn::new("test", Box::new(|_| {})));
        let mut state = State {
            phase: Phase::Connecting,
            stopping: false,
            woken: false,
            asked: false,
            press: None,
            link: None,
            update: Update::Untried,
            disconnected: false,
            update_owed: Some(("mini".to_owned(), core.clone())),
            split_failed: None,
        };
        let stopped = LinkFailure::Operator(SshFailure {
            problem: SshProblem::SignInNeeded,
            detail: "detail".to_owned(),
        });
        assert!(stopped.waits_for_operator());
        state.woken = true;
        assert!(
            !state.wait_over(true),
            "a wake ended the wait on the operator"
        );
        let (press, owed) = state.next_attempt();
        assert!(
            press.is_none() && owed.is_none(),
            "an attempt without a press"
        );
        assert!(
            state.update_owed.is_some(),
            "an attempt without a press took the update"
        );

        state.asked = true;
        state.press = Some(screen.lease(7) as Arc<dyn SignIn>);
        assert!(state.wait_over(true));
        let (press, owed) = state.next_attempt();
        assert!(press.is_some_and(|press| !press.withdrawn()));
        assert_eq!(owed, Some(("mini".to_owned(), core)));
        // The attach after the update dials with no press of its own.
        let (press, owed) = state.next_attempt();
        assert!(press.is_none() && owed.is_none());
    }

    /// A node a window started is split from its core; one no window
    /// started stays the node it is.
    #[test]
    fn only_a_node_a_window_started_splits() {
        let updates = Updates {
            packages: PathBuf::from("/packages"),
            state_dir: PathBuf::from("/state"),
            peer: crate::peer_host::Settings {
                state_dir: PathBuf::from("/state"),
                build: "1.3.0-test".to_owned(),
                device: "macbook".to_owned(),
                release: false,
                name: None,
                direct: None,
                relay: None,
                relay_only: false,
                wsl: None,
                ssh: None,
            },
        };
        assert!(splits(Some(&updates)));
        // A node no window started knows no state folder to be a core on.
        assert!(!splits(None));
    }

    /// A split that failed is tried again only by a window's own Retry,
    /// which ends the live link for the next dial to run the split first; a
    /// connect no window pressed, as a launch's or `hide connect`'s, leaves
    /// the link and the cause as they are. That dial holds no press, since
    /// the screen that pressed ends with the link; the press of a wait on
    /// the operator is the one that signs in (PRD device-connect-iroh B45).
    #[test]
    fn only_a_window_s_retry_tries_a_failed_split_again() {
        let screen = Arc::new(ScreenSignIn::new("test", Box::new(|_| {})));
        let lease = |window| screen.lease(window) as Arc<dyn SignIn>;
        // A node whose link is up after its split failed.
        let mut state = State {
            phase: Phase::Connecting,
            stopping: false,
            woken: false,
            asked: false,
            press: None,
            link: None,
            update: Update::Untried,
            disconnected: false,
            update_owed: None,
            split_failed: Some("split_not_connected"),
        };
        assert!(!state.connects_again(None, lease));
        assert_eq!(state.split_failed, Some("split_not_connected"));

        assert!(state.connects_again(Some(7), lease));
        assert_eq!(state.split_failed, None, "the next dial owes the split");
        let (press, owed) = state.next_attempt();
        assert!(press.is_none() && owed.is_none());

        // That dial stopped on a sign-in: the press on that wait is leased
        // to the window that pressed, for one dial.
        state.split_failed = None;
        state.phase = Phase::Waiting {
            reason: LinkFailure::Operator(hide_node_link::device::SshFailure {
                problem: hide_node_link::device::SshProblem::SignInNeeded,
                detail: "detail".to_owned(),
            }),
        };
        assert!(state.connects_again(Some(7), lease));
        let (press, _) = state.next_attempt();
        assert!(press.is_some_and(|press| !press.withdrawn()));
        let (press, _) = state.next_attempt();
        assert!(press.is_none());

        // The operator ended the link: nothing but their reconnect dials.
        state.split_failed = Some("split_refused");
        state.disconnected = true;
        assert!(!state.connects_again(Some(7), lease));
        assert_eq!(state.split_failed, Some("split_refused"));
    }

    /// The port is probed for a dial that could not reach the core's
    /// machine, whatever its text, and never for another failure whose text
    /// happens to read the same.
    #[test]
    fn only_an_unreachable_dial_probes_the_core_machine_s_port() {
        let waiting = |reason| Phase::Waiting { reason };
        let silent = PortWatch::default();
        assert!(probes_port(
            &waiting(LinkFailure::Unreachable("connection refused".to_owned())),
            &silent
        ));
        for reason in [
            LinkFailure::Refused("unreachable_by_policy".to_owned()),
            LinkFailure::Ended("unreachable: the link dropped".to_owned()),
            LinkFailure::Attach(AttachOutcome::NoCore),
            LinkFailure::Stopping,
        ] {
            assert!(
                !probes_port(&waiting(reason.clone()), &silent),
                "{reason:?}"
            );
        }
        let answered = PortWatch { last: Some(true) };
        assert!(!probes_port(
            &waiting(LinkFailure::Unreachable("connection refused".to_owned())),
            &answered
        ));
    }

    /// A move starts the next attempt at once only where it may change the
    /// answer: a refused node keeps its backoff however the network moves.
    #[test]
    fn a_sleep_or_network_move_cuts_short_only_a_wait_a_move_can_change() {
        let waiting = |reason| Phase::Waiting { reason };
        for reason in [
            LinkFailure::Unreachable("connection refused".to_owned()),
            LinkFailure::Lost("link_failed: closed".to_owned()),
        ] {
            assert!(wakes_on_move(&waiting(reason.clone()), None), "{reason:?}");
        }
        for reason in [
            LinkFailure::Refused("other_build".to_owned()),
            LinkFailure::Refused("nodes_full".to_owned()),
            LinkFailure::Refused("dialed_device".to_owned()),
            LinkFailure::Attach(AttachOutcome::NoCore),
            LinkFailure::WrongCore("another".to_owned()),
            LinkFailure::Ended("ssh: host_key_changed".to_owned()),
        ] {
            assert!(!wakes_on_move(&waiting(reason.clone()), None), "{reason:?}");
        }
        assert!(!wakes_on_move(&Phase::Connecting, None));
    }

    /// Only a connection that never reached the core machine's SSH server
    /// is unreachable, so only it is probed.
    #[test]
    fn only_a_dial_that_never_reached_ssh_is_unreachable() {
        for (error, _) in dial_outcomes() {
            let failure = attach_failure(error.clone());
            assert_eq!(
                matches!(failure, LinkFailure::Unreachable(_)),
                error.never_reached_server(),
                "{error}"
            );
            if !error.never_reached_server() {
                assert!(!failure.to_string().starts_with("unreachable"), "{failure}");
            }
        }
    }

    /// Dial failures as `ssh` ends them, and whether a move of the network
    /// may change each.
    fn dial_outcomes() -> Vec<(SessionError, bool)> {
        use hide_node_link::device::{SshFailure, SshProblem};
        let ssh = |problem, detail: &str| {
            SessionError::Ssh(SshFailure {
                problem,
                detail: detail.to_owned(),
            })
        };
        vec![
            (ssh(SshProblem::Unreachable, "Connection refused"), true),
            (
                ssh(SshProblem::NameNotFound, "Could not resolve hostname"),
                true,
            ),
            (
                ssh(SshProblem::ProxyFailed, "kex_exchange_identification"),
                true,
            ),
            (
                ssh(SshProblem::Unclassified, "Connection reset by peer"),
                true,
            ),
            (
                ssh(SshProblem::SilentEnd, "the helper's output closed"),
                true,
            ),
            (
                ssh(SshProblem::SilentTimeout, "ssh did not sign in within 90 s"),
                true,
            ),
            (ssh(SshProblem::ConfigUnreadable, "Bad configuration"), true),
            (ssh(SshProblem::CheckFailed, "ssh -G did not answer"), true),
            (
                ssh(SshProblem::Busy, "4 other devices kept connecting"),
                true,
            ),
            (SessionError::Lost("the connection ended".to_owned()), true),
            (ssh(SshProblem::HostKeyChanged, "host key changed"), false),
            (
                ssh(SshProblem::SignInNeeded, "a question was needed"),
                false,
            ),
            (ssh(SshProblem::SignInRefused, "Permission denied"), false),
            (
                SessionError::Refused("the core's program is missing".to_owned()),
                false,
            ),
        ]
    }

    /// A move wakes a wait on what the network may have caused, and never
    /// one on what the operator or the core must change (D-09).
    #[test]
    fn a_move_wakes_a_transport_failure_but_not_what_must_be_fixed() {
        let waiting = |reason| Phase::Waiting { reason };
        for (error, wakes) in dial_outcomes() {
            assert_eq!(
                wakes_on_move(&waiting(attach_failure(error.clone())), None),
                wakes,
                "{error}"
            );
        }
        for (error, wakes) in [
            (
                attach::HandshakeError::Lost(
                    "the other side closed before the handshake".to_owned(),
                ),
                true,
            ),
            (
                attach::HandshakeError::Lost(
                    "the handshake could not be read: timed out".to_owned(),
                ),
                true,
            ),
            (
                attach::HandshakeError::Unreadable("the handshake line is too long".to_owned()),
                false,
            ),
        ] {
            assert_eq!(
                wakes_on_move(&waiting(handshake_failure(error.clone())), None),
                wakes,
                "{error}"
            );
        }
        for reason in [
            "other_build",
            "nodes_full",
            "dialed_device",
            "own_node",
            "already_linked",
        ] {
            assert!(!wakes_on_move(
                &waiting(LinkFailure::Refused(reason.to_owned())),
                None
            ));
        }
    }

    /// Link-local addresses come and go on their own; they are no move.
    #[test]
    fn link_local_addresses_coming_and_going_are_no_network_move() {
        let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let monotonic = Instant::now();
        let with = |extra: &[IpAddr]| {
            let mut set = addresses(2).unwrap();
            set.extend(extra.iter().copied());
            Some(set)
        };
        let mut look = Look::new(wall, monotonic, with(&[]));
        let step = WATCH_EVERY;
        let awdl: IpAddr = "fe80::1c2d:3eff:fe4f:5a6b".parse().unwrap();
        let auto: IpAddr = "169.254.10.20".parse().unwrap();
        assert_eq!(
            look.moved(wall + step, monotonic + step, with(&[awdl, auto])),
            None
        );
        let routable: IpAddr = "2001:db8::5".parse().unwrap();
        assert_eq!(
            look.moved(wall + step * 2, monotonic + step * 2, with(&[routable])),
            Some("network")
        );
    }

    /// Through the watch's looks: a port that answers during an unreachable
    /// outage is probed once and then left alone until the outage ends or
    /// the machine moves; a silent port is probed each look and wakes the
    /// node once when it answers.
    #[test]
    fn the_watch_probes_an_answering_port_once_per_outage() {
        let unreachable = Phase::Waiting {
            reason: LinkFailure::Unreachable("connection reset".to_owned()),
        };
        let mut port = PortProbe::default();
        let mut probes = 0;
        for _ in 0..10 {
            assert!(!port.look(&unreachable, || {
                probes += 1;
                true
            }));
        }
        assert_eq!(probes, 1, "an answering port is probed once per outage");

        port.moved();
        let mut probes = 0;
        for _ in 0..3 {
            port.look(&unreachable, || {
                probes += 1;
                true
            });
        }
        assert_eq!(probes, 1, "a move starts the probes over");

        // A link that lived ends the outage; the next one starts over.
        let lost = Phase::Waiting {
            reason: LinkFailure::Lost("link_closed".to_owned()),
        };
        assert!(!port.look(&lost, || unreachable!("not probed after a lost link")));
        let mut answers = [false, false, true, true].into_iter();
        let woke: Vec<bool> = (0..4)
            .map(|_| port.look(&unreachable, || answers.next().unwrap()))
            .collect();
        assert_eq!(
            woke,
            [false, false, true, false],
            "a new outage, a port that comes back"
        );
    }

    /// One unreachable wait after another is one outage: a port silent in
    /// the first wait and answering at the first look of the next wakes the
    /// node, however soon after the retry SSH came back.
    #[test]
    fn a_port_that_comes_back_between_two_unreachable_waits_wakes_the_node() {
        let unreachable = |cause: &str| Phase::Waiting {
            reason: LinkFailure::Unreachable(cause.to_owned()),
        };
        let mut port = PortProbe::default();
        assert!(!port.look(&unreachable("reset"), || false));
        assert!(!port.look(&Phase::Connecting, || unreachable!(
            "not probed while connecting"
        )));
        assert!(
            port.look(&unreachable("disconnected"), || true),
            "the port came back during the outage"
        );
    }

    #[test]
    fn only_a_port_that_was_silent_and_answers_again_wakes_the_node() {
        let mut port = PortWatch::default();
        assert!(!port.came_back(true), "a port answering from the start");
        assert!(!port.came_back(true));
        let mut port = PortWatch::default();
        assert!(!port.came_back(false));
        assert!(!port.came_back(false));
        assert!(port.came_back(true));
        assert!(!port.came_back(true), "once per return");
    }
}
