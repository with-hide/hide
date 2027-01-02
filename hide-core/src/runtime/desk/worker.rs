//! Hide Bot's worker (ADR 0066, Seats): the one thread that owns every
//! agent-wide piece of Desk (engineering practice: resident processes): the
//! look at each agent, its adapter's install, the reader of the agents'
//! commands, Hide AI's verdicts. Each seat's process is its runner's
//! ([`super::seat`]): the worker starts one runner per seat the runtime
//! opened (`seats.rs`), hands each
//! the orders for its seat and never waits on one, so a start, an end or a
//! measure in one seat holds no other (D-06). What either learns reaches
//! the runtime as a [`Report`] under a short lock. The worker ends every
//! runner, and through it every process, on `Off`. When the runtime is gone
//! hided ends: each runner then ends a process at rest and leaves one at work
//! in its room, for the hided that starts next (docs/adr/0073).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, Weak};

use hide_desk::AdapterId;
use hide_desk::adapter::{self, Paths};
use hide_desk::install::{self, InstallError};
use hide_desk::read_ahead::Unread;
use hide_desk::session::OpenError;
use hide_platform::programs;
use serde_json::json;

use super::super::Runtime;
use super::seat::{self, SeatOrder, SeatReport};
use crate::desk::DeskPlatform;
use crate::handle::ChangeNotifier;
use crate::model::DeskAgentState;
use crate::recover::Resident;

pub(super) enum Order {
    /// Look at every agent (its adapter, Node, its own CLI), and read the commands of each agent in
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
    Availability(Vec<(AdapterId, DeskAgentState, Option<String>)>),
    Installing {
        adapter: AdapterId,
        asked: bool,
    },
    /// The agent's commands, the whole list again: from a seat's session,
    /// or read ahead with what the read depended on (`read`).
    Commands {
        adapter: AdapterId,
        commands: hide_desk::commands::Commands,
        read: Option<crate::agent_commands::ReadMark>,
    },
    /// A read of the agent's commands ahead of the operator brought none;
    /// `detail` is why a read that failed did, which the catalog says of an
    /// agent a definition file adds (`Runtime::acp_test`).
    Unread {
        adapter: AdapterId,
        why: crate::model::DeskCommandsUnread,
        detail: Option<String>,
    },
    /// What the runner of seat `.0` learned of its process.
    Seat(usize, SeatReport),
}

/// How the worker and each runner reach the runtime: under its lock for one
/// report.
#[derive(Clone)]
pub(super) struct Reporter {
    runtime: Weak<Mutex<Runtime>>,
    notifier: ChangeNotifier,
}

impl Reporter {
    pub(super) fn handover(&self, thread: u64, tag: u64) -> Option<String> {
        super::summary::handover(&self.runtime, thread, tag)
    }

    pub(super) fn report(&self, report: Report) {
        let Some(runtime) = self.runtime.upgrade() else {
            return;
        };
        let changed = runtime
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .desk_report(report);
        drop(runtime);
        if changed {
            self.notifier.notify();
        }
    }

    /// Whether the runtime is gone, which ends the worker and its runners.
    pub(super) fn gone(&self) -> bool {
        self.runtime.strong_count() == 0
    }

    /// Reports to `runtime`.
    #[cfg(test)]
    pub(super) fn for_test(runtime: &Arc<Mutex<Runtime>>) -> Self {
        Self {
            runtime: Arc::downgrade(runtime),
            notifier: ChangeNotifier::new(),
        }
    }
}

pub(super) struct Handle {
    pub orders: Sender<Order>,
    /// Closed once the worker and its runners have ended.
    pub ended: Option<Receiver<()>>,
}

impl Drop for Handle {
    /// The worker holds a sender of its own for installs, so the channel
    /// never closes by itself: the runtime's end is said.
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Shutdown);
    }
}

/// What an earlier hided left, as this one's start found it.
pub(super) struct Left {
    /// The highest grant one of its agents acts under.
    pub grant: u64,
    /// The rooms taken over: every other one is ended. None while it is not
    /// known whose turns go on, which ends no room.
    pub taken: Option<Vec<String>>,
}

