//! Agents' waits and the clock every wait shares (PRD core-wait).
//!
//! An agent asks with `hide wait` (D-21): the wait is kept in
//! `core-state.json` with its target, deadline and the registration that
//! waits (B26), the agent is marked to sleep at its next rest by the same
//! verdict a report's sleep takes (D-09, `agent_sleep::missions`), and when
//! the wait is met, fails or passes its deadline the agent gets one Hide
//! notice (a status cell, never a letter: Hide sends no letter as itself,
//! `docs/delivery.md`), which wakes it if it sleeps (B17). The notice is the
//! ended wait itself, kept until the agent has seen it.
//!
//! A mission or node target is judged from the mission book on every save
//! of it (`judge_book_waits`, D-11) and a pull request, CI or branch target
//! by the code host reads `runtime/mission_outside.rs` makes for waiting
//! nodes too. A free memory target is judged by its machine's last pressure
//! reading, the one agent sleep reads (`release_memory_waits`, mission-151),
//! and a command line target by its runs (`runtime/wait_runs.rs`).
//! The core's tick (`tick_waits`) passes deadlines, ends the waits of agents
//! that ended (D-22) and looks again at every followed project.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::Runtime;
use super::mission_outside::{Found, Watch};
use crate::delivery::Actor;
use crate::waits::{
    AGENT_WAIT_LIMIT, InputRefusal, MACHINE_WAIT_LIMIT, OwnedWait, WaitInput, WaitOutcome,
    WaitOwner, WaitTarget,
};

/// How often the tick passes deadlines and looks at the followed projects;
/// the coordinator's tick runs every 250 ms.
const TICK_EVERY_MS: u64 = 10_000;

/// A deadline's seven days, given to a waiting node from before deadlines
/// at the first read of this build (D-19).
const DEFAULT_WAIT_MS: u64 = crate::waits::DEFAULT_WAIT_MINUTES as u64 * 60_000;

/// The least time between two waits on free memory met on one machine
/// (operator decision D1, mission-151): the step the first starts has a
/// minute to take its memory before the next is let go.
pub(crate) const MEMORY_RELEASE_EVERY_MS: u64 = 60_000;

/// One wait on free memory in its machine's line, an agent's or a waiting
/// node's (D1): ordered by when it started, then by what it is.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum MemoryWaiter {
    Agent(String),
    Node { mission: String, at: usize },
}

/// The subject of the notice about agent wait `id`.
pub(crate) fn wait_subject(id: &str) -> String {
    format!("wait:{id}")
}

/// Gives every waiting node with no deadline one from `now` (D-19): a node
/// from before deadlines, read by this build for the first time.
pub(super) fn settle_wait_deadlines(book: &mut crate::missions::MissionBook, now: u64) -> bool {
    let mut changed = false;
    for mission in &mut book.missions {
        // The deadline is the plan's (D-19): it is written into the run's
        // copy of the blueprint, where every later read finds it.
        for plan in &mut mission.blueprint.nodes {
            if plan.kind == crate::missions::NodeKind::Wait && plan.wait_until_unix_ms.is_none() {
                plan.wait_until_unix_ms = Some(now.saturating_add(DEFAULT_WAIT_MS));
                changed = true;
            }
        }
    }
    changed
}

/// What `hide wait list` and an answer say of one wait, with how it ended
/// when it already did (a mission closed before the wait was made). A
/// memory target whose machine cannot give a value it names says which
/// (`unread`), and its words with it.
fn wait_json(
    wait: &OwnedWait,
    unread: Option<crate::waits::MemoryValue>,
    last_run: Option<crate::waits::RunSeen>,
    now: u64,
) -> Value {
    let mut answer = json!({
        "id": wait.id,
        "target": wait.target,
        "words": wait.target.words(),
        "until_unix_ms": wait.until_unix_ms,
    });
    if let Some(fields) = answer.as_object_mut() {
        if let Some(ended) = &wait.ended {
            fields.insert("ended".into(), json!(ended.outcome.key()));
        } else if let WaitTarget::Run(ask) = &wait.target {
            // The command whole, with how its last run ended.
            let last = match last_run {
                Some(seen) => format!(
                    "last run {} · {}",
                    ago_words(now.saturating_sub(seen.at_unix_ms)),
                    seen.result.words(ask)
                ),
                None => "not run yet".to_owned(),
            };
            fields.insert("last_run".into(), json!(last_run));
            fields.insert(
                "words".into(),
                json!(format!(
                    "{} every {}, timeout {} ({last})",
                    wait.target.words(),
                    ask.every(),
                    ask.timeout()
                )),
            );
        } else if let Some(value) = unread {
            fields.insert("unread".into(), json!(value.key()));
            fields.insert(
                "words".into(),
                json!(format!(
                    "{} (cannot read {})",
                    wait.target.words(),
                    value.words()
                )),
            );
        }
    }
    answer
}

/// `ms` ago in its largest whole unit, as a line reads it: `just now`,
/// `40s ago`, `2m ago`, `3h ago`, `2d ago`.
pub(crate) fn ago_words(ms: u64) -> String {
    let secs = ms / 1000;
    match secs {
        0..=4 => "just now".to_owned(),
        5..=59 => format!("{secs}s ago"),
        60..=3599 => format!("{}m ago", secs / 60),
        3600..=86_399 => format!("{}h ago", secs / 3600),
        _ => format!("{}d ago", secs / 86_400),
    }
}

/// The checkout of the pane that asks for a wait: its project, which a
/// code host's target needs, and its folder, where a run wait runs.
#[derive(Clone, Copy)]
struct PaneCheckout<'a> {
    project: Option<&'a str>,
    checkout: &'a str,
}

impl Runtime {
    /// The core's wait clock (D-11, D-12): every `TICK_EVERY_MS` it passes
    /// deadlines, ends the waits of agents that ended, judges the book's
    /// targets and looks again at the followed projects whose look is due.
    /// It runs with no window attached.
    pub(crate) fn tick_waits(&mut self, now: u64) -> bool {
        if now < self.missions.waits_next_tick_unix_ms {
            return false;
        }
        self.missions.waits_next_tick_unix_ms = now.saturating_add(TICK_EVERY_MS);
        // Every agent wait's end counts one more in the store's sequence,
        // whichever pass below ended it.
        let ends_before = self.snapshot.ui_state.waits.seq;
        let mut changed = self.end_waits_of_ended_agents(now);
        changed |= self.pass_wait_deadlines(now);
        if self.missions.unreadable.is_none() {
            if self.judge_book_waits(now) {
                self.save_missions();
                changed = true;
            }
        } else {
            // A book that could not be read holds no waiting node: the
            // agents' waits on free memory and on a run still go, and
            // nothing is saved.
            self.release_memory_waits(now);
            self.sync_wait_runs(now);
        }
        changed |= self.look_at_followed(now);
        self.mark_waiting_agents();
        changed | (self.snapshot.ui_state.waits.seq != ends_before)
    }

