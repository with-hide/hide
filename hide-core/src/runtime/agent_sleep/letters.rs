//! Letters to sleeping agents (PRD mission-worker-sleep): the letters that
//! wake their recipient (`Ledger::wakes`: every kind but `progress`), and
//! the senders of the letters a failed wake leaves waiting (PRD
//! letters-missions-simplify B6: the letter stays pending until its agent is
//! back or ends). Everything here is
//! memory beside the sleep records and the published ledger, so a restart
//! rebuilds it from them; the wakes themselves are the sleep owner's own
//! (`begin_agent_wake`, `begin_dormant_wake`), and Hide's letter to a sender
//! goes out on its own thread.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use serde_json::json;

use super::super::Runtime;
use super::super::delivery::Observation;
use crate::agent_sleep::{DormantPhase, SleepId, SleepPhase, WakeMode};
use crate::delivery::Actor;
use crate::delivery::doorbell::Turn;
use crate::delivery::ledger::{Ledger, State};

/// Letter wakes of agents that sleep in their pane running at once (D-14).
/// A sleep that closes its pane shares the dormant transitions' own four.
pub(in crate::runtime) const MAX_LETTER_WAKES: usize = 4;

/// The Hide role that tells a sender its letter's recipient could not be
/// woken (D-16).
pub(crate) const WAKE_ROLE: &str = "wake";

/// The letter wakes a sleeper gets in a row while each fails for a cause
/// that can pass: a letter has as many tries to reach its agent by a wake
/// as by a bell. The wait before the second is a refused bell's, doubled
/// before the third, since the same refusals of a pane's input (a device's
/// node that could not hold it, a busy node) pass in seconds for both.
pub(in crate::runtime) const WAKE_TRIES: u8 = crate::delivery::ledger::BELLS;

/// How long a letter waits before the wake after its `started`th try in a
/// row, refused for a cause that can pass.
pub(in crate::runtime) fn wake_retry_ms(started: u8) -> u64 {
    crate::delivery::doorbell::RETRY_FIRST_MS << started.saturating_sub(1).min(4)
}

/// Why no turn of a Hide Bot thread starts for its letters: its saved words
/// could not be read (`Runtime::desk_letters_unread`), the code its log line
/// has too.
pub(in crate::runtime) const THREAD_UNREADABLE: &str = "desk.thread_unreadable";

/// Where an asleep recipient sleeps: in its pane, or as a dormant
/// conversation whose pane was closed.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(in crate::runtime) enum Route {
    Pane(String),
    Dormant(SleepId),
}

/// Where a sleep stands, as a letter sees it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::runtime) enum Stage {
    /// Its end runs; the agent may still be running.
    Ending,
    Sleeping,
    Waking,
    Failed(String),
}

impl Stage {
    fn of_pane(record: &crate::agent_sleep::SleepRecord) -> Self {
        match record.phase {
            SleepPhase::Ending => Self::Ending,
            SleepPhase::Sleeping => Self::Sleeping,
            SleepPhase::Waking => Self::Waking,
            SleepPhase::Failed => Self::Failed(
                record
                    .reason
                    .clone()
                    .unwrap_or_else(|| crate::agent_sleep_engine::WAKE_NOT_READY.to_owned()),
            ),
        }
    }

    fn of_dormant(record: &crate::agent_sleep::DormantRecord) -> Self {
        match record.phase {
            DormantPhase::SavingClose
            | DormantPhase::SavingCloseReady
            | DormantPhase::Closing
            | DormantPhase::CloseUnknown => Self::Ending,
            DormantPhase::Sleeping => Self::Sleeping,
            DormantPhase::SavingWake
            | DormantPhase::Creating
            | DormantPhase::SavingStart
            | DormantPhase::Starting
            | DormantPhase::WakeUnknown
            | DormantPhase::Woken => Self::Waking,
            DormantPhase::Failed => Self::Failed(
                record
                    .reason
                    .clone()
                    .unwrap_or_else(|| crate::agent_sleep_engine::WAKE_NOT_READY.to_owned()),
            ),
        }
    }
}

/// The letter wakes one sleeper had in a row, and when the next may start
/// after a passing failure.
#[derive(Clone, Copy, Debug, Default)]
struct Tries {
    started: u8,
    retry_at_unix_ms: Option<u64>,
}

