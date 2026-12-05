//! Hide Bot's worker (ADR 0066, Seats): the one thread that owns every
//! agent-wide piece of Desk (engineering practice: resident processes): the
//! look at each agent, its adapter's install, the reader of the agents'
//! commands, Hide AI's verdicts. Each seat's process is its runner's
//! ([`super::seat`]): the worker starts at most
//! [`crate::model::DESK_THREADS_CAP_MAX`] runners, one per seat, hands each
//! the orders for its seat and never waits on one, so a start, an end or a
//! measure in one seat holds no other (D-06). What either learns reaches
//! the runtime as a [`Report`] under a short lock. The worker ends every
//! runner, and through it every process, on `Off`, when its channel closes
//! (the runtime is gone) and with hided itself.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, Weak};

use hide_desk::AdapterId;
use hide_desk::adapter::{self, Paths};
use hide_desk::install::{self, InstallError};
use hide_desk::read_ahead::Unread;
use hide_desk::session::{Choices, OpenError};
use hide_platform::programs;
use serde_json::json;

use super::super::Runtime;
use super::seat::{self, SeatOrder, SeatReport};
use crate::desk::DeskPlatform;
use crate::handle::ChangeNotifier;
use crate::model::{DESK_THREADS_CAP_MAX, DeskAgentState};

pub(super) enum Order {
    /// Hide AI read the reply: its line and whether it asks, or none.
    Verdict {
        thread: u64,
        reply: u64,
        read: Option<crate::labels::DeskReplyRead>,
    },
    /// Look at every agent (its adapter, Node, its own CLI), install every
    /// adapter not in place (D-80), and read the commands of each agent in
    /// place and switched on in Settings › Agents (`on`) whose list is not
    /// read yet or is stale against its last read ahead (`marks`,
    /// [`super::lists`]).
    Check {
        marks: crate::agent_commands::ReadMarks,
        on: Vec<AdapterId>,
        /// The agents the operator is signed out of, as Settings reads it: a
        /// sign-out and the sign-in after it each read the list again.
        signed_out: Vec<AdapterId>,
        /// The operator asked for it (`다시 시작`): a list whose read failed
        /// is tried once more on the same mark.
        retry: bool,
    },
    /// The agents switched on or signed in moved in the catalog: only the
    /// list reader is told, which keeps the agents in place itself.
    Lists {
        marks: crate::agent_commands::ReadMarks,
        on: Vec<AdapterId>,
        signed_out: Vec<AdapterId>,
    },
    /// Install `adapter`'s adapter; `asked` when the operator pressed
    /// `다시 받기`.
    Install {
        adapter: AdapterId,
        asked: bool,
    },
    /// An order for the process in seat `.0`, handed to its runner.
    Seat(usize, SeatOrder),
    /// Desk was turned off: ends every seat's runner and its process, and
    /// every install under way, whose staging folders go with them
    /// (engineering principle 14).
    Off,
    Installed(AdapterId, Result<(), InstallError>),
    /// The `/` menu opened on `adapter`: its list is read again when what
    /// it depends on moved.
    CommandsCheck(AdapterId),
    /// A read of `adapter`'s commands ahead of the operator ended
    /// ([`super::lists`]).
    ListRead {
        adapter: AdapterId,
        result: Result<
            (
                hide_desk::commands::Commands,
                crate::agent_commands::ReadMark,
            ),
            Unread,
        >,
    },
    /// The runtime is gone: end every runner and the worker.
    Shutdown,
}

/// What the worker and the seats' runners tell the runtime.
pub(super) enum Report {
    /// Hide AI's read of a finished reply (D-11, D-29, D-30).
    Verdict {
        thread: u64,
        reply: u64,
        read: Option<crate::labels::DeskReplyRead>,
    },
    Availability(Vec<(AdapterId, DeskAgentState, Option<String>)>),
    Installing {
        adapter: AdapterId,
        asked: bool,
    },
    Choices {
        adapter: AdapterId,
        choices: Choices,
    },
    /// The agent's commands, the whole list again: from a seat's session,
    /// or read ahead with what the read depended on (`read`).
    Commands {
        adapter: AdapterId,
        commands: hide_desk::commands::Commands,
        read: Option<crate::agent_commands::ReadMark>,
    },
    /// A read of the agent's commands ahead of the operator brought none.
    Unread {
        adapter: AdapterId,
        why: crate::model::DeskCommandsUnread,
    },
    /// What the runner of seat `.0` learned of its process.
    Seat(usize, SeatReport),
}