    /// Ends every wait whose deadline passed (D-07): a waiting node is held
    /// with its raise, an agent's wait ends with its notice. A deadline that
    /// passed while Hide was off ends at its first tick (B26); one on the
    /// code host after the read it asks for answered it, or half an hour
    /// without one (`Outside::deadline_read`).
    fn pass_wait_deadlines(&mut self, now: u64) -> bool {
        use super::mission_outside::{DeadlineRead, Owner};
        let mut book_moved = false;
        let mut look = BTreeSet::new();
        let mut due = BTreeSet::new();
        // When each project's host rest ends, for the nodes' deadlines read
        // while the book is borrowed.
        let rests: std::collections::BTreeMap<(String, String), u64> = self
            .missions
            .book
            .missions
            .iter()
            .filter(|_| !self.missions.hosts_resting.is_empty())
            .flat_map(|mission| {
                mission
                    .worked_roots()
                    .into_iter()
                    .map(|root| (mission.device_id.clone(), root))
            })
            .filter_map(|(device, root)| {
                let end = self.code_host_rest_end(&device, &root, now)?;
                Some(((device, root), end))
            })
            .collect();
        if self.missions.unreadable.is_none() {
            book_moved |= settle_wait_deadlines(&mut self.missions.book, now);
            let mut events = Vec::new();
            for mission in &mut self.missions.book.missions {
                if !mission.status.open() {
                    continue;
                }
                for at in 0..mission.nodes.len() {
                    let node = mission.node_at(at);
                    let Some(until) = node.plan.wait_until_unix_ms.filter(|until| *until <= now)
                    else {
                        continue;
                    };
                    if !super::mission_outside::judged(node) {
                        continue;
                    }
                    if let Some(target) = node.plan.wait_target.as_ref().filter(|t| t.code_host()) {
                        let owner = Owner::node(&mission.id, &node.key);
                        due.insert(owner.clone());
                        // A waiting node waits in its own repository (PRD
                        // mission-multi-repo D-10).
                        let place = (
                            mission.device_id.clone(),
                            mission.node_repository(node).map_or_else(
                                || mission.project.clone(),
                                |repository| repository.root,
                            ),
                        );
                        let held = target
                            .change_request()
                            .and_then(|_| rests.get(&place))
                            .copied();
                        match self
                            .missions
                            .outside
                            .deadline_read(&owner, until, held, now)
                        {
                            DeadlineRead::Fail => {}
                            DeadlineRead::Wait => continue,
                            DeadlineRead::Ask => {
                                look.insert(place);
                                continue;
                            }
                        }
                    }
                    let (made, moved) = super::mission_outside::settle_wait_node(
                        mission,
                        at,
                        Some(WaitOutcome::Expired),
                        now,
                    );
                    if moved {
                        events.push((mission.id.clone(), made));
                        book_moved = true;
                    }
                }
            }
            for (id, made) in events {
                self.stage_mission_events(&id, made);
            }
            if book_moved {
                self.save_missions();
            }
        }
        let mut expired = Vec::new();
        let past: Vec<(String, WaitTarget, String, Option<String>, u64)> = self
            .snapshot
            .ui_state
            .waits
            .open()
            .filter(|wait| wait.until_unix_ms <= now)
            .map(|wait| {
                (
                    wait.id.clone(),
                    wait.target.clone(),
                    wait.device.clone(),
                    wait.project.clone(),
                    wait.until_unix_ms,
                )
            })
            .collect();
        for (id, target, device, project, until) in past {
            if target.code_host()
                && let Some(project) = project
            {
                let owner = Owner::Agent(id.clone());
                due.insert(owner.clone());
                let held = target
                    .change_request()
                    .and_then(|_| self.code_host_rest_end(&device, &project, now));
                match self
                    .missions
                    .outside
                    .deadline_read(&owner, until, held, now)
                {
                    DeadlineRead::Fail => {}
                    DeadlineRead::Wait => continue,
                    DeadlineRead::Ask => {
                        look.insert((device, project));
                        continue;
                    }
                }
            }
            expired.push(id);
        }
        self.missions.outside.keep_deadline_reads(&due);
        let mut ended = false;
        for id in expired {
            ended |= self.end_wait(&id, WaitOutcome::Expired, now);
        }
        for (device, project) in look {
            ended |= self.follow_outside_read(&device, &project);
        }
        book_moved | ended
    }

    /// Judges every waiting node and agent wait on a mission or a node by the
    /// book as it stands (D-03, D-04, D-11), again until nothing moves, since
    /// a node a wait makes done can meet another wait on it; at most as many
    /// rounds as there are waiting nodes, as a loop is refused when a wait
    /// is made (D-22). Runs on every save of the book and changes it in
    /// place, so it saves nothing itself; whether the book moved.
    pub(super) fn judge_book_waits(&mut self, now: u64) -> bool {
        // A waiting node met by free memory can meet a wait on that node in
        // the rounds below.
        let mut book_moved = self.release_memory_waits(now);
        // A waiting node on a run starts, and every open run wait keeps its
        // state, on every save too, so a new one runs at once.
        book_moved |= self.sync_wait_runs(now);
        let rounds = self
            .missions
            .book
            .missions
            .iter()
            .flat_map(|mission| mission.nodes())
            .filter(|node| node.plan.kind == crate::missions::NodeKind::Wait)
            .count()
            + 1;
        for _ in 0..rounds {
            let mut settles = Vec::new();
            for mission in &self.missions.book.missions {
                if !mission.status.open() {
                    continue;
                }
                for (at, node) in mission.nodes().enumerate() {
                    if !super::mission_outside::judged(node) {
                        continue;
                    }
                    let Some(target) = node
                        .plan
                        .wait_target
                        .as_ref()
                        .filter(|t| t.mission().is_some())
                    else {
                        continue;
                    };
                    let outcome = crate::waits::judge_book(&self.missions.book, target);
                    // A node not started yet starts waiting at its first
                    // judgment, as a read answered starts a code host wait.
                    if outcome.is_some() || node.status == crate::missions::NodeStatus::Planned {
                        settles.push((mission.id.clone(), at, outcome));
                    }
                }
            }
            let mut moved = false;
            for (id, at, outcome) in settles {
                let Some(mission) = self.missions.book.get_mut(&id) else {
                    continue;
                };
                let (events, changed) =
                    super::mission_outside::settle_wait_node(mission, at, outcome, now);
                if changed {
                    // Staged only: this runs inside the book's save.
                    self.stage_mission_events(&id, events);
                    moved = true;
                }
            }
            book_moved |= moved;
            if !moved {
                break;
            }
        }
        let ends: Vec<(String, WaitOutcome)> = self
            .snapshot
            .ui_state
            .waits
            .open()
            .filter_map(|wait| {
                wait.target.mission()?;
                Some((
                    wait.id.clone(),
                    crate::waits::judge_book(&self.missions.book, &wait.target)?,
                ))
            })
            .collect();
        for (id, outcome) in ends {
            self.end_wait(&id, outcome, now);
        }
        book_moved
    }