/// A letter a failed wake left waiting, while it waits.
#[derive(Clone, Debug)]
struct Failure {
    reason: String,
    /// Hide's letter to the sender is on its way or was sent.
    noted: bool,
}

#[derive(Default)]
pub(in crate::runtime) struct LetterWakes {
    /// Something that can move a letter wake changed: a published ledger or
    /// a sleep's stage. The coordinator's tick looks only then.
    dirty: bool,
    /// Sleepers a letter that wakes them waits on, in the order the
    /// first such letter arrived (B4).
    queue: VecDeque<Route>,
    /// Wakes a letter started that have not woken or failed yet.
    running: BTreeSet<Route>,
    /// Letters a failed wake left waiting, by id (D-16): they wake no one
    /// again, and the next letter that wakes tries the wake once more.
    failed: BTreeMap<String, Failure>,
    /// Letters whose wake started, by id, with when: each wakes its
    /// recipient once, so a letter nobody takes in cannot wake the agent
    /// after every sleep. Memory only, bounded by the ledger's pending
    /// letters; a restart lets each wake once more.
    woke: BTreeMap<String, u64>,
    /// The letter wakes each sleeper had in a row: a wake that typed
    /// nothing for a cause that can pass is asked again after a wait rather
    /// than failing its letters, up to `WAKE_TRIES` (with-hide/hide-private#660,
    /// #675). One per sleeper a wake runs or waits for, forgotten once it is
    /// back or its letters fail.
    tries: BTreeMap<Route, Tries>,
    /// Sleepers whose last wake failed for a cause that can pass
    /// (`WakeOutcome::Failed::passing`), told by the wake's answer.
    passing: BTreeSet<Route>,
    /// The newest status cell each sleeping worker was woken for, by
    /// registration (`Runtime::worker_cells_unseen`), once its wake woke it
    /// or failed for good: a cell wakes its worker once, as a letter does.
    /// Memory only, bounded by the workers with a cell; a restart lets each
    /// wake once more.
    cells_woke: BTreeMap<String, u64>,
    /// The wakes a worker's cell started that have not woken or failed for
    /// good yet: the worker's registration and the cell's revision. A wake
    /// that fails for a cause that can pass is asked again; one that fails
    /// for good leaves the worker's node a raise for its Conductor.
    cell_wakes: BTreeMap<Route, (String, u64)>,
}

impl LetterWakes {
    pub(in crate::runtime) fn touch(&mut self) {
        self.dirty = true;
    }

    /// The wake of the agent asleep in `pane` failed; `passing` says it
    /// typed nothing for a cause that can pass.
    pub(in crate::runtime) fn failed_wake(&mut self, pane: &str, passing: bool) {
        let route = Route::Pane(pane.to_owned());
        if passing {
            self.passing.insert(route);
        } else {
            self.passing.remove(&route);
        }
    }

    /// Whether a wake that waits after a passing failure may start now.
    fn retry_due(&self, now: u64) -> bool {
        self.tries
            .values()
            .any(|tries| tries.retry_at_unix_ms.is_some_and(|at| at <= now))
    }

    /// Ends the waits whose time has come: the pass that reads them starts
    /// their wakes, and one it cannot start yet (four already run, no
    /// connection) waits for the move that frees it, as any queued wake
    /// does, rather than bringing a pass every tick.
    fn end_due_waits(&mut self, now: u64) {
        for tries in self.tries.values_mut() {
            if tries.retry_at_unix_ms.is_some_and(|at| at <= now) {
                tries.retry_at_unix_ms = None;
            }
        }
    }

    /// Whether `route`'s next wake still waits after a passing failure.
    fn retry_waits(&self, route: &Route, now: u64) -> bool {
        self.tries
            .get(route)
            .and_then(|tries| tries.retry_at_unix_ms)
            .is_some_and(|at| now < at)
    }
}

#[cfg(test)]
impl Runtime {
    pub(in crate::runtime) fn letter_wakes_running(&self) -> usize {
        self.letter_wakes.running.len()
    }