/// Starts the worker. It ends when every [`Handle`] is dropped.
pub(super) fn start(
    platform: Arc<dyn DeskPlatform>,
    runtime: Weak<Mutex<Runtime>>,
    notifier: ChangeNotifier,
    tags: Arc<AtomicU64>,
    mut left: Left,
) -> std::io::Result<Handle> {
    let (orders, received) = mpsc::channel();
    let (running, ended) = mpsc::channel::<()>();
    let mut worker = Worker {
        ended: false,
        platform,
        reporter: Reporter { runtime, notifier },
        orders: orders.clone(),
        stop: Arc::new(AtomicBool::new(false)),
        on: false,
        installing: Vec::new(),
        lists: None,
        open: Arc::new(Mutex::new(BTreeMap::new())),
        runners: Vec::new(),
        grants: Arc::new(AtomicU64::new(left.grant)),
        tags,
    };
    Resident::spawn("hide-core-desk", move || {
        let _running = &running;
        // Once: a run after a panic would end the rooms started since.
        if let Some(taken) = left.taken.take() {
            worker.end_left(&taken);
        }
        worker.run(&received);
    })?;
    Ok(Handle {
        orders,
        ended: Some(ended),
    })
}

/// The agent each seat with an open session runs, by seat: the list reader
/// leaves those agents alone, since their sessions send their lists.
pub(super) type OpenSessions = Arc<Mutex<BTreeMap<usize, AdapterId>>>;

struct Worker {
    /// Its last order came: a run after a panic takes no other.
    ended: bool,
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
    /// one per seat the runtime opened, ended and joined on `Off` and with
    /// the worker. A runner whose seat closed holds no process (its `End`
    /// ended it) and waits for the seat's next thread.
    runners: Vec<Option<seat::Runner>>,
    /// The number the next process start's identity takes
    /// (`hide:desk:<grant>`): only grows, never reused while a process acts
    /// under one, so it starts past those of the rooms an earlier hided left
    /// (D-06).
    grants: Arc<AtomicU64>,
    /// Desk's turn tags, shared with the runtime, which each runner takes
    /// one of for a turn its agent starts on its own.
    tags: Arc<AtomicU64>,
}

impl Worker {
    fn run(&mut self, received: &Receiver<Order>) {
        while !self.ended
            && let Ok(order) = received.recv()
        {
            if matches!(order, Order::Shutdown) || self.reporter.gone() {
                self.ended = true;
            } else {
                self.handle(order);
            }
        }
        self.stop.store(true, Ordering::SeqCst);
        self.lists = None;
        // hided ends, or another run of the worker takes no order.
        for runner in self.runners.iter().flatten() {
            runner.leave();
        }
        self.runners.clear();
    }