/// How the worker and each runner reach the runtime: under its lock for one
/// report, then Hide AI asked off it.
#[derive(Clone)]
pub(super) struct Reporter {
    runtime: Weak<Mutex<Runtime>>,
    notifier: ChangeNotifier,
    /// The worker's channel, where Hide AI's answers go back.
    orders: Sender<Order>,
}

impl Reporter {
    pub(super) fn report(&self, report: Report) {
        let Some(runtime) = self.runtime.upgrade() else {
            return;
        };
        let (changed, verdicts) = {
            let mut guard = runtime
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (guard.desk_report(report), guard.take_desk_verdicts())
        };
        drop(runtime);
        if changed {
            self.notifier.notify();
        }
        // Off the lock: an analyzer that is down answers at once.
        if let Some((analyzer, language, asks)) = verdicts {
            for ask in asks {
                let orders = self.orders.clone();
                let (thread, reply) = (ask.thread, ask.reply);
                for job in crate::labels::desk_reply_jobs(
                    language,
                    thread,
                    reply,
                    &ask.operator,
                    &ask.text,
                    &ask.questions,
                    move |read| {
                        let _ = orders.send(Order::Verdict {
                            thread,
                            reply,
                            read,
                        });
                    },
                ) {
                    analyzer.submit(job);
                }
            }
        }
    }

    /// Whether the runtime is gone, which ends the worker and its runners.
    pub(super) fn gone(&self) -> bool {
        self.runtime.strong_count() == 0
    }

    /// Reports to `runtime`, Hide AI's answers going to `orders`.
    #[cfg(test)]
    pub(super) fn for_test(runtime: &Arc<Mutex<Runtime>>, orders: Sender<Order>) -> Self {
        Self {
            runtime: Arc::downgrade(runtime),
            notifier: ChangeNotifier::new(),
            orders,
        }
    }
}

pub(super) struct Handle {
    pub orders: Sender<Order>,
}

impl Drop for Handle {
    /// The worker holds a sender of its own for installs and Hide AI's
    /// answers, so the channel never closes by itself: the runtime's end is
    /// said.
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Shutdown);
    }
}

/// Starts the worker. It ends when every [`Handle`] is dropped.
pub(super) fn start(
    platform: Arc<dyn DeskPlatform>,
    runtime: Weak<Mutex<Runtime>>,
    notifier: ChangeNotifier,
) -> std::io::Result<Handle> {
    let (orders, received) = mpsc::channel();
    let worker = Worker {
        platform,
        reporter: Reporter {
            runtime,
            notifier,
            orders: orders.clone(),
        },
        orders: orders.clone(),
        stop: Arc::new(AtomicBool::new(false)),
        on: false,
        installing: Vec::new(),
        lists: None,
        open: Arc::new(Mutex::new(BTreeMap::new())),
        runners: Vec::new(),
        grants: Arc::new(AtomicU64::new(0)),
    };
    std::thread::Builder::new()
        .name("hide-core-desk".into())
        .spawn(move || worker.run(received))?;
    Ok(Handle { orders })
}

/// The agent each seat with an open session runs, by seat: the list reader
/// leaves those agents alone, since their sessions send their lists.
pub(super) type OpenSessions = Arc<Mutex<BTreeMap<usize, AdapterId>>>;