    /// Lets every letter wake that waits after a passing failure start now,
    /// as its wait passing would.
    pub(in crate::runtime) fn letter_wake_retries_due(&mut self) {
        for tries in self.letter_wakes.tries.values_mut() {
            if tries.retry_at_unix_ms.is_some() {
                tries.retry_at_unix_ms = Some(0);
            }
        }
    }
}

impl Runtime {
    /// Where `actor` sleeps and how far its sleep stands, if Hide put it to
    /// sleep: its pane's record for the same session, or the dormant record
    /// that holds its registration.
    pub(in crate::runtime) fn asleep_route(&self, actor: &Actor) -> Option<(Route, Stage)> {
        let store = &self.snapshot.ui_state.agent_sleep;
        if let Some(record) = store.records.get(&actor.pane_id)
            && crate::address::pane_device(&actor.pane_id).unwrap_or(self.node.as_str())
                == actor.device_id
            && crate::engine::tokens::session_holds(
                record.session_digest().as_deref(),
                actor.session.as_deref(),
            )
        {
            return Some((Route::Pane(actor.pane_id.clone()), Stage::of_pane(record)));
        }
        store.dormant.iter().find_map(|(id, record)| {
            record
                .registration
                .as_ref()
                .filter(|registration| registration.actor.same_identity(actor))
                .map(|_| (Route::Dormant(id.clone()), Stage::of_dormant(record)))
        })
    }

