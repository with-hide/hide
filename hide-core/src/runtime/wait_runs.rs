//! The runs of the waits on a command line (`WaitTarget::Run`, mission-151):
//! which run is due, on which machine, in which folder, and what its answer
//! does to its wait. Nothing here runs a command or waits on a node: under
//! the lock the wait clock (`sync_wait_runs`, every ten seconds and on every
//! save of the book) keeps one state per open run wait, each machine's
//! session-sync coordinator takes the runs due on its machine
//! (`take_wait_runs`, every quarter second) and asks its node on workers
//! (`crate::wait_runner`), and each answer comes back as an event judged
//! here (`ingest_wait_run`).
//!
//! The bounds: one run in flight per wait, at most
//! [`hide_node_link::run::RUN_LANE`] per machine (a due run past it waits
//! for a slot, the one due longest first), at most `MACHINE_WAIT_LIMIT` run
//! waits in all. A run its wait lets go of (cancelled, ended, replanned,
//! dropped), and a run whose call ended with no answer whose effect is known
//! (the link failed, the call timed out, past its timeout and
//! [`RUN_ANSWER_GRACE_MS`] at the latest), is asked to stop on its node
//! (`Call::RunStop`) and keeps its machine's slot, and its wait's next run,
//! until it is settled: by its own call's answer from the node, or, once
//! that call ended without one, by the node's answer that it is neither
//! going nor able to start (asked again every [`STOP_RETRY_MS`] until
//! then). Time alone never frees a slot, since a run can still wait in the
//! node's queue. A due run
//! is checked against its wait before it starts. Each run's name on its
//! node carries the moment this core first started one, so no name of an
//! earlier core's run comes back. The states are memory only: a restart
//! starts every wait's first run at once and forgets its last result, and
//! an answer for a run whose wait ended, or that a restart forgot, is
//! dropped.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use super::Runtime;
use crate::waits::{RunAsk, RunResult, RunSeen, WaitOutcome, WaitTarget};

/// How long past a run's timeout the core waits for its answer before it
/// takes the run as not run: the node's own end of a timed-out run takes
/// seconds, so a run with no answer by then lost it (a device link that
/// closed, a coordinator that ended), and its wait goes on.
pub(crate) const RUN_ANSWER_GRACE_MS: u64 = 60_000;

/// How long a run being stopped waits before its stop is asked again, when
/// the node did not answer the last ask (a link down, a node busy).
pub(crate) const STOP_RETRY_MS: u64 = 30_000;

/// What waits on a run: an agent's wait by id, or a waiting node.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum RunOwner {
    Agent(String),
    Node { mission: String, node: String },
}

impl RunOwner {
    /// The owner as the node's log names it: `wait-3`, `mission-1/check`.
    fn subject(&self) -> String {
        match self {
            Self::Agent(id) => id.clone(),
            Self::Node { mission, node } => format!("{mission}/{node}"),
        }
    }
}

/// One run a coordinator starts on its machine's node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RunJob {
    pub(crate) owner: RunOwner,
    pub(crate) token: u64,
    pub(crate) line: String,
    pub(crate) folder: String,
    pub(crate) timeout_ms: u64,
    pub(crate) subject: String,
    /// The run's name on its node (`Call::RunLine`'s `run`), which a stop
    /// names.
    pub(crate) run: String,
}

/// What a coordinator does for its machine now: the runs it starts, and the
/// runs (by token and name) to stop, which it asks the node to stop and
/// whose answers it hands back (`Runtime::ingest_wait_run_stop`).
#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct RunWork {
    pub(crate) start: Vec<RunJob>,
    pub(crate) stop: Vec<(u64, String)>,
}

/// What a run's call came back with: an end the node settled (it exited,
/// timed out, could not start, or the node refused it unrun), or nothing
/// whose effect is known (the link failed, the call timed out), when the run
/// may still be going or waiting on the node.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RunAnswer {
    Settled(RunResult),
    Unknown,
}