struct Worker {
    platform: Arc<dyn DeskPlatform>,
    reporter: Reporter,
    /// The worker's own sender, for installs and the list reader.
    orders: Sender<Order>,
    /// Raised when Desk is turned off or the worker ends, so every install
    /// under way stops; turning Desk on again starts a new one.
    stop: Arc<AtomicBool>,
    /// Whether Desk is on, as the last `Check` or `Off` said: an install a
    /// quick off and on stopped is started again only while it is.
    on: bool,
    installing: Vec<AdapterId>,
    /// The thread that reads each agent's commands ahead of the operator,
    /// one agent at a time, while Desk is on; dropping it stops it.
    lists: Option<super::lists::Reader>,
    open: OpenSessions,
    /// Each seat's runner, by seat, started on the seat's first order:
    /// at most [`DESK_THREADS_CAP_MAX`], ended and joined on `Off` and with
    /// the worker. A runner whose seat closed holds no process (its `End`
    /// ended it) and waits for the seat's next thread.
    runners: Vec<Option<seat::Runner>>,
    /// The number the next process start's identity takes
    /// (`hide:desk:<grant>`): only grows, never reused, in memory, since a
    /// hided start starts every process again (D-06).
    grants: Arc<AtomicU64>,
}

impl Worker {
    fn run(mut self, received: Receiver<Order>) {
        while let Ok(order) = received.recv() {
            if matches!(order, Order::Shutdown) || self.reporter.gone() {
                break;
            }
            self.handle(order);
        }
        self.stop.store(true, Ordering::SeqCst);
        self.lists = None;
        self.end_runners();
    }

    fn handle(&mut self, order: Order) {
        match order {
            Order::Check {
                marks,
                on,
                signed_out,
                retry,
            } => self.check(marks, on, signed_out, retry),
            Order::Lists {
                marks,
                on,
                signed_out,
            } => self.read_ahead(super::lists::Wanted::Catalog {
                marks,
                on,
                signed_out,
            }),
            Order::Install { adapter, asked } => self.install(adapter, asked),
            Order::Seat(seat, order) => self.seat(seat, order),
            Order::Verdict {
                thread,
                reply,
                read,
            } => self.report(Report::Verdict {
                thread,
                reply,
                read,
            }),
            Order::Off => {
                self.on = false;
                self.lists = None;
                self.stop.store(true, Ordering::SeqCst);
                self.stop = Arc::new(AtomicBool::new(false));
                self.end_runners();
            }
            Order::Shutdown => {}
            Order::Installed(adapter, result) => {
                self.installing.retain(|installing| *installing != adapter);
                if let Err(InstallError::Stopped) = result {
                    // Desk was turned off and maybe on again before this
                    // install ended: the agent is looked at again while on.
                    if self.on {
                        self.install(adapter, false);
                    }
                    return;
                }
                if let Err(error) = result {
                    crate::diagnostic!(json!({
                        "component": "desk",
                        "kind": "desk.install_failed",
                        "adapter": adapter.as_str(),
                        "error": format!("{error:?}"),
                    }));
                    self.report(Report::Availability(vec![install_state(adapter, &error)]));
                    return;
                }
                self.report(Report::Availability(vec![(
                    adapter,
                    DeskAgentState::Ready,
                    None,
                )]));
                self.read_ahead(super::lists::Wanted::Ready(adapter));
            }
            Order::ListRead { adapter, result } => self.list_read(adapter, result),
            Order::CommandsCheck(adapter) => {
                // Only a reader Desk started takes it: a `/` never starts one.
                if let Some(reader) = &self.lists {
                    reader.read(super::lists::Wanted::Check(adapter));
                }
            }
        }
    }