    /// Ends every room an earlier hided left that is not among `taken`: its
    /// bot rests, its thread is gone, or it is over. They are found before
    /// anything starts here, and ended on a thread of their own, since a
    /// process that does not end at once holds up no other thread's start; the
    /// next start of the same thread's waits for its own.
    fn end_left(&self, taken: &[String]) {
        let left = self.platform.house().and_then(|house| {
            let found = house.rooms.find()?;
            Ok((house.rooms, found))
        });
        let started = left.and_then(|(rooms, mut found)| {
            found.retain(|found| !taken.contains(&found.record.room));
            if found.is_empty() {
                return Ok(());
            }
            std::thread::Builder::new()
                .name("hide-core-desk-rooms".into())
                .spawn(move || {
                    for found in found {
                        if let Err(error) = rooms.end(&found.record.room) {
                            crate::diagnostic!(json!({
                                "component": "desk",
                                "kind": "desk.end_unconfirmed",
                                "room": found.record.room,
                                "error": error,
                            }));
                        }
                    }
                })
                .map(|_| ())
                .map_err(|error| error.to_string())
        });
        if let Err(error) = started {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.rooms_unended",
                "error": error,
            }));
        }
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
        if self.runners.len() <= seat {
            self.runners.resize_with(seat + 1, || None);
        }
        if self.runners[seat].is_none() {
            // An order for a seat with no process asks nothing of it.
            if !matches!(
                order,
                SeatOrder::Send(_) | SeatOrder::Open(_) | SeatOrder::TakeOver(_)
            ) {
                return;
            }
            match seat::Runner::start(
                seat,
                Arc::clone(&self.platform),
                self.reporter.clone(),
                Arc::clone(&self.open),
                Arc::clone(&self.grants),
                Arc::clone(&self.tags),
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
    /// one whose process did not start, an `Open` as an open that failed, and
    /// a process taken over ends as one that was lost.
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
            SeatOrder::TakeOver(over) => {
                if let Ok(house) = self.platform.house() {
                    let _ = house.rooms.end(&over.taken.joined.record.room);
                }
                let grant = over.taken.note.grant;
                let heard = super::take_over::Heard::Lost { got: true };
                self.report(Report::Seat(seat, SeatReport::Before { grant, heard }));
                return;
            }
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
                Arc::clone(&self.platform),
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
                            detail: Some(format!("the reader did not start: {error}")),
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
        let (why, detail) = match result {
            Ok((commands, read)) => {
                self.report(Report::Commands {
                    adapter,
                    commands,
                    read: Some(read),
                });
                return;
            }
            Err(Unread::Stopped) => return,
            Err(Unread::SignIn) => (crate::model::DeskCommandsUnread::SignIn, None),
            Err(Unread::NoList) => (crate::model::DeskCommandsUnread::NoList, None),
            Err(Unread::Failed(detail)) => {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.commands_unread",
                    "adapter": adapter.as_str(),
                    "error": detail,
                }));
                (crate::model::DeskCommandsUnread::Failed, Some(detail))
            }
        };
        self.report(Report::Unread {
            adapter,
            why,
            detail,
        });
    }

    fn report(&self, report: Report) {
        self.reporter.report(report);
    }

    /// Looks at every agent, and removes the installs other builds left
    /// unused. It installs nothing: a turn that waits for an adapter not in
    /// place fetches it (`desk_dispatch`).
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
        let states: Vec<_> = AdapterId::all()
            .filter(|adapter| !self.installing.contains(adapter))
            .map(|adapter| {
                let (state, detail) = look(
                    adapter,
                    &node_state,
                    &|cli| programs::find_cli(cli).is_some(),
                    &|adapter| install::installed(&places.adapters, adapter).is_some(),
                );
                (adapter, state, detail)
            })
            .collect();
        let ready = states
            .iter()
            .filter(|(_, state, _)| *state == DeskAgentState::Ready)
            .map(|(adapter, _, _)| *adapter)
            .collect();
        self.report(Report::Availability(states));
        self.sweep(&places.adapters);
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

    /// Off this thread, which starts turns: an install is thousands of files.
    fn sweep(&self, root: &std::path::Path) {
        let now = std::time::SystemTime::now();
        let unused: Vec<_> = AdapterId::all()
            .flat_map(|adapter| install::unused(root, adapter, now))
            .collect();
        if unused.is_empty() {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("hide-core-desk-sweep".into())
            .spawn(move || unused.iter().for_each(|dir| install::remove(dir)));
        if let Err(error) = spawned {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.sweep_failed",
                "error": error.to_string(),
            }));
        }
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
    // A kind Hide does not talk to names no CLI, and `adapter::launch`
    // refuses it by name.
    let own_cli = match adapter.own_cli() {
        Some(cli) if !replaced => Some(
            search
                .as_deref()
                .and_then(|search| programs::Program::find(search, &cli))
                .ok_or_else(|| missing(&format!("{cli} is missing")))?
                .into_path(),
        ),
        _ => None,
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

/// Looks at `adapter` with the account's Node (`node`), whether a CLI is on
/// the account's `PATH` and whether an adapter is installed: its state and
/// why. An adapter not in place is fetched by the first message to its
/// agent, never by the look (PRD external-connections B44).
fn look(
    adapter: AdapterId,
    node: &Result<(), InstallError>,
    cli_found: &dyn Fn(&str) -> bool,
    installed: &dyn Fn(AdapterId) -> bool,
) -> (DeskAgentState, Option<String>) {
    // Only an agent Desk talks to is looked at; any other is not on.
    let Some(cli) = adapter.own_cli() else {
        return (DeskAgentState::Off, None);
    };
    if !cli_found(&cli) {
        return (DeskAgentState::CliMissing, Some(cli.into_owned()));
    }
    if adapter.pin().is_none() || installed(adapter) {
        return (DeskAgentState::Ready, None);
    }
    match node {
        Err(error) => {
            let (_, state, detail) = install_state(adapter, error);
            (state, detail)
        }
        Ok(()) => (DeskAgentState::NotFetched, None),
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
        // A lock held by another process ends this attempt. This worker
        // receives no completion from it, so let the operator retry.
        InstallError::Busy => (adapter, DeskAgentState::InstallFailed, None),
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

    #[test]
    fn another_installers_lock_leaves_the_adapter_retryable() {
        let (_, state, _) = install_state(AdapterId::CLAUDE, &InstallError::Busy);
        assert_eq!(state, DeskAgentState::InstallFailed);
    }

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
            ended: false,
            platform: Arc::clone(&platform),
            reporter: Reporter::for_test(&runtime),
            orders,
            stop: Arc::new(AtomicBool::new(false)),
            on: true,
            installing: Vec::new(),
            lists: None,
            open: Arc::new(Mutex::new(BTreeMap::new())),
            runners: Vec::new(),
            grants: Arc::new(AtomicU64::new(0)),
            tags: Arc::new(AtomicU64::new(0)),
        };
        let (zero, zero_process, zero_open) =
            seat::tests::idle_runner(&runtime, 0, tag, Arc::clone(&platform));
        let (one, one_process, _) = seat::tests::idle_runner(&runtime, 1, tag, platform);
        worker.runners = vec![Some(zero), Some(one)];
        let runners = |worker: &Worker| worker.runners.iter().flatten().count();

        worker.seat(8, SeatOrder::Measure);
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
        assert!(one_process.ended());
        assert!(!zero_process.ended());
        drop(held);

        worker.handle(Order::Off);
        assert_eq!(runners(&worker), 0);
        assert!(zero_process.ended());
    }

    fn looked(
        node: Result<(), InstallError>,
        missing_cli: &[&str],
        installed: &[AdapterId],
    ) -> Vec<(&'static str, (DeskAgentState, Option<String>))> {
        AdapterId::all()
            .filter_map(|adapter| {
                // Every built-in agent but Echo, by its kind.
                let name = [
                    "claude", "codex", "grok", "pi", "omp", "agy", "hermes", "opencode",
                ]
                .into_iter()
                .find(|name| *name == adapter.as_str())?;
                Some((
                    name,
                    look(
                        adapter,
                        &node,
                        &|cli| !missing_cli.contains(&cli),
                        &|adapter| installed.contains(&adapter),
                    ),
                ))
            })
            .collect()
    }

    /// PRD external-connections B44: switching Hide Bot on fetches nothing;
    /// an adapter not in place waits for its agent's first message.
    #[test]
    fn hide_bot_on_fetches_no_adapter_and_names_each_one_its_first_message_fetches() {
        let fetched = || (DeskAgentState::NotFetched, None);
        assert_eq!(
            looked(Ok(()), &[], &[]),
            [
                ("claude", fetched()),
                ("codex", fetched()),
                ("agy", (DeskAgentState::Ready, None)),
                ("grok", (DeskAgentState::Ready, None)),
                ("pi", fetched()),
                ("omp", (DeskAgentState::Ready, None)),
                // An agent a definition file adds runs its own program:
                // nothing is fetched for it.
                ("hermes", (DeskAgentState::Ready, None)),
                ("opencode", (DeskAgentState::Ready, None)),
            ]
        );
        // An installed adapter is ready without the network.
        assert_eq!(
            looked(Err(InstallError::NodeMissing), &[], &[AdapterId::CLAUDE])[0],
            ("claude", (DeskAgentState::Ready, None))
        );
    }

    #[test]
    fn an_agent_whose_own_cli_or_node_is_missing_says_which() {
        let looked = looked(Err(InstallError::NodeMissing), &["codex", "omp", "pi"], &[]);
        assert_eq!(looked[0], ("claude", (DeskAgentState::NodeMissing, None)));
        // A vendor's adapter runs the account's own CLI, as Codex's does `codex`.
        assert_eq!(
            looked[1],
            ("codex", (DeskAgentState::CliMissing, Some("codex".into())))
        );
        assert_eq!(
            looked[4],
            ("pi", (DeskAgentState::CliMissing, Some("pi".into())))
        );
        assert_eq!(
            looked[5],
            ("omp", (DeskAgentState::CliMissing, Some("omp".into())))
        );
        // The program an added agent's `[acp] run` starts with.
        let added = self::looked(Ok(()), &["hermes"], &[]);
        assert_eq!(
            added[6],
            (
                "hermes",
                (DeskAgentState::CliMissing, Some("hermes".into()))
            )
        );
    }
}