    /// Ends the waits, and lets go of the ended ones, whose agent's
    /// registration ended (D-22, B20): nobody is told, and the log says so.
    fn end_waits_of_ended_agents(&mut self, now: u64) -> bool {
        let Ok(ledger) = self.delivery_ledger.as_ref() else {
            return false;
        };
        let live = |agent: &str| {
            ledger
                .agents
                .iter()
                .any(|record| record.id == agent && !record.ended)
        };
        let gone: Vec<(String, bool)> = self
            .snapshot
            .ui_state
            .waits
            .waits
            .iter()
            .filter(|wait| wait.agent().is_some_and(|agent| !live(agent)))
            .map(|wait| (wait.id.clone(), wait.open()))
            .collect();
        if gone.is_empty() {
            return false;
        }
        for (id, open) in &gone {
            if *open {
                crate::diagnostic!(json!({
                    "component": "waits", "kind": "wait.agent_ended",
                    "wait": id, "at_unix_ms": now,
                }));
            }
            self.missions.outside.forget_agent(id);
        }
        self.snapshot
            .ui_state
            .waits
            .waits
            .retain(|wait| !gone.iter().any(|(id, _)| *id == wait.id));
        self.persist_ui_state();
        true
    }

    /// Ends wait `id` with `outcome` at `now`. An agent's notice stands for
    /// its agent from now on and wakes it if it sleeps (B17); an
    /// automation's wait goes at once, telling no one, and wakes the
    /// automation's thread (`automation_wait_ended`). Whether it ended.
    pub(super) fn end_wait(&mut self, id: &str, outcome: WaitOutcome, now: u64) -> bool {
        self.end_wait_on(id, outcome, None, now)
    }