    /// The live registrations whose agent Hide holds asleep now: put to
    /// sleep, waking, or not reopened, in its pane or with its pane closed
    /// (`asleep_route`), those whose pane was closed for Reopen closed
    /// (`closed_registrations.rs`), and those whose agent moved its
    /// conversation to its own background session (`in_background`). One
    /// whose end still runs is not asleep: its agent runs until the end
    /// lands. The one source `hide agent list`, `hide agent show` and
    /// `hide ps` read a registration's life from (`coordination::life`), and
    /// a mission's map for its workers. With no sleep record, nothing closed
    /// and no agent in its background, no registration is looked at.
    pub(crate) fn sleeping_registrations<'a>(
        &self,
        records: impl IntoIterator<Item = &'a crate::coordination::AgentRecord>,
    ) -> crate::coordination::RegistrationFacts {
        let mut facts = crate::coordination::RegistrationFacts::default();
        let closed = self.closed_registration_ids();
        let store = &self.snapshot.ui_state.agent_sleep;
        let sleep = !store.records.is_empty() || !store.dormant.is_empty();
        if !sleep && closed.is_empty() && self.agents_in_background.is_empty() {
            return facts;
        }
        for record in records.into_iter().filter(|record| !record.ended) {
            if sleep
                && self
                    .asleep_route(&record.actor)
                    .is_some_and(|(_, stage)| stage != Stage::Ending)
            {
                facts.asleep.insert(record.id.clone());
            } else if closed.contains(&record.id) {
                facts.closed.insert(record.id.clone());
            } else if self.in_background(&record.actor) {
                facts.background.insert(record.id.clone());
            }
        }
        facts
    }

    /// [`Self::sleeping_registrations`] as an answer about any registration
    /// says it, with the Hide Bot threads that sleep, which are no mission's
    /// workers: what `hide ps` answers from, and `registration_facts`.
    pub(crate) fn answered_registrations(
        &self,
        records: &[crate::coordination::AgentRecord],
    ) -> crate::coordination::RegistrationFacts {
        let mut facts = self.sleeping_registrations(records);
        let threads = records
            .iter()
            .filter(|record| !record.ended && self.desk_thread_asleep(&record.actor));
        facts.asleep.extend(threads.map(|record| record.id.clone()));
        facts
    }

    /// [`Self::answered_registrations`] with the profile each live agent
    /// runs with (`Runtime::registration_profiles`): what `hide agent list`
    /// and `hide agent show` answer from.
    pub(crate) fn registration_facts(
        &self,
        records: &[crate::coordination::AgentRecord],
    ) -> crate::coordination::RegistrationFacts {
        crate::coordination::RegistrationFacts {
            profiles: self.registration_profiles(records),
            ..self.answered_registrations(records)
        }
    }

    /// The registered agent a letter to `target` reaches while it sleeps:
    /// named by its registration's id or name, or by the pane it sleeps in
    /// (B1). The target stands for a recipient that admits no bell.
    pub(in crate::runtime) fn sleeping_target(
        &self,
        ledger: &Ledger,
        registered: Option<&Actor>,
        pane: &str,
    ) -> Option<Observation> {
        let actor = registered
            .filter(|actor| self.asleep_route(actor).is_some())
            .or_else(|| {
                ledger
                    .agents
                    .iter()
                    .filter(|record| !record.ended && record.actor.pane_id == pane)
                    .map(|record| &record.actor)
                    .find(|actor| self.asleep_route(actor).is_some())
            })?;
        Some(asleep_observation(actor.clone()))
    }

    /// Whether `actor` is a recipient a letter may still be sent to at the
    /// store's commit: the agent in its pane now, the same agent asleep, or
    /// closed for Reopen closed (`closed_registrations.rs`).
    pub(crate) fn delivery_recipient_current(&self, actor: &Actor) -> bool {
        self.delivery_identity_current(actor)
            || self.asleep_route(actor).is_some()
            || self.reopen_holds_actor(actor)
    }

    /// Settles the letter wakes when something moved (B2, B4, B6, B7): the
    /// wakes that ended, the sleepers a letter that wakes them waits on,
    /// and as many queued wakes as the caps allow. Run by the coordinator's
    /// tick; a tick with nothing moved is one flag test.
    pub(crate) fn drive_letter_wakes(&mut self) -> bool {
        let now = crate::runtime::unix_milliseconds();
        if !(self.letter_wakes.dirty || self.letter_wakes.retry_due(now)) {
            return false;
        }
        let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone) else {
            return false;
        };
        self.letter_wakes.dirty = false;
        self.letter_wakes.end_due_waits(now);
        let store = &self.snapshot.ui_state.agent_sleep;
        if store.records.is_empty()
            && store.dormant.is_empty()
            && self.letter_wakes.running.is_empty()
            && self.letter_wakes.failed.is_empty()
        {
            // Nothing sleeps and nothing is owed: no letter to look at.
            self.letter_wakes.queue.clear();
            self.letter_wakes.tries.clear();
            self.letter_wakes.passing.clear();
            return false;
        }
        let mut changed = false;
        for route in std::mem::take(&mut self.letter_wakes.running) {
            match self.route_stage(&route) {
                // Woke: the delivery's own bell carries the letters on.
                None => {
                    self.letter_wakes.tries.remove(&route);
                    self.cell_wake_ended(&route);
                }
                Some(Stage::Waking | Stage::Ending) => {
                    self.letter_wakes.running.insert(route);
                }
                Some(Stage::Failed(reason)) => self.wake_failed(&ledger, route, &reason, now),
                // A restart read the wake as asleep again: it waits its turn.
                Some(Stage::Sleeping) if !self.letter_wakes.queue.contains(&route) => {
                    self.letter_wakes.queue.push_back(route);
                }
                Some(Stage::Sleeping) => {}
            }
        }
        let waiting = ledger
            .letters
            .iter()
            .filter(|letter| {
                letter.state == State::Pending
                    && self.letter_wakes_recipient(&ledger, letter).is_ok()
                    && !self.letter_wakes.failed.contains_key(&letter.id)
                    // A letter that already woke its recipient once waits for
                    // it to look, as one to an awake agent; any still-pending
                    // letter (including one whose hook timed out after a pull)
                    // wakes it until confirmed.
                    && !self.letter_wakes.woke.contains_key(&letter.id)
                    // The operator stopped its mission: it sleeps on, and the
                    // letter wakes it once the mission goes on.
                    && !self.halt_holds(&letter.recipient)
            })
            .filter_map(|letter| self.asleep_route(&letter.recipient))
            .filter(|(_, stage)| matches!(stage, Stage::Sleeping | Stage::Failed(_)))
            .map(|(route, _)| route)
            .collect::<Vec<_>>();
        // A worker's new status cell wakes it as a `request` did before it
        // was a cell (`Runtime::worker_cells_unseen`).
        let cells = self.worker_cells_unseen();
        self.letter_wakes
            .cells_woke
            .retain(|agent, _| cells.iter().any(|(of, ..)| of == agent));
        let mut cell_routes: BTreeMap<Route, (String, u64)> = BTreeMap::new();
        for (agent, actor, revision) in cells {
            if self.letter_wakes.cells_woke.get(&agent) >= Some(&revision) {
                continue;
            }
            if let Some((route, Stage::Sleeping | Stage::Failed(_))) = self.asleep_route(&actor) {
                cell_routes.insert(route, (agent, revision));
            }
        }
        let mut waiting = waiting;
        waiting.extend(cell_routes.keys().cloned());
        for route in &waiting {
            if !self.letter_wakes.running.contains(route)
                && !self.letter_wakes.queue.contains(route)
            {
                self.letter_wakes.queue.push_back(route.clone());
            }
        }
        let queue = std::mem::take(&mut self.letter_wakes.queue);
        for route in queue {
            // Its letters were taken in, cancelled or failed meanwhile.
            if !waiting.contains(&route) {
                continue;
            }
            match self.route_stage(&route) {
                Some(Stage::Sleeping | Stage::Failed(_)) => {}
                // Woken by a visit or the menu, or gone: nothing to start.
                Some(Stage::Waking) | None => continue,
                Some(Stage::Ending) => {
                    self.letter_wakes.queue.push_back(route);
                    continue;
                }
            }
            if self.letter_wakes.retry_waits(&route, now) || !self.letter_wake_admitted(&route) {
                self.letter_wakes.queue.push_back(route);
                continue;
            }
            if let Some(cell) = cell_routes.get(&route) {
                self.letter_wakes
                    .cell_wakes
                    .insert(route.clone(), cell.clone());
            }
            changed |= self.start_letter_wake(&ledger, route.clone(), now);
            // Awake already: the wake ran to its end in the start.
            if self.route_stage(&route).is_none() {
                self.cell_wake_ended(&route);
            }
        }
        // A sleeper whose wake neither runs nor waits needs no count.
        let wakes = &mut self.letter_wakes;
        let (running, queue) = (&wakes.running, &wakes.queue);
        wakes
            .cell_wakes
            .retain(|route, _| running.contains(route) || queue.contains(route));
        let (running, queue) = (&wakes.running, &wakes.queue);
        wakes
            .tries
            .retain(|route, _| running.contains(route) || queue.contains(route));
        wakes
            .passing
            .retain(|route| running.contains(route) || queue.contains(route));
        self.forget_failures(&ledger);
        self.note_failed_letters(&ledger);
        changed
    }

    /// The wake a worker's cell started on `route` woke it: the cell does not
    /// wake it again.
    fn cell_wake_ended(&mut self, route: &Route) {
        if let Some((agent, revision)) = self.letter_wakes.cell_wakes.remove(route) {
            self.letter_wakes.cells_woke.insert(agent, revision);
        }
    }

    /// The wake a cell of worker `agent` started failed for good: each node
    /// whose fix the cell carries is raised to its Conductor
    /// (`AttentionReason::WakeRefused`), whose cell says Hide could not wake
    /// the worker, so the failure reaches who can act on it (engineering #10).
    fn cell_wake_failed(&mut self, agent: &str, reason: &str) {
        let now = crate::runtime::unix_milliseconds();
        let mut raised = Vec::new();
        for mission in &mut self.missions.book.missions {
            let nodes: Vec<(String, Option<u32>)> = mission
                .wakes
                .iter()
                .filter(|wake| wake.to.as_deref() == Some(agent))
                .map(|wake| (wake.node.clone(), wake.pr))
                .collect();
            for (node, pr) in nodes {
                let events = crate::runtime::mission_health::raise(
                    mission,
                    &node,
                    crate::missions::AttentionReason::WakeRefused,
                    pr,
                    now,
                );
                if !events.is_empty() {
                    raised.push((mission.id.clone(), events));
                }
            }
        }
        crate::diagnostic!(json!({
            "component": "agent_sleep", "kind": "agent_sleep.cell_wake_failed",
            "agent_id": agent, "reason": reason, "raised": raised.len(),
        }));
        if raised.is_empty() {
            return;
        }
        for (mission, events) in raised {
            self.record_mission_events(&mission, events);
        }
        self.save_missions();
    }

    fn route_stage(&self, route: &Route) -> Option<Stage> {
        let store = &self.snapshot.ui_state.agent_sleep;
        match route {
            Route::Pane(pane) => store.records.get(pane).map(Stage::of_pane),
            Route::Dormant(id) => store.dormant.get(id).map(Stage::of_dormant),
        }
    }

    /// Whether another letter wake of this route's kind may start now.
    fn letter_wake_admitted(&self, route: &Route) -> bool {
        match route {
            Route::Pane(_) => {
                self.letter_wakes
                    .running
                    .iter()
                    .filter(|route| matches!(route, Route::Pane(_)))
                    .count()
                    < MAX_LETTER_WAKES
            }
            Route::Dormant(_) => self
                .snapshot
                .ui_state
                .agent_sleep
                .admit_dormant_transition()
                .is_ok(),
        }
    }

    /// Starts one letter wake: the conversation resumed in place, the screen
    /// left as it is (B5, D-15). A wake that fails before it starts is
    /// judged as any failed wake (`wake_failed`).
    fn start_letter_wake(&mut self, ledger: &Ledger, route: Route, now: u64) -> bool {
        // Read before the wake, which may take the record with it.
        let letters = self.route_letters(ledger, &route);
        let changed = match &route {
            // No connection to wake it on, a terminal the engine could not
            // restore, or an end nobody could read yet: no wake is tried, so
            // its letters wait rather than fail with an earlier wake's reason.
            Route::Pane(pane)
                if self.failed_terminal_id(pane).is_some()
                    || self.sleep_target(pane).is_none()
                    || self
                        .snapshot
                        .ui_state
                        .agent_sleep
                        .records
                        .get(pane)
                        .is_some_and(|record| record.end_unread) =>
            {
                self.letter_wakes.queue.push_back(route);
                return false;
            }
            Route::Pane(pane) => {
                let tries = self.letter_wakes.tries.entry(route.clone()).or_default();
                tries.started = tries.started.saturating_add(1);
                self.begin_agent_wake(pane, WakeMode::Resume, "letter")
            }
            Route::Dormant(id) => match self.begin_dormant_wake(id, "letter") {
                Ok(started) => started,
                // A busy checkout, a spent transition budget or a close not
                // yet confirmed passes: the wake waits its turn.
                Err(refusal)
                    if matches!(
                        refusal.code,
                        "agent_sleep.admission_refused" | "agent_sleep.wake_refused"
                    ) =>
                {
                    self.letter_wakes.queue.push_back(route);
                    return false;
                }
                Err(refusal) => {
                    let reason = refusal.code.to_owned();
                    self.fail_letters(ledger, &route, &reason);
                    return true;
                }
            },
        };
        match self.route_stage(&route) {
            Some(Stage::Waking) => {
                self.mark_woken(letters);
                self.letter_wakes.running.insert(route);
            }
            Some(Stage::Failed(reason)) => self.wake_failed(ledger, route, &reason, now),
            // No connection to wake it on yet: it waits for the next move.
            Some(Stage::Sleeping | Stage::Ending) => self.letter_wakes.queue.push_back(route),
            // Awake already: the wake ran to its end in the start.
            None => self.mark_woken(letters),
        }
        changed
    }

    fn mark_woken(&mut self, letters: Vec<String>) {
        let now = crate::runtime::unix_milliseconds();
        for id in letters {
            self.letter_wakes.woke.entry(id).or_insert(now);
        }
    }

    /// `route`'s letter wake failed. One that typed nothing for a cause that
    /// can pass, before the sleeper's `WAKE_TRIES`th wake in a row, is asked
    /// again after 5 s, then 10 s: its letters wait, and wake their
    /// recipient as if they had not yet (with-hide/hide-private#660, #675).
    /// Any other leaves the letters waiting at once, and their senders are
    /// told.
    fn wake_failed(&mut self, ledger: &Ledger, route: Route, reason: &str, now: u64) {
        let passing = self.letter_wakes.passing.remove(&route);
        let started = self
            .letter_wakes
            .tries
            .get(&route)
            .map_or(0, |tries| tries.started);
        if !passing || started >= WAKE_TRIES {
            self.letter_wakes.tries.remove(&route);
            self.fail_letters(ledger, &route, reason);
            return;
        }
        let wait = wake_retry_ms(started);
        crate::diagnostic!(json!({
            "component": "agent_sleep",
            "kind": "agent_sleep.letter_wake_retry",
            "route": format!("{route:?}"),
            "reason": reason,
            "wakes": started,
            "retry_in_ms": wait,
        }));
        for id in self.route_letters(ledger, &route) {
            self.letter_wakes.woke.remove(&id);
        }
        self.letter_wakes
            .tries
            .entry(route.clone())
            .or_default()
            .retry_at_unix_ms = Some(now.saturating_add(wait));
        if !self.letter_wakes.queue.contains(&route) {
            self.letter_wakes.queue.push_back(route);
        }
    }

    /// Leaves the letters waiting on `route`'s wake
    /// pending with no wake of their own (D-16); a later one tries the wake
    /// again, and its bells bring every letter once the agent is back.
    fn fail_letters(&mut self, ledger: &Ledger, route: &Route, reason: &str) {
        if let Some((agent, revision)) = self.letter_wakes.cell_wakes.remove(route) {
            self.letter_wakes.cells_woke.insert(agent.clone(), revision);
            self.cell_wake_failed(&agent, reason);
        }
        let letters = self.route_letters(ledger, route);
        crate::diagnostic!(json!({
            "component": "agent_sleep",
            "kind": "agent_sleep.letter_wake_failed",
            "route": format!("{route:?}"),
            "reason": reason,
            "letters": letters,
        }));
        self.letters_unwoken(letters, reason);
    }

    /// Letters `ids` started no turn of their recipient, for `reason`: they
    /// stay pending, and a pass tells each one's sender once
    /// (`note_failed_letters`).
    pub(in crate::runtime) fn letters_unwoken(&mut self, ids: Vec<String>, reason: &str) {
        for id in ids {
            self.letter_wakes.failed.entry(id).or_insert(Failure {
                reason: reason.to_owned(),
                noted: false,
            });
        }
    }

    /// The pending letters that wake the agent asleep on `route` (`Ledger::wakes`).
    fn route_letters(&self, ledger: &Ledger, route: &Route) -> Vec<String> {
        ledger
            .letters
            .iter()
            .filter(|letter| {
                letter.state == State::Pending
                    && self.letter_wakes_recipient(ledger, letter).is_ok()
                    && self
                        .asleep_route(&letter.recipient)
                        .is_some_and(|(sleeps, _)| sleeps == *route)
            })
            .map(|letter| letter.id.clone())
            .collect()
    }

    /// The letters a failed wake left waiting, each with its wake's reason.
    #[cfg(test)]
    pub(crate) fn letter_wake_failures(&self) -> BTreeMap<String, String> {
        self.letter_wakes
            .failed
            .iter()
            .map(|(id, failure)| (id.clone(), failure.reason.clone()))
            .collect()
    }

    /// Keeps the failures and the wakes of letters still pending.
    fn forget_failures(&mut self, ledger: &Ledger) {
        if !self.letter_wakes.woke.is_empty() {
            let woke = &self.letter_wakes.woke;
            let pending = ledger
                .letters
                .iter()
                .filter(|letter| letter.state == State::Pending && woke.contains_key(&letter.id))
                .map(|letter| letter.id.clone())
                .collect::<BTreeSet<_>>();
            self.letter_wakes.woke.retain(|id, _| pending.contains(id));
        }
        self.letter_wakes.failed.retain(|id, _| {
            ledger
                .letters
                .iter()
                .find(|letter| &letter.id == id)
                .is_some_and(|letter| letter.state == State::Pending)
        });
    }

    /// Tells each sender whose letter a failed wake left waiting who was not
    /// woken and why, once: a pane agent, awake or asleep, or a Hide Bot
    /// thread, which reads the cell with its next turn. Hide's other
    /// identities and the operator's own read no cells.
    fn note_failed_letters(&mut self, ledger: &Ledger) {
        let mut notes = Vec::new();
        let due = self
            .letter_wakes
            .failed
            .iter_mut()
            .filter(|(_, failure)| !failure.noted)
            .filter_map(|(id, failure)| {
                let letter = ledger.letters.iter().find(|letter| &letter.id == id)?;
                failure.noted = true;
                Some((id.clone(), failure.reason.clone(), letter))
            })
            .collect::<Vec<_>>();
        for (id, reason, letter) in due {
            let sender = &letter.sender;
            let thread = self
                .conductor_thread(sender)
                .is_some_and(|number| self.desk_conducts(number));
            if sender.code_owned() && !thread {
                continue;
            }
            let reached = thread
                || self
                    .delivery_observations
                    .get(&sender.pane_id)
                    .is_some_and(|observation| observation.actor.same_identity(sender))
                || self.asleep_route(sender).is_some();
            if !reached {
                crate::diagnostic!(json!({
                    "component": "agent_sleep", "kind": "agent_sleep.wake_note_unsent",
                    "letter_id": id, "code": "sender_unavailable",
                }));
                continue;
            }
            notes.push((
                id.clone(),
                sender.clone(),
                super::super::status_cells::letter_subject(&id),
                note_body(&letter.recipient.name, &letter.kind, &id, &reason),
            ));
        }
        let now = crate::runtime::unix_milliseconds();
        for (id, sender, subject, body) in notes {
            // Refused for room: the note stays owed and the next pass tries.
            // News, posted once (its record says it went) and gone once
            // given: the moment it was found is the fact.
            if self.post_status(&sender, subject, body, true, now).is_err()
                && let Some(failure) = self.letter_wakes.failed.get_mut(&id)
            {
                failure.noted = false;
                self.letter_wakes.touch();
            }
        }
    }
}