impl From<RunResult> for RunAnswer {
    fn from(result: RunResult) -> Self {
        Self::Settled(result)
    }
}

/// A run in flight: its token, when it started, its name on the node, and
/// when its call has ended at the latest (its timeout and
/// [`RUN_ANSWER_GRACE_MS`]).
#[derive(Clone, Debug)]
struct InFlight {
    token: u64,
    started: u64,
    run: String,
    call_until: u64,
}

/// A run to stop: its wait let go of it, or its call ended with no known
/// end. It holds its machine's slot, and its owner's next run, until it is
/// settled.
#[derive(Clone, Debug)]
struct Stopping {
    owner: RunOwner,
    machine: String,
    run: String,
    call_until: u64,
    /// Whether its call ended with no known end.
    call_ended: bool,
    /// When its stop is asked (again).
    retry_at: u64,
}

impl Stopping {
    /// Whether its own call can no longer answer it.
    fn call_over(&self, now: u64) -> bool {
        self.call_ended || now >= self.call_until
    }
}

#[derive(Clone, Debug)]
struct RunState {
    machine: String,
    folder: String,
    ask: RunAsk,
    /// When the next run is due: at once for a new wait, `every` after the
    /// last run ended otherwise.
    next_at: u64,
    /// The run in flight.
    in_flight: Option<InFlight>,
    last: Option<RunSeen>,
}

/// Every open run wait's state (memory only).
#[derive(Debug, Default)]
pub(crate) struct WaitRuns {
    states: BTreeMap<RunOwner, RunState>,
    /// The runs to stop, by token.
    stopping: BTreeMap<u64, Stopping>,
    next_token: u64,
    /// When this core first started a run, in every run's name.
    epoch: u64,
    /// Counts each change of a waiting node's last result, which the
    /// missions' views are made from.
    pub(super) nodes_revision: u64,
}

impl WaitRuns {
    /// The last run of `owner`'s wait, while it has one.
    pub(crate) fn last(&self, owner: &RunOwner) -> Option<RunSeen> {
        self.states.get(owner)?.last
    }

    /// The runs going on `machine`: in flight, and let go of but not yet
    /// ended.
    fn in_flight_on(&self, machine: &str) -> usize {
        self.states
            .values()
            .filter(|state| state.machine == machine && state.in_flight.is_some())
            .count()
            + self
                .stopping
                .values()
                .filter(|stopping| stopping.machine == machine)
                .count()
    }

    /// Lets go of `owner`'s wait's state: a run it has in flight is to be
    /// stopped, and keeps its slot until it is settled.
    fn let_go(&mut self, owner: &RunOwner) {
        let Some(state) = self.states.remove(owner) else {
            return;
        };
        if let Some(flight) = state.in_flight {
            self.stop(owner, state.machine, flight, false);
        }
    }

    /// Puts run `flight` of `owner` on `machine` among the runs to stop;
    /// `call_ended` when its call already ended with no known end.
    fn stop(&mut self, owner: &RunOwner, machine: String, flight: InFlight, call_ended: bool) {
        crate::diagnostic!(json!({
            "component": "waits", "kind": "wait.run_let_go",
            "subject": owner.subject(), "run": flight.run,
        }));
        self.stopping.insert(
            flight.token,
            Stopping {
                owner: owner.clone(),
                machine,
                run: flight.run,
                call_until: flight.call_until,
                call_ended,
                retry_at: 0,
            },
        );
    }

    /// Whether a run of `owner` is still to stop: its next waits for it.
    fn stopping_of(&self, owner: &RunOwner) -> bool {
        self.stopping
            .values()
            .any(|stopping| stopping.owner == *owner)
    }
}

/// One open run wait as the book and the store hold it now.
struct Open {
    owner: RunOwner,
    machine: String,
    folder: String,
    ask: RunAsk,
}