    /// Hands `order` to seat `seat`'s runner, starting it on the seat's
    /// first order. A runner that cannot start, or one that ended on its
    /// own, ends the turn a `Send` would have begun, as a process that did
    /// not start does; the seat's next `Send` starts a new runner.
    fn seat(&mut self, seat: usize, order: SeatOrder) {
        if seat >= usize::from(DESK_THREADS_CAP_MAX) {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.seat_unknown",
                "seat": seat,
            }));
            return;
        }
        if self.runners.len() <= seat {
            self.runners.resize_with(seat + 1, || None);
        }
        if self.runners[seat].is_none() {
            // An order for a seat with no process asks nothing of it.
            if !matches!(order, SeatOrder::Send(_) | SeatOrder::Open(_)) {
                return;
            }
            match seat::Runner::start(
                seat,
                Arc::clone(&self.platform),
                self.reporter.clone(),
                Arc::clone(&self.open),
                Arc::clone(&self.grants),
            ) {
                Ok(runner) => self.runners[seat] = Some(runner),
                Err(error) => {
                    self.runner_failed(seat, order, &error.to_string());
                    return;
                }
            }
        }
        let Some(runner) = &self.runners[seat] else {
            return;
        };
        if let Err(order) = runner.send(order) {
            self.runners[seat] = None;
            self.runner_failed(seat, *order, "the seat's runner ended");
        }
    }

    /// Seat `seat` has no runner to take `order`: a `Send`'s turn ends as
    /// one whose process did not start, and an `Open` as an open that
    /// failed.
    fn runner_failed(&self, seat: usize, order: SeatOrder, error: &str) {
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.seat_runner_failed",
            "seat": seat,
            "error": error,
        }));
        let (adapter, turn) = match order {
            SeatOrder::Send(send) => (send.adapter, send.tag),
            SeatOrder::Open(open) => (open.adapter, open.tag),
            _ => return,
        };
        self.report(Report::Seat(
            seat,
            SeatReport::OpenFailed {
                adapter,
                error: OpenError::Failed(format!("the seat did not start: {error}")),
                turn,
            },
        ));
    }

    /// Ends every runner: asks each first, then waits for each, so they end
    /// side by side and the slowest bounds the wait, not their sum.
    fn end_runners(&mut self) {
        for runner in self.runners.iter().flatten() {
            runner.stop();
        }
        self.runners.clear();
    }

    /// Hands the thread that reads the agents' commands what to read,
    /// starting it on the first; a thread that cannot start leaves each
    /// agent it would have read failed, with why in the log.
    fn read_ahead(&mut self, wanted: super::lists::Wanted) {
        if !self.on {
            return;
        }
        if self.lists.is_none() {
            let started = super::lists::Reader::start(
                self.platform.places(),
                self.orders.clone(),
                Arc::clone(&self.open),
            );
            match started {
                Ok(reader) => self.lists = Some(reader),
                Err(error) => {
                    crate::diagnostic!(json!({
                        "component": "desk",
                        "kind": "desk.lists_start_failed",
                        "error": error.to_string(),
                    }));
                    let agents = match wanted {
                        super::lists::Wanted::Look { on, ready, .. } => ready
                            .into_iter()
                            .filter(|agent| on.contains(agent))
                            .collect(),
                        super::lists::Wanted::Ready(agent) | super::lists::Wanted::Check(agent) => {
                            vec![agent]
                        }
                        // Which agents are in place is the reader's to know.
                        super::lists::Wanted::Catalog { .. } => Vec::new(),
                    };
                    for adapter in agents {
                        self.report(Report::Unread {
                            adapter,
                            why: crate::model::DeskCommandsUnread::Failed,
                        });
                    }
                    return;
                }
            }
        }
        if let Some(reader) = &self.lists {
            reader.read(wanted);
        }
    }

    /// A list read ahead reaches the core, with why when it brought none.
    fn list_read(
        &mut self,
        adapter: AdapterId,
        result: Result<
            (
                hide_desk::commands::Commands,
                crate::agent_commands::ReadMark,
            ),
            Unread,
        >,
    ) {
        let why = match result {
            Ok((commands, read)) => {
                self.report(Report::Commands {
                    adapter,
                    commands,
                    read: Some(read),
                });
                return;
            }
            Err(Unread::Stopped) => return,
            Err(Unread::SignIn) => crate::model::DeskCommandsUnread::SignIn,
            Err(Unread::NoList) => crate::model::DeskCommandsUnread::NoList,
            Err(Unread::Failed(detail)) => {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.commands_unread",
                    "adapter": adapter.as_str(),
                    "error": detail,
                }));
                crate::model::DeskCommandsUnread::Failed
            }
        };
        self.report(Report::Unread { adapter, why });
    }

    fn report(&self, report: Report) {
        self.reporter.report(report);
    }

    /// Looks at every agent and installs each adapter that is not in
    /// place, all at once (D-80): an agent is never left waiting for its
    /// adapter until it is chosen.
    fn check(
        &mut self,
        marks: crate::agent_commands::ReadMarks,
        on: Vec<AdapterId>,
        signed_out: Vec<AdapterId>,
        retry: bool,
    ) {
        self.on = true;
        let places = self.platform.places();
        let node = programs::find_cli("node");
        let node_state = match &node {
            None => Err(InstallError::NodeMissing),
            Some(node) => install::check_node(node),
        };
        let mut missing = Vec::new();
        let states: Vec<_> = AdapterId::all()
            .filter(|adapter| !self.installing.contains(adapter))
            .filter_map(|adapter| {
                match look(
                    adapter,
                    &node_state,
                    &|cli| programs::find_cli(cli).is_some(),
                    &|adapter| install::installed(&places.adapters, adapter).is_some(),
                ) {
                    Look::State(state, detail) => Some((adapter, state, detail)),
                    Look::Install => {
                        missing.push(adapter);
                        None
                    }
                }
            })
            .collect();
        let ready = states
            .iter()
            .filter(|(_, state, _)| *state == DeskAgentState::Ready)
            .map(|(adapter, _, _)| *adapter)
            .collect();
        self.report(Report::Availability(states));
        for adapter in missing {
            self.install(adapter, false);
        }
        // Every look replaces what the reader reads, so an agent switched
        // off since leaves it.
        self.read_ahead(super::lists::Wanted::Look {
            marks,
            on,
            ready,
            signed_out,
            retry,
        });
    }

    fn install(&mut self, adapter: AdapterId, asked: bool) {
        if self.installing.contains(&adapter) {
            return;
        }
        let (Some(node), Some(npm)) = (programs::find_cli("node"), programs::find_cli("npm"))
        else {
            let error = if programs::find_cli("node").is_none() {
                InstallError::NodeMissing
            } else {
                InstallError::NpmMissing
            };
            self.report(Report::Availability(vec![install_state(adapter, &error)]));
            return;
        };
        if let Err(error) = install::check_node(&node) {
            self.report(Report::Availability(vec![install_state(adapter, &error)]));
            return;
        }
        let root = self.platform.places().adapters;
        let orders = self.orders.clone();
        let stop = Arc::clone(&self.stop);
        let spawned = std::thread::Builder::new()
            .name("hide-core-desk-install".into())
            .spawn(move || {
                let result = install::install(&root, adapter, &npm, &stop).map(|_| ());
                let _ = orders.send(Order::Installed(adapter, result));
            });
        match spawned {
            Ok(_) => {
                self.installing.push(adapter);
                self.report(Report::Installing { adapter, asked });
            }
            Err(error) => {
                let error = InstallError::Failed(error.to_string());
                self.report(Report::Availability(vec![install_state(adapter, &error)]));
            }
        }
    }
}