    /// Ends wait `id` as [`Self::end_wait`] does, with the head a CI
    /// target's end was read on, which an automation's repeating CI wait
    /// passes over from then on.
    fn end_wait_on(
        &mut self,
        id: &str,
        outcome: WaitOutcome,
        head: Option<String>,
        now: u64,
    ) -> bool {
        let key = outcome.key();
        if !self.snapshot.ui_state.waits.end(id, outcome.clone(), now) {
            return false;
        }
        crate::diagnostic!(json!({
            "component": "waits", "kind": "wait.ended", "wait": id, "outcome": key,
        }));
        self.missions.outside.forget_agent(id);
        self.forget_wait_run(&super::wait_runs::RunOwner::Wait(id.to_owned()));
        let automation = self
            .snapshot
            .ui_state
            .waits
            .waits
            .iter()
            .find(|wait| wait.id == id)
            .and_then(|wait| wait.automation().map(str::to_owned));
        if let Some(automation) = automation {
            self.snapshot
                .ui_state
                .waits
                .waits
                .retain(|wait| wait.id != id);
            self.persist_ui_state();
            self.automation_wait_ended(&automation, outcome, head, now);
            return true;
        }
        for dropped in self.snapshot.ui_state.waits.bound_ended() {
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.notice_dropped_full",
                "wait": dropped, "cap": MACHINE_WAIT_LIMIT,
            }));
        }
        // The agent is woken by its notice, not put back to sleep by the
        // wait that ended.
        let agent = self
            .snapshot
            .ui_state
            .waits
            .waits
            .iter()
            .find(|wait| wait.id == id)
            .and_then(|wait| wait.agent().map(str::to_owned));
        if let Some(agent) = agent {
            self.unmark_wait_sleep(&agent, id);
        }
        self.letter_wakes.touch();
        self.persist_ui_state();
        self.wait_rows_moved();
        true
    }

    /// The value an open wait on free memory names that its machine cannot
    /// give now (mission-151): it still waits, and where it is named it says
    /// which.
    fn memory_unread(&self, wait: &OwnedWait) -> Option<crate::waits::MemoryValue> {
        match &wait.target {
            WaitTarget::Memory(ask) if wait.open() => self.memory_unread_on(&wait.device, *ask),
            _ => None,
        }
    }

    /// The value `ask` needs that machine `device`'s last reading cannot
    /// give; none while it has no reading yet.
    pub(super) fn memory_unread_on(
        &self,
        device: &str,
        ask: crate::waits::MemoryAsk,
    ) -> Option<crate::waits::MemoryValue> {
        self.memory_pressure.get(device)?.unread_for(ask)
    }

    /// Lets go of the waits on free memory (mission-151): on each machine,
    /// the oldest waiter whose own ask its last reading meets now
    /// (`PressureReading::judge`), agents' waits and waiting nodes in one
    /// line by when each started, and only when none was let go there in the
    /// last minute (operator decision D1), so the heavy steps they hold back
    /// do not start together and press the memory again; a waiter whose
    /// limit is not met holds no younger one whose limit is. A waiting node on
    /// memory starts waiting once its own dependencies are met, since free
    /// memory now says nothing of the moment the nodes after it start. It
    /// changes the book in place and saves nothing; whether the book moved.
    fn release_memory_waits(&mut self, now: u64) -> bool {
        // With no memory wait open the pass ends here, before any walk of
        // the book's nodes or their dependencies.
        if !self.has_memory_waits() {
            return false;
        }
        type Line = Vec<(u64, MemoryWaiter, crate::waits::MemoryAsk)>;
        let mut line: std::collections::BTreeMap<String, Line> = std::collections::BTreeMap::new();
        let mut starts = Vec::new();
        for mission in &self.missions.book.missions {
            if !mission.status.open() {
                continue;
            }
            let mut lines = None;
            for (at, node) in mission.nodes().enumerate() {
                let Some(WaitTarget::Memory(ask)) = node.plan.wait_target else {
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
                line.entry(mission.device_id.clone()).or_default().push((
                    node.started_at_unix_ms.unwrap_or(now),
                    MemoryWaiter::Node {
                        mission: mission.id.clone(),
                        at,
                    },
                    ask,
                ));
            }
        }
        for wait in self.snapshot.ui_state.waits.open() {
            if let WaitTarget::Memory(ask) = wait.target {
                line.entry(wait.device.clone()).or_default().push((
                    wait.created_at_unix_ms,
                    MemoryWaiter::Agent(wait.id.clone()),
                    ask,
                ));
            }
        }
        let mut book_moved = false;
        for (id, at) in starts {
            book_moved |= self.settle_memory_node(&id, at, None, now);
        }
        let floor = *self.missions.memory_released_floor.get_or_insert(now);
        for (machine, waiters) in line {
            let Some(reading) = self.memory_pressure.get(&machine) else {
                continue;
            };
            let last = self
                .missions
                .memory_released
                .get(&machine)
                .copied()
                .unwrap_or(floor);
            let rested = now.saturating_sub(last) >= MEMORY_RELEASE_EVERY_MS;
            if !rested {
                continue;
            }
            let Some((_, first)) = waiters
                .into_iter()
                .filter(|(_, _, ask)| {
                    reading.judge(*ask, now) == crate::memory_pressure::Judged::Met
                })
                .map(|(started, waiter, _)| (started, waiter))
                .min()
            else {
                continue;
            };
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.memory_released", "machine": machine,
                "at_unix_ms": now,
                "waiter": match &first {
                    MemoryWaiter::Agent(id) => id.clone(),
                    MemoryWaiter::Node { mission, at } => format!("{mission}#{at}"),
                },
            }));
            self.missions.memory_released.insert(machine, now);
            match first {
                MemoryWaiter::Agent(id) => {
                    self.end_wait(&id, WaitOutcome::MemoryFree, now);
                }
                MemoryWaiter::Node { mission, at } => {
                    book_moved |=
                        self.settle_memory_node(&mission, at, Some(WaitOutcome::MemoryFree), now);
                }
            }
        }
        book_moved
    }

    /// Settles waiting node `at` of mission `id` on free memory, its events
    /// staged; whether it changed.
    fn settle_memory_node(
        &mut self,
        id: &str,
        at: usize,
        outcome: Option<WaitOutcome>,
        now: u64,
    ) -> bool {
        let Some(mission) = self.missions.book.get_mut(id) else {
            return false;
        };
        let (events, changed) = super::mission_outside::settle_wait_node(mission, at, outcome, now);
        if changed {
            // Staged only: this runs inside the book's save.
            self.stage_mission_events(id, events);
        }
        changed
    }

    /// Refusal `code` of a wait on `device`, with the machine's memory as
    /// its detail when the size asked is above it, after `node` for a plan's
    /// waiting node.
    pub(super) fn memory_refusal(&self, code: &str, device: &str, node: Option<&str>) -> String {
        let total = (code.ends_with("wait_memory_above_total"))
            .then(|| self.memory_pressure.get(device)?.total_bytes())
            .flatten()
            .map(|bytes| format!("this machine has {}", crate::waits::Gb::of_bytes(bytes)));
        match (node, total) {
            (Some(node), Some(total)) => {
                crate::coordination::refusal(code, &format!("{node}: {total}"))
            }
            (Some(node), None) => crate::coordination::refusal(code, node),
            (None, Some(total)) => crate::coordination::refusal(code, &total),
            (None, None) => code.to_owned(),
        }
    }

    /// Whether any wait on free memory is open: an agent's, or a waiting
    /// node of an open mission still judged (a finished or expired one is
    /// no longer).
    pub(super) fn has_memory_waits(&self) -> bool {
        self.snapshot
            .ui_state
            .waits
            .open()
            .any(|wait| matches!(wait.target, WaitTarget::Memory(_)))
            || self.missions.book.missions.iter().any(|mission| {
                mission.status.open()
                    && mission.nodes().any(|node| {
                        matches!(node.plan.wait_target, Some(WaitTarget::Memory(_)))
                            && super::mission_outside::judged(node)
                    })
            })
    }

    /// What each open mission's waiting nodes on free memory cannot read
    /// now, per mission in book order, which a new reading moves without the
    /// book: an input of the missions' views (`refresh_missions`).
    pub(super) fn memory_unread_of_missions(&self) -> Vec<Vec<Option<crate::waits::MemoryValue>>> {
        self.missions
            .book
            .missions
            .iter()
            .map(|mission| {
                if !mission.status.open() {
                    return Vec::new();
                }
                mission
                    .nodes()
                    .filter(|node| super::mission_outside::judged(*node))
                    .filter_map(|node| match &node.plan.wait_target {
                        Some(WaitTarget::Memory(ask)) => {
                            Some(self.memory_unread_on(&mission.device_id, *ask))
                        }
                        _ => None,
                    })
                    .collect()
            })
            .collect()
    }

    /// Draws the sleeping rows again: a wait their line reads moved.
    pub(super) fn wait_rows_moved(&mut self) {
        self.refresh_agent_sleep_rows();
        self.refresh_dormant_rows();
    }

    /// Moves agent wait `id` to what a code host read found for `watch`;
    /// an answer for a wait that ended, was cancelled or names another
    /// target is dropped. Whether the store changed.
    pub(super) fn settle_agent_wait(
        &mut self,
        id: &str,
        watch: &Watch,
        found: &Found,
        now: u64,
    ) -> bool {
        let Watch::Agent { target, .. } = watch else {
            return false;
        };
        let Some(wait) = self
            .snapshot
            .ui_state
            .waits
            .waits
            .iter_mut()
            .find(|wait| wait.id == id && wait.open() && wait.target == *target)
        else {
            return false;
        };
        let mut changed = false;
        if let Found::Ahead(head) = found
            && wait.branch_ahead.as_ref() != Some(head)
        {
            wait.branch_ahead = Some(head.clone());
            changed = true;
        }
        let outcome = match found {
            Found::InMain(_) => Some((WaitOutcome::Merged, None)),
            Found::Ended(outcome, head) => Some((outcome.clone(), head.clone())),
            _ => None,
        };
        match outcome {
            Some((outcome, head)) => self.end_wait_on(id, outcome, head, now),
            None if changed => {
                self.persist_ui_state();
                true
            }
            None => false,
        }
    }

    /// Whether `project`'s code host is near its rate limit's floor now, so
    /// a change request is not read by its number until the next look
    /// (D-13): the watch's floor, which its answer says
    /// (`code_host::WatchAnswer::resting`).
    pub(super) fn code_host_resting(&self, device: &str, project: &str, now: u64) -> bool {
        self.code_host_rest_end(device, project, now).is_some()
    }

    /// When the rest of `project`'s code host at its rate floor ends, in
    /// unix ms, while it rests at `now`.
    pub(super) fn code_host_rest_end(&self, device: &str, project: &str, now: u64) -> Option<u64> {
        let device = (device != self.node.as_str()).then_some(device);
        let place = self.github_place(device, project).ok()?;
        let until = *self.missions.hosts_resting.get(place.host().unit().key())?;
        (now / 1000 < until).then(|| until.saturating_mul(1000))
    }

    /// The change request a pull request or CI target names, as `project`'s
    /// code host writes and addresses it (its label, `#12` or `!12`, and its
    /// page), so no screen spells a number or an address itself; none for
    /// another target and while the project's repository is not known.
    pub(crate) fn wait_reference(
        &self,
        device: &str,
        project: &str,
        target: &WaitTarget,
    ) -> Option<crate::code_host::ChangeRequestRef> {
        let number = target.change_request()?;
        let machine = (device != self.node.as_str()).then_some(device);
        let place = self.github_place(machine, project).ok()?;
        // A checkout's place names its repository once a read found it.
        let repository = place.repository().cloned().or_else(|| {
            self.github_project_on(device, project)?
                .repository
                .as_ref()?
                .repository
                .clone()
        })?;
        Some(crate::code_host::change_request(
            place.host().unit(),
            repository,
            number,
        ))
    }

    /// Keeps until when `host`'s watch rests at its rate limit's floor, as
    /// its last answer said (D-13).
    pub(crate) fn note_host_resting(&mut self, host: crate::code_host::Host, until: Option<u64>) {
        let key = host.unit().key();
        let moved = match until {
            Some(until) => self.missions.hosts_resting.insert(key.to_owned(), until) != Some(until),
            None => self.missions.hosts_resting.remove(key).is_some(),
        };
        if moved {
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.host_resting", "host": key,
                "until_unix": until,
            }));
        }
    }

    /// Open waits on this machine now, every agent's and every waiting
    /// node's still judged (D-13).
    pub(super) fn open_wait_count(&self) -> usize {
        let nodes = self
            .missions
            .book
            .missions
            .iter()
            .filter(|mission| mission.status.open())
            .flat_map(|mission| mission.nodes())
            .filter(|node| super::mission_outside::judged(*node))
            .count();
        nodes + self.snapshot.ui_state.waits.open().count()
    }

    /// Why `target` cannot be waited on from mission `from` (the caller's
    /// own mission, if any) in `project` on `device`: a mission or node this
    /// book does not hold (another machine's included, D-10), the caller's
    /// own mission or one that waits on it (D-22), a pull request or CI
    /// the project's code host cannot read by number (D-14), or free memory
    /// on a machine that cannot give a value it names or has less memory
    /// than it asks free (mission-151). `extra` are
    /// waits the same change adds, `(waiting mission, target mission)`.
    pub(super) fn wait_refusal(
        &self,
        target: &WaitTarget,
        from: Option<&str>,
        device: &str,
        project: Option<&str>,
        extra: &[(String, String)],
    ) -> Option<&'static str> {
        if let WaitTarget::Memory(ask) = target {
            // A machine that cannot give what the ask needs (a Linux without
            // PSI, a node too old to answer the memory available) would hold
            // the wait to its deadline for nothing, and so would a size above
            // the machine's memory.
            // A machine not read yet is unread too (its first reading comes
            // within about 15 s), so a wait is taken only against a reading,
            // and a size only against one that gives the memory available
            // and the machine's memory: one that can never be met is
            // refused, never stored.
            let Some(reading) = self.memory_pressure.get(device) else {
                return Some("wait_memory_unread");
            };
            if reading.unread_for(*ask).is_some() {
                return Some("wait_memory_unread");
            }
            // The plain ask needs the level alone.
            let size = ask.available?;
            let Some(total) = reading.total_bytes() else {
                return Some("wait_memory_unread");
            };
            return (size.bytes() > total).then_some("wait_memory_above_total");
        }
        if let Some(id) = target.mission() {
            let book = &self.missions.book;
            let loaded = book.get(id);
            if loaded.is_none() && !book.shelved.iter().any(|line| line.id == id) {
                return Some("wait_mission_unknown");
            }
            // A node is read from a mission the book holds: a closed mission
            // filed out of it keeps no nodes to judge, so its node would wait
            // until the deadline for nothing.
            if let WaitTarget::Node { node, .. } = target
                && loaded.is_none_or(|mission| mission.node(node).is_none())
            {
                return Some("wait_mission_unknown");
            }
            if let Some(from) = from
                && (id == from || crate::waits::waits_on(book, id, extra).contains(from))
            {
                return Some("wait_self");
            }
            return None;
        }
        if target.change_request().is_some()
            && let Some(project) = project
        {
            let machine = (device != self.node.as_str()).then_some(device);
            if self
                .github_place(machine, project)
                .is_ok_and(|place| place.host().by_number().is_none())
            {
                return Some("wait_unsupported");
            }
        }
        None
    }

    /// Runs `hide wait …` for the agent `actor` in `project` on `device`
    /// (D-21, B14, B15, B19). Returns the answer and whether anything
    /// changed.
    pub(super) fn wait_command(
        &mut self,
        device: &str,
        actor: &Actor,
        project: Option<&str>,
        checkout: &str,
        command: crate::missions::MissionCommand,
        now: u64,
    ) -> Result<(Value, bool), String> {
        use crate::missions::MissionCommand;
        let agent = self
            .delivery_ledger
            .as_ref()
            .ok()
            .and_then(|ledger| {
                ledger
                    .agents
                    .iter()
                    .rev()
                    .find(|record| !record.ended && record.actor.same_identity(actor))
            })
            .map(|record| record.id.clone())
            .ok_or("wait_agent_unregistered")?;
        match command {
            MissionCommand::WaitList => {
                let waits: Vec<Value> = self
                    .snapshot
                    .ui_state
                    .waits
                    .open()
                    .filter(|wait| wait.agent() == Some(agent.as_str()))
                    .map(|wait| {
                        let mut listed = wait_json(
                            wait,
                            self.memory_unread(wait),
                            self.agent_last_run(&wait.id),
                            now,
                        );
                        // A list names a run's command on one short line
                        // (operator decision d1); the answer that made the
                        // wait had it whole.
                        if let WaitTarget::Run(ask) = &wait.target {
                            listed["target"]["run"]["command"] = json!(ask.short());
                            listed["command_cut"] = json!(ask.short() != ask.command);
                        }
                        listed
                    })
                    .collect();
                Ok((json!({"waits": waits}), false))
            }
            MissionCommand::WaitCancel { id } => {
                let wait = self
                    .snapshot
                    .ui_state
                    .waits
                    .open()
                    .find(|wait| wait.id == id)
                    .ok_or("wait_unknown")?;
                if wait.agent() != Some(agent.as_str()) {
                    return Err("wait_not_yours".into());
                }
                self.snapshot
                    .ui_state
                    .waits
                    .waits
                    .retain(|wait| wait.id != id);
                self.missions.outside.forget_agent(&id);
                // No run of it starts again, and one going is stopped.
                self.forget_wait_run(&super::wait_runs::RunOwner::Wait(id.clone()));
                self.unmark_wait_sleep(&agent, &id);
                crate::diagnostic!(json!({
                    "component": "waits", "kind": "wait.cancelled", "wait": id,
                    "agent_id": agent,
                }));
                self.persist_ui_state();
                self.wait_rows_moved();
                Ok((json!({"cancelled": id}), true))
            }
            MissionCommand::Wait { wait } => self.start_agent_wait(
                device,
                &agent,
                actor,
                PaneCheckout { project, checkout },
                &wait,
                now,
            ),
            _ => Err("mission_text_invalid".into()),
        }
    }

    fn start_agent_wait(
        &mut self,
        device: &str,
        agent: &str,
        actor: &Actor,
        pane: PaneCheckout<'_>,
        input: &WaitInput,
        now: u64,
    ) -> Result<(Value, bool), String> {
        let PaneCheckout { project, checkout } = pane;
        let target = input.target().map_err(|refusal| match refusal {
            InputRefusal::Target => "wait_target_invalid",
            InputRefusal::Deadline => "wait_deadline_invalid",
            InputRefusal::Run => "wait_run_invalid",
        })?;
        let minutes = input.minutes().map_err(|_| "wait_deadline_invalid")?;
        // Asked again, the same wait answers (engineering #11).
        if let Some(open) = self.snapshot.ui_state.waits.same(agent, &target) {
            let mut answer = wait_json(
                open,
                self.memory_unread(open),
                self.agent_last_run(&open.id),
                now,
            );
            answer["existing"] = json!(true);
            return Ok((answer, false));
        }
        if target.code_host() && project.is_none() {
            return Err("wait_project_unknown".into());
        }
        let own = self
            .missions
            .book
            .missions
            .iter()
            .find(|mission| {
                mission.status.open()
                    && (mission.conductor.agent_id.as_deref() == Some(agent)
                        || mission.nodes().any(|node| {
                            node.agent_id.as_deref() == Some(agent)
                                || node.checker_agents().any(|id| id == agent)
                        }))
            })
            .map(|mission| mission.id.clone());
        if let Some(code) = self.wait_refusal(&target, own.as_deref(), device, project, &[]) {
            return Err(self.memory_refusal(code, device, None));
        }
        // A run runs in the pane's checkout, which Hide has to read on the
        // agent's machine.
        let run = matches!(target, WaitTarget::Run(_));
        if run && let Some(code) = self.run_folder_refusal(device, Some(checkout)) {
            return Err(code.into());
        }
        let held = self
            .snapshot
            .ui_state
            .waits
            .open()
            .filter(|wait| wait.agent() == Some(agent))
            .count();
        if held >= AGENT_WAIT_LIMIT {
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.refused_full", "agent_id": agent,
                "cap": AGENT_WAIT_LIMIT,
            }));
            return Err("wait_agent_full".into());
        }
        if self.open_wait_count() >= MACHINE_WAIT_LIMIT {
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.refused_full", "cap": MACHINE_WAIT_LIMIT,
            }));
            return Err("wait_full".into());
        }
        let store = &mut self.snapshot.ui_state.waits;
        let id = store.allocate();
        let wait = OwnedWait {
            id: id.clone(),
            owner: WaitOwner::Agent {
                agent_id: agent.to_owned(),
                actor: actor.clone(),
            },
            device: device.to_owned(),
            project: target
                .code_host()
                .then(|| project.map(str::to_owned))
                .flatten(),
            folder: run.then(|| checkout.to_owned()),
            target: target.clone(),
            created_at_unix_ms: now,
            until_unix_ms: crate::waits::deadline(now, minutes),
            branch_ahead: None,
            passed_head: None,
            ended: None,
        };
        let answer = wait_json(&wait, None, None, now);
        store.waits.push(wait);
        crate::diagnostic!(json!({
            "component": "waits", "kind": "wait.started", "wait": id, "agent_id": agent,
            "target": target.words(),
        }));
        // A new wait asks again for a sleep refused before.
        self.missions.wait_marks_refused.remove(agent);
        self.mark_wait_sleep(agent, &id);
        self.persist_ui_state();
        self.wait_rows_moved();
        self.begin_wait(&id, now);
        // The answer says how the wait stands now, ended at once included.
        let answer = self
            .snapshot
            .ui_state
            .waits
            .waits
            .iter()
            .find(|wait| wait.id == id)
            .map_or(answer, |wait| {
                wait_json(
                    wait,
                    self.memory_unread(wait),
                    self.agent_last_run(&wait.id),
                    now,
                )
            });
        Ok((answer, true))
    }

    /// Judges stored wait `id` at once, as it was just made: a mission
    /// already closed ends it now, a free memory or a command line is looked
    /// at on the next pass of its machine, and a code host target is read
    /// without waiting for the next look.
    fn begin_wait(&mut self, id: &str, now: u64) {
        let Some((target, device, project)) = self
            .snapshot
            .ui_state
            .waits
            .open()
            .find(|wait| wait.id == id)
            .map(|wait| {
                (
                    wait.target.clone(),
                    wait.device.clone(),
                    wait.project.clone(),
                )
            })
        else {
            return;
        };
        if target.mission().is_some() {
            if let Some(outcome) = crate::waits::judge_book(&self.missions.book, &target) {
                self.end_wait(id, outcome, now);
            }
        } else if matches!(target, WaitTarget::Memory(_)) {
            // Met at once when the memory is free and no waiter there was
            // let go in the last minute; the pass may let go an older
            // waiting node instead, which the book keeps.
            if self.release_memory_waits(now) && self.missions.unreadable.is_none() {
                self.save_missions();
            }
        } else if matches!(target, WaitTarget::Run(_)) {
            // Its first run is due at once: the coordinator of its machine
            // starts it on its next quarter second.
            if self.sync_wait_runs(now) && self.missions.unreadable.is_none() {
                self.save_missions();
            }
        } else if let Some(project) = project {
            self.follow_outside_stored(&device, &project);
        }
    }

    /// Where an automation's wait on `target` is held on this machine
    /// (mission-169, round-3 decision 14): a code host target is read in
    /// project `root`; a command line runs in it, or, with none, in
    /// `thread_folder`, the folder the automation's thread works in; a
    /// mission or a node is the book's. Refused, with why, as `hide wait`
    /// refuses the same target: no project for a code host target
    /// (`wait_project_unknown`), a project Hide does not read or no folder
    /// at all for a command (`wait_run_folder_unknown`), a mission or node
    /// this book does not hold, a host that reads no change request by
    /// number. Returns its project and folder.
    pub(super) fn automation_wait_place(
        &self,
        target: &WaitTarget,
        root: Option<&str>,
        thread_folder: Option<String>,
    ) -> Result<(Option<String>, Option<String>), &'static str> {
        let node = self.node.as_str();
        if target.code_host() && root.is_none() {
            return Err("wait_project_unknown");
        }
        if let Some(code) = self.wait_refusal(target, None, node, root, &[]) {
            return Err(code);
        }
        if matches!(target, WaitTarget::Run(_)) {
            let Some(root) = root else {
                return thread_folder
                    .map(|folder| (None, Some(folder)))
                    .ok_or("wait_run_folder_unknown");
            };
            if let Some(code) = self.run_folder_refusal(node, Some(root)) {
                return Err(code);
            }
            return Ok((None, Some(root.to_owned())));
        }
        Ok((
            target
                .code_host()
                .then(|| root.map(str::to_owned))
                .flatten(),
            None,
        ))
    }

    /// Holds a wait on `target` for automation `automation` on this
    /// machine, in `place` (`automation_wait_place`): one per automation,
    /// counted in the machine's limit (D-13), with no deadline of its own,
    /// since it lasts as long as its automation holds it. Judged at once, so
    /// a target already met wakes the automation's thread now. Its id, or
    /// `wait_full`.
    pub(super) fn hold_automation_wait(
        &mut self,
        automation: &str,
        target: &WaitTarget,
        (project, folder): (Option<String>, Option<String>),
        passed_head: Option<String>,
        now: u64,
    ) -> Result<String, &'static str> {
        if let Some(held) = self.snapshot.ui_state.waits.of_automation(automation) {
            return Ok(held.id.clone());
        }
        if self.open_wait_count() >= MACHINE_WAIT_LIMIT {
            return Err("wait_full");
        }
        let store = &mut self.snapshot.ui_state.waits;
        let id = store.allocate();
        store.waits.push(OwnedWait {
            id: id.clone(),
            owner: WaitOwner::Automation {
                automation: automation.to_owned(),
            },
            device: self.node.as_str().to_owned(),
            project,
            folder,
            target: target.clone(),
            created_at_unix_ms: now,
            until_unix_ms: crate::waits::NO_DEADLINE,
            branch_ahead: None,
            passed_head,
            ended: None,
        });
        crate::diagnostic!(json!({
            "component": "waits", "kind": "wait.started", "wait": id,
            "automation": automation, "target": target.words(),
        }));
        self.persist_ui_state();
        self.begin_wait(&id, now);
        Ok(id)
    }

    /// Lets go of the open wait automation `automation` holds, with no one
    /// told: it was turned off, removed, ended, its run goes, or its wait
    /// changed (round-3 decision 24). Whether one went.
    pub(super) fn let_go_automation_wait(&mut self, automation: &str) -> bool {
        let Some(id) = self
            .snapshot
            .ui_state
            .waits
            .of_automation(automation)
            .map(|wait| wait.id.clone())
        else {
            return false;
        };
        self.snapshot
            .ui_state
            .waits
            .waits
            .retain(|wait| wait.id != id);
        self.missions.outside.forget_agent(&id);
        self.forget_wait_run(&super::wait_runs::RunOwner::Wait(id.clone()));
        crate::diagnostic!(json!({
            "component": "waits", "kind": "wait.let_go", "wait": id,
            "automation": automation,
        }));
        self.persist_ui_state();
        true
    }

    /// The open wait an asleep agent's row says it waits on (D-15, B18):
    /// its first open wait by id, and its deadline.
    pub(crate) fn sleeping_wait_of(&self, agent_id: &str) -> Option<&OwnedWait> {
        self.snapshot
            .ui_state
            .waits
            .open()
            .find(|wait| wait.agent() == Some(agent_id))
    }

    /// The line under the row of sleeping agent `agent_id` (D-15, B18): its
    /// first open wait, with the code host's reference for a pull request
    /// or CI target.
    pub(crate) fn wait_line_of(&self, agent_id: &str) -> Option<crate::waits::WaitLine> {
        let wait = self.sleeping_wait_of(agent_id)?;
        Some(crate::waits::WaitLine {
            target: wait.target.clone(),
            until_unix_ms: wait.until_unix_ms,
            reference: wait
                .project
                .as_deref()
                .and_then(|project| self.wait_reference(&wait.device, project, &wait.target)),
            unread: self.memory_unread(wait),
            last_run: self.agent_last_run(&wait.id),
            run_short: match &wait.target {
                WaitTarget::Run(ask) => Some(ask.short()),
                _ => None,
            },
        })
    }

    /// Lays the wait line on each sleeping row: the open wait of the live
    /// registration in its pane.
    pub(super) fn lay_wait_lines(&self, agents: &mut [crate::model::SidebarAgentSnapshot]) {
        if self.snapshot.ui_state.waits.agents_open().next().is_none() {
            return;
        }
        let Ok(ledger) = self.delivery_ledger.as_ref() else {
            return;
        };
        for agent in agents {
            let Some(sleep) = agent.sleep.as_mut() else {
                continue;
            };
            sleep.wait = ledger
                .agents
                .iter()
                .rev()
                .find(|record| !record.ended && record.actor.pane_id == agent.pane_id)
                .and_then(|record| self.wait_line_of(&record.id));
        }
    }

    /// Asks agent `agent` to sleep at its next rest for wait `id` (D-09):
    /// never an open mission's Conductor, which waits through its waiting
    /// nodes, as a report never marks one.
    fn mark_wait_sleep(&mut self, agent: &str, id: &str) {
        if self.missions.book.conducts_open(agent) {
            return;
        }
        let origin = super::agent_sleep::missions::Origin::Wait {
            wait: id.to_owned(),
        };
        if super::agent_sleep::missions::SleepMark::ask(
            &mut self.missions.sleep_marks,
            agent,
            origin,
        ) {
            crate::diagnostic!(json!({
                "component": "agent_sleep", "kind": "agent_sleep.wait_marked",
                "agent_id": agent, "wait": id,
            }));
        }
    }

    /// Drops the sleep mark wait `id` gave agent `agent`: the wait ended or
    /// was cancelled.
    fn unmark_wait_sleep(&mut self, agent: &str, id: &str) {
        self.missions.sleep_marks.retain(|mark| {
            !(mark.agent_id == agent
                && matches!(&mark.origin, super::agent_sleep::missions::Origin::Wait { wait } if wait == id))
        });
    }

    /// Marks each awake agent with an open wait and no mark (D-09): after a
    /// restart, since the marks are memory only, and on the wait clock, since
    /// a mark is spent once its agent slept and one wait's end drops the
    /// mark another open wait of the same agent still needs.
    pub(super) fn mark_waiting_agents(&mut self) {
        let waiting: BTreeSet<String> = self
            .snapshot
            .ui_state
            .waits
            .agents_open()
            .filter_map(|wait| wait.agent().map(str::to_owned))
            .collect();
        self.missions
            .wait_marks_refused
            .retain(|agent| waiting.contains(agent));
        if self.snapshot.ui_state.agent_sleep_after_hours.is_none() {
            // Sleep is off: the sleep pass would drop every mark.
            return;
        }
        let ledger = self
            .delivery_ledger
            .as_ref()
            .ok()
            .map(std::sync::Arc::clone);
        let open: Vec<(String, String)> = self
            .snapshot
            .ui_state
            .waits
            .agents_open()
            .filter_map(|wait| Some((wait.agent()?.to_owned(), wait.id.clone())))
            .filter(|(agent, _)| {
                !self.missions.wait_marks_refused.contains(agent)
                    && !self
                        .missions
                        .sleep_marks
                        .iter()
                        .any(|mark| mark.agent_id == *agent)
            })
            .collect();
        for (agent, id) in open {
            let asleep = ledger.as_ref().is_some_and(|ledger| {
                ledger
                    .agents
                    .iter()
                    .find(|record| record.id == agent && !record.ended)
                    .is_some_and(|record| self.asleep_route(&record.actor).is_some())
            });
            if !asleep {
                self.mark_wait_sleep(&agent, &id);
            }
        }
    }

    /// The notices of agents' ended waits, one news cell each for its
    /// agent (B17): its first line the target and the outcome.
    pub(super) fn wait_cells(
        &self,
        ledger: Option<&crate::delivery::ledger::Ledger>,
    ) -> Vec<super::status_cells::Addressed> {
        self.snapshot
            .ui_state
            .waits
            .waits
            .iter()
            .filter_map(|wait| {
                let ended = wait.ended.as_ref()?;
                let WaitOwner::Agent {
                    agent_id,
                    actor: asked_from,
                } = &wait.owner
                else {
                    return None;
                };
                let actor = ledger
                    .and_then(|ledger| {
                        ledger
                            .agents
                            .iter()
                            .find(|record| record.id == *agent_id && !record.ended)
                    })
                    .map_or_else(|| asked_from.clone(), |record| record.actor.clone());
                Some(super::status_cells::Addressed {
                    recipient: agent_id.clone(),
                    actor: Some(actor),
                    cell: super::status_cells::Cell {
                        subject: wait_subject(&wait.id),
                        line: format!(
                            "{} ({}).\nYour wait ended; `hide wait list` shows any others.",
                            ended.outcome.sentence(&wait.target),
                            wait.id
                        ),
                        news: true,
                        revision: ended.seq,
                        episode: ended.seq,
                        mid_turn: false,
                    },
                })
            })
            .collect()
    }

    /// Lets go of the ended waits whose notice `recipient` was just given.
    pub(super) fn drop_seen_wait_notices(&mut self, recipient: &str, subjects: &[&str]) {
        let before = self.snapshot.ui_state.waits.waits.len();
        self.snapshot.ui_state.waits.waits.retain(|wait| {
            wait.open()
                || wait.agent() != Some(recipient)
                || !subjects.contains(&wait_subject(&wait.id).as_str())
        });
        if self.snapshot.ui_state.waits.waits.len() != before {
            self.persist_ui_state();
        }
    }

    /// The agents with an ended wait's notice they have not seen, each with
    /// the newest such notice's revision: a notice wakes its sleeping agent
    /// as a worker's cell does (`worker_cells_unseen`).
    pub(super) fn wait_notices_unseen(
        &self,
        seen: &std::collections::BTreeMap<String, std::collections::BTreeMap<String, u64>>,
    ) -> Vec<(String, Actor, u64)> {
        let ledger = self.delivery_ledger.as_ref().ok();
        let mut newest: std::collections::BTreeMap<String, (Actor, u64)> =
            std::collections::BTreeMap::new();
        for wait in &self.snapshot.ui_state.waits.waits {
            let (Some(ended), Some(agent_id)) = (wait.ended.as_ref(), wait.agent()) else {
                continue;
            };
            let looked = seen
                .get(agent_id)
                .and_then(|seen| seen.get(&wait_subject(&wait.id)))
                .copied()
                .unwrap_or(0);
            if ended.seq <= looked {
                continue;
            }
            let Some(actor) = ledger.and_then(|ledger| {
                ledger
                    .agents
                    .iter()
                    .find(|record| record.id == agent_id && !record.ended)
                    .map(|record| record.actor.clone())
            }) else {
                continue;
            };
            let entry = newest.entry(agent_id.to_owned()).or_insert((actor, 0));
            entry.1 = entry.1.max(ended.seq);
        }
        newest
            .into_iter()
            .map(|(agent, (actor, revision))| (agent, actor, revision))
            .collect()
    }
}