/// A sleeping recipient as a letter's target: its registered identity, with
/// no terminal and no turn, so no bell is ever judged from it.
pub(in crate::runtime) fn asleep_observation(actor: Actor) -> Observation {
    let raw_pane_id = crate::address::pane_of(&actor.pane_id, &actor.device_id)
        .unwrap_or(&actor.pane_id)
        .to_owned();
    Observation {
        actor,
        raw_pane_id,
        observed_since_unix_ms: 0,
        terminal_id: None,
        status: crate::agent_state::agent_turn::Screen::asleep(),
        telemetry_stale: true,
        state_change_seq: None,
        engine: None,
        status_changed_at_unix_ms: 0,
        last_input_at_unix_ms: 0,
        last_submit_at_unix_ms: 0,
        released_input_at_unix_ms: 0,
        input_generation: 0,
        pane_send_generation: None,
        answered_at_unix_ms: 0,
        observed_at_unix_ms: 0,
        hook_submit_at_unix_ms: 0,
        hide_typings: 0,
        submitted: None,
        at_work: None,
        writes_in_flight: 0,
        session: None,
        session_value: None,
        thread: None,
        host_scope: None,
        turn: Turn::NotReported,
        projected: None,
        observed_generation: 0,
        unreadable: None,
    }
}

/// What Hide tells a sender whose letter's recipient could not be woken:
/// who, why in plain words, and what to do.
fn note_body(recipient: &str, kind: &str, letter: &str, reason: &str) -> String {
    let why = match reason {
        crate::agent_sleep_engine::WAKE_FOLDER_MISSING => "its folder no longer exists",
        crate::agent_sleep_engine::WAKE_NOT_RESUMED => "its conversation could not be resumed",
        crate::agent_sleep_engine::WAKE_NOT_STARTED => "its agent did not start",
        crate::agent_sleep_engine::WAKE_NOT_READY => "its agent did not become ready",
        crate::agent_sleep_engine::WAKE_LAUNCH_CHOICE => {
            "the model or effort it was started with is refused"
        }
        THREAD_UNREADABLE => "its saved conversation could not be read",
        _ => "Hide could not wake it",
    };
    let next = match reason {
        // Another letter meets the same file, and costs its sender a turn.
        THREAD_UNREADABLE => format!(
            "Do not send it another letter: cancel this one with `hide letter cancel {letter}`, or tell the operator."
        ),
        _ => format!(
            "Send another letter with a new --intent, of any kind but progress, to try waking {recipient} once more, or give the work to another agent."
        ),
    };
    format!(
        "{recipient} was asleep and could not be woken: {why} ({reason}). Your {kind} letter {letter} waits for it and is handed over once it is back.\n{next}"
    )
}