/// How `adapter`'s process starts on this machine, with the agent's own
/// CLI it found: what Desk's process and a read of its commands
/// ([`super::lists`]) both start. `capability` is the reference the
/// process's `hide` presents; none for a process that is never prompted.
/// Refused, with why, when a piece its route needs is not in place.
pub(super) fn launch_for(
    adapter: AdapterId,
    places: &crate::desk::DeskPlaces,
    capability: Option<&std::path::Path>,
    profile: Option<&crate::launch::DeskRun>,
) -> Result<(adapter::Launch, Option<std::path::PathBuf>), OpenError> {
    let missing = |what: &str| OpenError::Failed(what.to_owned());
    let profile = profile.map(crate::launch::DeskRun::as_run);
    let package = match adapter.pin() {
        Some(_) => Some((
            install::installed(&places.adapters, adapter)
                .ok_or_else(|| missing("the agent's adapter is not installed"))?,
            programs::find_cli("node")
                .ok_or_else(|| missing("node is missing"))?
                .into_path(),
        )),
        None => None,
    };
    // A profile's own program in the CLI's place needs no CLI of the
    // agent's own (`adapter::ProgramSlot`).
    let replaced = profile.is_some_and(|profile| profile.program.is_some());
    // A profile that sets its own `PATH` searches it where the account's
    // would be searched, as a pane's start of it does (`hide agent exec`):
    // its agent's CLI is found there and the process runs with it, after
    // Desk's own folder (mission-132).
    let search = profile
        .and_then(|profile| {
            profile
                .env
                .iter()
                .find(|(name, _)| hide_desk::host::same_name("PATH".as_ref(), name.as_ref()))
                .map(|(_, value)| std::ffi::OsString::from(value))
        })
        .or_else(programs::account_path);
    let own_cli = if replaced {
        None
    } else {
        let cli = adapter.own_cli();
        Some(
            search
                .as_deref()
                .and_then(|search| programs::Program::find(search, cli))
                .ok_or_else(|| missing(&format!("{cli} is missing")))?
                .into_path(),
        )
    };
    // From the same login shell read as the search, kept until a startup
    // file changes, so a start asks no shell of its own.
    let account = programs::account_environment();
    let launch = adapter::launch(
        adapter,
        &Paths {
            package: package
                .as_ref()
                .map(|(package, node)| (package.as_path(), node.as_path())),
            own_cli: own_cli.as_deref(),
            hide_dir: &places.hide_dir,
            search: search.as_ref(),
            account: account.as_deref(),
            desk: &places.desk,
            capability,
            profile,
        },
    )?;
    Ok((launch, own_cli))
}

