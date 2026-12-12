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
//! waits in all. The states are memory only: a restart starts every wait's
//! first run at once and forgets its last result, and an answer for a run
//! whose wait ended, or that a restart forgot, is dropped.

use std::collections::BTreeMap;

use serde_json::json;

use super::Runtime;
use crate::waits::{RunAsk, RunResult, RunSeen, WaitOutcome, WaitTarget};

/// How long past a run's timeout the core waits for its answer before it
/// takes the run as not run: the node's own end of a timed-out run takes
/// seconds, so a run with no answer by then lost it (a device link that
/// closed, a coordinator that ended), and its wait goes on.
pub(crate) const RUN_ANSWER_GRACE_MS: u64 = 60_000;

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
}

#[derive(Clone, Debug)]
struct RunState {
    machine: String,
    folder: String,
    ask: RunAsk,
    /// When the next run is due: at once for a new wait, `every` after the
    /// last run ended otherwise.
    next_at: u64,
    /// The run in flight, by its token, and when it started.
    in_flight: Option<(u64, u64)>,
    last: Option<RunSeen>,
}

/// Every open run wait's state (memory only).
#[derive(Debug, Default)]
pub(crate) struct WaitRuns {
    states: BTreeMap<RunOwner, RunState>,
    next_token: u64,
    /// Counts each change of a waiting node's last result, which the
    /// missions' views are made from.
    pub(super) nodes_revision: u64,
}

impl WaitRuns {
    /// The last run of `owner`'s wait, while it has one.
    pub(crate) fn last(&self, owner: &RunOwner) -> Option<RunSeen> {
        self.states.get(owner)?.last
    }

    fn in_flight_on(&self, machine: &str) -> usize {
        self.states
            .values()
            .filter(|state| state.machine == machine && state.in_flight.is_some())
            .count()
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
    /// once, a wait that ended lets go of its state (its run's answer is
    /// then dropped), and a run with no answer past its timeout and
    /// [`RUN_ANSWER_GRACE_MS`] is taken as not run. A waiting node on a run
    /// starts waiting once its own dependencies are met, since a run now
    /// says nothing of the moment the nodes after it start. Changes the book
    /// in place and saves nothing; whether the book moved.
    pub(super) fn sync_wait_runs(&mut self, now: u64) -> bool {
        if self.missions.wait_runs.states.is_empty() && !self.has_run_waits() {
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
        let before = runs.states.len();
        runs.states
            .retain(|owner, _| open.iter().any(|open| open.owner == *owner));
        let mut node_moved = runs.states.len() != before;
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
            // run is due now.
            node_moved |= matches!(open.owner, RunOwner::Node { .. });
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
        let lost: Vec<(RunOwner, u64)> = runs
            .states
            .iter()
            .filter_map(|(owner, state)| {
                let (token, started) = state.in_flight?;
                let by = started
                    .saturating_add(u64::from(state.ask.timeout_secs) * 1000)
                    .saturating_add(RUN_ANSWER_GRACE_MS);
                (by <= now).then(|| (owner.clone(), token))
            })
            .collect();
        for (owner, token) in lost {
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.run_unanswered",
                "subject": owner.subject(),
            }));
            book_moved |= self.ingest_wait_run(&owner, token, RunResult::NotRun, now);
        }
        book_moved
    }

    /// The runs due on machine `device` (`None` for this core's own) that
    /// its coordinator starts now, marked in flight: oldest due first, as
    /// many as the machine has free slots of
    /// [`hide_node_link::run::RUN_LANE`]; a due run past them waits for the
    /// next free one.
    pub(crate) fn take_wait_runs(&mut self, device: Option<&str>, now: u64) -> Vec<RunJob> {
        let runs = &mut self.missions.wait_runs;
        if runs.states.is_empty() {
            return Vec::new();
        }
        let machine = device.unwrap_or(self.node.as_str());
        let free = hide_node_link::run::RUN_LANE.saturating_sub(runs.in_flight_on(machine));
        let mut due: Vec<(u64, RunOwner)> = runs
            .states
            .iter()
            .filter(|(_, state)| {
                state.machine == machine && state.in_flight.is_none() && state.next_at <= now
            })
            .map(|(owner, state)| (state.next_at, owner.clone()))
            .collect();
        if due.is_empty() {
            return Vec::new();
        }
        due.sort();
        let mut jobs = Vec::new();
        for (due_at, owner) in due.into_iter().take(free) {
            runs.next_token += 1;
            let token = runs.next_token;
            let Some(state) = runs.states.get_mut(&owner) else {
                continue;
            };
            state.in_flight = Some((token, now));
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.run_started",
                "subject": owner.subject(), "machine": machine,
                "waited_ms": now.saturating_sub(due_at),
            }));
            jobs.push(RunJob {
                subject: owner.subject(),
                owner,
                token,
                line: state.ask.command.clone(),
                folder: state.folder.clone(),
                timeout_ms: u64::from(state.ask.timeout_secs) * 1000,
            });
        }
        jobs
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
        result: RunResult,
        now: u64,
    ) -> bool {
        let Some(state) = self
            .missions
            .wait_runs
            .states
            .get_mut(owner)
            .filter(|state| state.in_flight.map(|(held, _)| held) == Some(token))
        else {
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.run_answer_dropped",
                "subject": owner.subject(),
            }));
            return false;
        };
        state.in_flight = None;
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