impl Runtime {
    /// Whether any run wait is open: an agent's, or a waiting node of an
    /// open mission still judged.
    pub(super) fn has_run_waits(&self) -> bool {
        self.snapshot
            .ui_state
            .waits
            .open()
            .any(|wait| matches!(wait.target, WaitTarget::Run(_)))
            || self.missions.book.missions.iter().any(|mission| {
                mission.status.open()
                    && mission.nodes().any(|node| {
                        matches!(node.plan.wait_target, Some(WaitTarget::Run(_)))
                            && super::mission_outside::judged(node)
                    })
            })
    }

    /// Keeps one state per open run wait (under the lock, on the wait clock
    /// and on every save of the book): a new wait's first run is due at
    /// once, a wait that ended lets go of its state (its run going is
    /// stopped and its answer dropped), and a run with no answer past its
    /// timeout and [`RUN_ANSWER_GRACE_MS`] shows as not run and is stopped,
    /// its wait's next run waiting for that. A waiting node on a run
    /// starts waiting once its own dependencies are met, since a run now
    /// says nothing of the moment the nodes after it start. Changes the book
    /// in place and saves nothing; whether the book moved.
    pub(super) fn sync_wait_runs(&mut self, now: u64) -> bool {
        let runs = &self.missions.wait_runs;
        if runs.states.is_empty() && runs.stopping.is_empty() && !self.has_run_waits() {
            return false;
        }
        let mut open = Vec::new();
        let mut starts = Vec::new();
        for mission in &self.missions.book.missions {
            if !mission.status.open() {
                continue;
            }
            let mut lines = None;
            for (at, node) in mission.nodes().enumerate() {
                let Some(WaitTarget::Run(ask)) = &node.plan.wait_target else {
                    continue;
                };
                if !super::mission_outside::judged(node) {
                    continue;
                }
                if node.status == crate::missions::NodeStatus::Planned {
                    let lines = lines.get_or_insert_with(|| self.lines_now(mission));
                    if node
                        .plan
                        .depends_on
                        .iter()
                        .any(|key| mission.dependency_met(key, lines).is_none())
                    {
                        continue;
                    }
                    starts.push((mission.id.clone(), at));
                }
                open.push(Open {
                    owner: RunOwner::Node {
                        mission: mission.id.clone(),
                        node: node.key.clone(),
                    },
                    machine: mission.device_id.clone(),
                    folder: mission.checkout_path.clone(),
                    ask: ask.clone(),
                });
            }
        }
        for wait in self.snapshot.ui_state.waits.open() {
            if let (WaitTarget::Run(ask), Some(folder)) = (&wait.target, &wait.folder) {
                open.push(Open {
                    owner: RunOwner::Agent(wait.id.clone()),
                    machine: wait.device.clone(),
                    folder: folder.clone(),
                    ask: ask.clone(),
                });
            }
        }
        let mut book_moved = false;
        for (id, at) in starts {
            let Some(mission) = self.missions.book.get_mut(&id) else {
                continue;
            };
            let (events, changed) =
                super::mission_outside::settle_wait_node(mission, at, None, now);
            if changed {
                // Staged only: this runs inside the book's save.
                self.stage_mission_events(&id, events);
                book_moved = true;
            }
        }
        let runs = &mut self.missions.wait_runs;
        let still: BTreeSet<&RunOwner> = open.iter().map(|open| &open.owner).collect();
        let gone: Vec<RunOwner> = runs
            .states
            .keys()
            .filter(|owner| !still.contains(owner))
            .cloned()
            .collect();
        let mut node_moved = !gone.is_empty();
        for owner in &gone {
            runs.let_go(owner);
        }
        for open in open {
            let state = runs.states.get(&open.owner);
            if state.is_some_and(|state| {
                state.ask == open.ask
                    && state.machine == open.machine
                    && state.folder == open.folder
            }) {
                continue;
            }
            // A new wait, or a node replanned to another command: its first
            // run is due now, and a run of the old command is stopped.
            node_moved |= matches!(open.owner, RunOwner::Node { .. });
            runs.let_go(&open.owner);
            runs.states.insert(
                open.owner,
                RunState {
                    machine: open.machine,
                    folder: open.folder,
                    ask: open.ask,
                    next_at: now,
                    in_flight: None,
                    last: None,
                },
            );
        }
        if node_moved {
            runs.nodes_revision = runs.nodes_revision.wrapping_add(1);
        }
        // A run with no answer past its timeout and the grace shows as not
        // run, and is stopped: its wait's next run waits until the node
        // says it is not going, since it may still wait in the node's queue.
        let lost: Vec<(RunOwner, u64)> = runs
            .states
            .iter()
            .filter_map(|(owner, state)| {
                let flight = state.in_flight.as_ref()?;
                (flight.call_until <= now).then(|| (owner.clone(), flight.token))
            })
            .collect();
        for (owner, token) in lost {
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.run_unanswered",
                "subject": owner.subject(),
            }));
            self.ingest_wait_run(&owner, token, RunAnswer::Unknown, now);
        }
        book_moved
    }

    /// What machine `device`'s coordinator (`None` for this core's own)
    /// does now. It asks the node to stop each run let go of there, once;
    /// and it starts the runs due there, marked in flight, oldest due first,
    /// as many as the machine has free slots of
    /// [`hide_node_link::run::RUN_LANE`] (a run being stopped holds one); a
    /// due run past them waits for the next free one. A due run whose wait
    /// is no longer open as it was (cancelled, ended, replanned, between two
    /// passes of the wait clock) is let go of, not started.
    pub(crate) fn take_wait_runs(&mut self, device: Option<&str>, now: u64) -> RunWork {
        let runs = &self.missions.wait_runs;
        if runs.states.is_empty() && runs.stopping.is_empty() {
            return RunWork::default();
        }
        let machine = device.unwrap_or(self.node.as_str()).to_owned();
        let due: Vec<(u64, RunOwner)> = runs
            .states
            .iter()
            .filter(|(owner, state)| {
                state.machine == machine
                    && state.in_flight.is_none()
                    && state.next_at <= now
                    && !runs.stopping_of(owner)
                    && self.run_wait_open(owner, &state.ask)
            })
            .map(|(owner, state)| (state.next_at, owner.clone()))
            .collect();
        let closed: Vec<RunOwner> = runs
            .states
            .iter()
            .filter(|(owner, state)| {
                state.machine == machine
                    && state.in_flight.is_none()
                    && state.next_at <= now
                    && !self.run_wait_open(owner, &state.ask)
            })
            .map(|(owner, _)| owner.clone())
            .collect();
        let runs = &mut self.missions.wait_runs;
        for owner in &closed {
            runs.let_go(owner);
        }
        let mut work = RunWork::default();
        for (token, stopping) in &mut runs.stopping {
            if stopping.machine == machine && stopping.retry_at <= now {
                stopping.retry_at = now.saturating_add(STOP_RETRY_MS);
                work.stop.push((*token, stopping.run.clone()));
            }
        }
        if runs.epoch == 0 {
            runs.epoch = now;
        }
        let free = hide_node_link::run::RUN_LANE.saturating_sub(runs.in_flight_on(&machine));
        let mut due = due;
        due.sort();
        for (due_at, owner) in due.into_iter().take(free) {
            runs.next_token += 1;
            let token = runs.next_token;
            let Some(state) = runs.states.get_mut(&owner) else {
                continue;
            };
            let subject = owner.subject();
            let run = format!("{subject}#{}.{token}", runs.epoch);
            state.in_flight = Some(InFlight {
                token,
                started: now,
                run: run.clone(),
                call_until: now
                    .saturating_add(u64::from(state.ask.timeout_secs) * 1000)
                    .saturating_add(RUN_ANSWER_GRACE_MS),
            });
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.run_started",
                "subject": subject, "machine": machine,
                "waited_ms": now.saturating_sub(due_at),
            }));
            work.start.push(RunJob {
                subject,
                owner,
                token,
                line: state.ask.command.clone(),
                folder: state.folder.clone(),
                timeout_ms: u64::from(state.ask.timeout_secs) * 1000,
                run,
            });
        }
        work
    }

    /// Whether `owner`'s wait is still open on `ask`: an agent's open wait
    /// on it, or a waiting node of an open mission still judged on it.
    fn run_wait_open(&self, owner: &RunOwner, ask: &RunAsk) -> bool {
        let on = |target: Option<&WaitTarget>| matches!(target, Some(WaitTarget::Run(held)) if held == ask);
        match owner {
            RunOwner::Agent(id) => self
                .snapshot
                .ui_state
                .waits
                .open()
                .any(|wait| wait.id == *id && on(Some(&wait.target))),
            RunOwner::Node { mission, node } => {
                self.missions.book.get(mission).is_some_and(|mission| {
                    mission.status.open()
                        && mission.nodes().any(|held| {
                            held.key == *node
                                && on(held.plan.wait_target.as_ref())
                                && super::mission_outside::judged(held)
                        })
                })
            }
        }
    }

    /// Lets go of `owner`'s run wait at once, as it is cancelled or ended:
    /// no run of it starts again, and one in flight is stopped.
    pub(super) fn forget_wait_run(&mut self, owner: &RunOwner) {
        self.missions.wait_runs.let_go(owner);
    }

    /// Judges the answer of run `token` of `owner`'s wait: an exit with code
    /// 0 meets the wait (its notice for an agent, done and the Conductor's
    /// wake for a node); any other end keeps it waiting, shows the result,
    /// and makes the next run due `every` from now. An answer for a run its
    /// wait no longer holds (ended, cancelled, replanned, forgotten by a
    /// restart) is dropped. Whether anything a screen shows moved.
    pub(crate) fn ingest_wait_run(
        &mut self,
        owner: &RunOwner,
        token: u64,
        answer: impl Into<RunAnswer>,
        now: u64,
    ) -> bool {
        let answer = answer.into();
        let Some(state) = self
            .missions
            .wait_runs
            .states
            .get_mut(owner)
            .filter(|state| state.in_flight.as_ref().map(|flight| flight.token) == Some(token))
        else {
            // A run to stop: its own settled answer frees its slot; a call
            // that ended with no known end leaves it to its stop's answer.
            let runs = &mut self.missions.wait_runs;
            if let Some(stopping) = runs.stopping.get_mut(&token) {
                match answer {
                    RunAnswer::Settled(_) => {
                        crate::diagnostic!(json!({
                            "component": "waits", "kind": "wait.run_stopped",
                            "subject": owner.subject(), "run": stopping.run,
                        }));
                        runs.stopping.remove(&token);
                    }
                    RunAnswer::Unknown => {
                        stopping.call_ended = true;
                        stopping.retry_at = 0;
                    }
                }
                return false;
            }
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.run_answer_dropped",
                "subject": owner.subject(),
            }));
            return false;
        };
        let result = match answer {
            RunAnswer::Settled(result) => {
                state.in_flight = None;
                result
            }
            // Shown as not run, and stopped: it may still be going or waiting
            // on the node, so it keeps its slot and its wait's next run.
            RunAnswer::Unknown => {
                if let Some(flight) = state.in_flight.take() {
                    let machine = state.machine.clone();
                    state.last = Some(RunSeen {
                        at_unix_ms: now,
                        result: RunResult::NotRun,
                    });
                    state.next_at = now.saturating_add(u64::from(state.ask.every_secs) * 1000);
                    self.missions.wait_runs.stop(owner, machine, flight, true);
                }
                match owner {
                    RunOwner::Agent(_) => self.wait_rows_moved(),
                    RunOwner::Node { .. } => {
                        let runs = &mut self.missions.wait_runs;
                        runs.nodes_revision = runs.nodes_revision.wrapping_add(1);
                    }
                }
                return true;
            }
        };
        state.last = Some(RunSeen {
            at_unix_ms: now,
            result,
        });
        state.next_at = now.saturating_add(u64::from(state.ask.every_secs) * 1000);
        crate::diagnostic!(json!({
            "component": "waits", "kind": "wait.run_ended",
            "subject": owner.subject(), "ended": result.key(),
            "code": match result { RunResult::Exited { code } => code, _ => None },
        }));
        if result.met() {
            self.missions.wait_runs.states.remove(owner);
        }
        match owner {
            RunOwner::Agent(id) => {
                if result.met() {
                    self.end_agent_wait(id, WaitOutcome::RunSucceeded, now);
                } else {
                    self.wait_rows_moved();
                }
                true
            }
            RunOwner::Node { mission, node } => {
                let runs = &mut self.missions.wait_runs;
                runs.nodes_revision = runs.nodes_revision.wrapping_add(1);
                if !result.met() {
                    return true;
                }
                let Some(open) = self.missions.book.get_mut(mission) else {
                    return true;
                };
                let Some(at) = open.nodes.iter().position(|kept| kept.key == *node) else {
                    return true;
                };
                let (events, changed) = super::mission_outside::settle_wait_node(
                    open,
                    at,
                    Some(WaitOutcome::RunSucceeded),
                    now,
                );
                if changed {
                    self.stage_mission_events(mission, events);
                    if self.missions.unreadable.is_none() {
                        self.save_missions();
                    }
                }
                true
            }
        }
    }

    /// Takes the node's answer to the stop of run `token` (`None` when it
    /// did not answer): settled (the run is neither going nor able to start
    /// there) once the run's own call ended with no known end, the slot and
    /// its wait's next run are free; settled while that call can still
    /// answer, the run's own answer frees them, and the stop is asked again
    /// once the call is over; going, the run's own answer comes once it
    /// ended; unanswered, the stop is asked again after [`STOP_RETRY_MS`].
    pub(crate) fn ingest_wait_run_stop(
        &mut self,
        token: u64,
        answer: Option<hide_node_link::run::StopAnswer>,
        now: u64,
    ) {
        let runs = &mut self.missions.wait_runs;
        let Some(stopping) = runs.stopping.get_mut(&token) else {
            return;
        };
        crate::diagnostic!(json!({
            "component": "waits", "kind": "wait.run_stop_answered",
            "subject": stopping.owner.subject(), "run": stopping.run,
            "answer": answer,
        }));
        if !answer.is_some_and(hide_node_link::run::StopAnswer::settled) {
            return;
        }
        if stopping.call_over(now) {
            runs.stopping.remove(&token);
        } else {
            stopping.retry_at = stopping.call_until;
        }
    }

    /// The last run of agent wait `id`, while it has one.
    pub(super) fn agent_last_run(&self, id: &str) -> Option<RunSeen> {
        self.missions
            .wait_runs
            .last(&RunOwner::Agent(id.to_owned()))
    }

    /// The last run of waiting node `node` of mission `mission`.
    pub(crate) fn node_last_run(&self, mission: &str, node: &str) -> Option<RunSeen> {
        self.missions.wait_runs.last(&RunOwner::Node {
            mission: mission.to_owned(),
            node: node.to_owned(),
        })
    }

    /// Why a run wait in `folder` on `device` cannot be made: a folder Hide
    /// does not read on that machine as a checkout (a Git worktree or a
    /// plain folder it read), so its runs would have nowhere to run.
    pub(super) fn run_folder_refusal(
        &self,
        device: &str,
        folder: Option<&str>,
    ) -> Option<&'static str> {
        use super::projects::CheckoutKind;
        match folder.and_then(|folder| self.checkout_kind(device, folder)) {
            Some(CheckoutKind::Git | CheckoutKind::Folder) => None,
            _ => Some("wait_run_folder_unknown"),
        }
    }
}