/// What looking at one agent found: its state, or an adapter to install.
#[derive(Debug, PartialEq)]
enum Look {
    State(DeskAgentState, Option<String>),
    Install,
}

/// Looks at `adapter` with the account's Node (`node`), whether a CLI is on
/// the account's `PATH` and whether an adapter is installed.
fn look(
    adapter: AdapterId,
    node: &Result<(), InstallError>,
    cli_found: &dyn Fn(&str) -> bool,
    installed: &dyn Fn(AdapterId) -> bool,
) -> Look {
    let cli = adapter.own_cli();
    if !cli_found(cli) {
        return Look::State(DeskAgentState::CliMissing, Some(cli.to_owned()));
    }
    if adapter.pin().is_none() || installed(adapter) {
        return Look::State(DeskAgentState::Ready, None);
    }
    match node {
        Err(error) => {
            let (_, state, detail) = install_state(adapter, error);
            Look::State(state, detail)
        }
        Ok(()) => Look::Install,
    }
}

fn install_state(
    adapter: AdapterId,
    error: &InstallError,
) -> (AdapterId, DeskAgentState, Option<String>) {
    match error {
        InstallError::NodeMissing => (adapter, DeskAgentState::NodeMissing, None),
        InstallError::NodeTooOld(version) => {
            (adapter, DeskAgentState::NodeMissing, Some(version.clone()))
        }
        InstallError::NpmMissing => (adapter, DeskAgentState::NodeMissing, Some("npm".into())),
        InstallError::Busy => (adapter, DeskAgentState::Preparing, None),
        InstallError::Failed(detail) => {
            (adapter, DeskAgentState::InstallFailed, Some(detail.clone()))
        }
        // Reported only while Desk is on, whose next look starts it again.
        InstallError::Stopped => (adapter, DeskAgentState::Preparing, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each seat's runner is a thread of its own: an end held in one seat
    /// holds no other seat's, an order for a seat past the cap or one that
    /// asks nothing of a seat with no runner starts none, and `Off` ends
    /// every runner with its process (D-06).
    #[test]
    fn one_held_seat_holds_no_other_and_off_ends_every_runner_with_its_process() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _received, tag) =
            seat::tests::a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let (orders, _) = mpsc::channel();
        let platform: Arc<dyn DeskPlatform> = Arc::new(seat::tests::NoCapability);
        let mut worker = Worker {
            platform: Arc::clone(&platform),
            reporter: Reporter::for_test(&runtime, orders.clone()),
            orders,
            stop: Arc::new(AtomicBool::new(false)),
            on: true,
            installing: Vec::new(),
            lists: None,
            open: Arc::new(Mutex::new(BTreeMap::new())),
            runners: Vec::new(),
            grants: Arc::new(AtomicU64::new(0)),
        };
        let (zero, zero_process, zero_open) =
            seat::tests::idle_runner(&runtime, root.path(), 0, tag, Arc::clone(&platform));
        let (one, one_process, _) =
            seat::tests::idle_runner(&runtime, root.path(), 1, tag, platform);
        worker.runners = vec![Some(zero), Some(one)];
        let runners = |worker: &Worker| worker.runners.iter().flatten().count();

        worker.seat(usize::from(DESK_THREADS_CAP_MAX), SeatOrder::Measure);
        worker.seat(2, SeatOrder::End);
        assert_eq!(runners(&worker), 2);

        // Seat 0's end waits on its seat; seat 1's goes on without it.
        let held = zero_open.lock().unwrap();
        worker.seat(0, SeatOrder::End);
        worker.seat(1, SeatOrder::End);
        let one = worker.runners[1].take().expect("seat 1's runner");
        let (joined, ended) = mpsc::channel();
        std::thread::spawn(move || {
            drop(one);
            let _ = joined.send(());
        });
        ended
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("seat 1's runner ended while seat 0's end waited");
        assert!(seat::tests::gone(one_process));
        assert!(!seat::tests::gone(zero_process));
        drop(held);

        worker.handle(Order::Off);
        assert_eq!(runners(&worker), 0);
        assert!(seat::tests::gone(zero_process));
    }

    fn looked(
        node: Result<(), InstallError>,
        missing_cli: &[&str],
        installed: &[AdapterId],
    ) -> Vec<(&'static str, Look)> {
        AdapterId::all()
            .map(|adapter| {
                (
                    adapter.as_str(),
                    look(
                        adapter,
                        &node,
                        &|cli| !missing_cli.contains(&cli),
                        &|adapter| installed.contains(&adapter),
                    ),
                )
            })
            .collect()
    }

    #[test]
    fn desk_turned_on_installs_every_adapter_not_in_place_at_once() {
        assert_eq!(
            looked(Ok(()), &[], &[]),
            [
                ("claude", Look::Install),
                ("codex", Look::Install),
                ("grok", Look::State(DeskAgentState::Ready, None)),
                ("pi", Look::Install),
                ("omp", Look::State(DeskAgentState::Ready, None)),
                ("agy", Look::State(DeskAgentState::Ready, None)),
            ]
        );
        // An installed adapter is ready without the network.
        assert_eq!(
            looked(Err(InstallError::NodeMissing), &[], &[AdapterId::CLAUDE])[0],
            ("claude", Look::State(DeskAgentState::Ready, None))
        );
    }

    #[test]
    fn an_agent_whose_own_cli_or_node_is_missing_says_which() {
        let looked = looked(Err(InstallError::NodeMissing), &["codex", "omp", "pi"], &[]);
        assert_eq!(
            looked[0],
            ("claude", Look::State(DeskAgentState::NodeMissing, None))
        );
        // A vendor's adapter runs the account's own CLI, as Codex's does `codex`.
        assert_eq!(
            looked[1],
            (
                "codex",
                Look::State(DeskAgentState::CliMissing, Some("codex".into()))
            )
        );
        assert_eq!(
            looked[3],
            (
                "pi",
                Look::State(DeskAgentState::CliMissing, Some("pi".into()))
            )
        );
        assert_eq!(
            looked[4],
            (
                "omp",
                Look::State(DeskAgentState::CliMissing, Some("omp".into()))
            )
        );
    }
}
