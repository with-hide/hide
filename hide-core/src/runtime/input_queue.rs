//! The operator's words held for each pane's agent while it works (PRD
//! desk-queue): where new words go (`input_route`), the line they wait in
//! (`crate::input_queue::Queues`), the press of ■ that stops the agent and
//! the line, and the one place a waiting line is typed, at the rest the
//! doorbell judges for letters (`delivery::doorbell::judge_operator`), before
//! any letter's bell (`Doorbell::pass`).
//!
//! A line is typed as a letter's bell is (`Typed::AtRest`, the engine's
//! letter rule as its last door, D-14) through the one operator write the
//! session input and a phone's reply take (`crate::operator_input::write`),
//! off the lock on a worker, and its answer comes back under a short lock.

use super::*;
use crate::delivery::doorbell::Hold;
use crate::input_queue::{Agent, Failure, InputQueueStore, InterruptStep, Queues, Route, Sent};
use crate::recover::lock;

/// How long a line the pane could not take now waits before it is tried
/// again (the agent moved, the pane's machine did not answer, its file could
/// not be saved).
const RETRY_MS: u64 = 2_000;
/// How many tries a line makes, `RETRY_MS` apart, while the agent's state
/// stays the one the first met it not taking input in: the last pauses it
/// as refused, with its reason and 보내기, which tries it once more.
const NOT_NOW_TRIES: u32 = 15;
/// How long a line waits for the file that marks it on its way to reach the
/// disk before it is typed (D-14): past it, nothing is typed and the line is
/// tried again.
const SAVE_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Default)]
pub(crate) struct InputQueueWork {
    pub(super) queues: Queues,
    store: Option<InputQueueStore>,
    /// Each pane whose line may not be tried before the time given.
    not_before: HashMap<String, u64>,
    /// Each pane whose last try met an agent not taking input now, with the
    /// engine's state it met it in and how many tries met it there: the
    /// next tries leave no record until another outcome, and stop at
    /// `NOT_NOW_TRIES` until that state moves.
    not_now: HashMap<String, (Option<u64>, u32)>,
    /// Each pane whose agent was seen since this run started: one missing
    /// later has left the pane, which pauses its line (D-15); one not seen
    /// yet may be a pane of a machine not read since a restart.
    seen: HashSet<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LinePayload {
    pane_id: String,
    id: u64,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PanePayload {
    pane_id: String,
}

/// ■ under a session's input box: the agent's own interrupt keys, answered
/// on the thread's input as a switch line is.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThreadInterruptPayload {
    pub generation: u64,
    pub pane_id: String,
    pub request_id: String,
}

/// What a screen does with a pane's waiting words.
#[derive(Debug)]
pub(super) enum QueueEvent {
    /// ✕ on a line.
    Remove(LinePayload),
    /// `보내기` on a paused line, while the agent rests.
    Send(LinePayload),
    /// `▶ 이어 보내기`.
    Resume(PanePayload),
    /// `모두 지우기`.
    Clear(PanePayload),
    /// `되돌리기`.
    Restore(PanePayload),
    /// ■ under a session's box.
    Interrupt(ThreadInterruptPayload),
}

impl QueueEvent {
    pub(super) const KINDS: [&'static str; 6] = [
        "input_queue_remove",
        "input_queue_send",
        "input_queue_resume",
        "input_queue_clear",
        "input_queue_restore",
        "session_thread_interrupt",
    ];

    pub(super) fn decode(kind: &str, payload: serde_json::Value) -> Option<Self> {
        fn parse<T: serde::de::DeserializeOwned>(payload: serde_json::Value) -> Option<T> {
            serde_json::from_value(payload).ok()
        }
        Some(match kind {
            "input_queue_remove" => Self::Remove(parse(payload)?),
            "input_queue_send" => Self::Send(parse(payload)?),
            "input_queue_resume" => Self::Resume(parse(payload)?),
            "input_queue_clear" => Self::Clear(parse(payload)?),
            "input_queue_restore" => Self::Restore(parse(payload)?),
            "session_thread_interrupt" => Self::Interrupt(parse(payload)?),
            _ => return None,
        })
    }
}

/// Why ■ typed nothing, the words its screen says (B12).
pub const INTERRUPT_ASKING: &str = "agent_asking";
pub const INTERRUPT_NOT_WORKING: &str = "agent_not_working";
pub const INTERRUPT_UNSUPPORTED: &str = "interrupt_unsupported";

impl Runtime {
    /// The last run's lines and their file, read before the lock.
    pub(crate) fn install_input_queue(&mut self, store: InputQueueStore, queues: Queues) {
        self.input_queue.store = Some(store);
        self.input_queue.queues = queues;
    }

    fn save_input_queue(&self) {
        if let Some(store) = &self.input_queue.store {
            store.save(self.input_queue.queues.clone());
        }
    }

    /// Saves the lines now, with the wait for them to reach the disk; none
    /// for a runtime that keeps no file (a test's).
    pub(super) fn save_input_queue_written(&self) -> Option<crate::latest_file::Written> {
        self.input_queue
            .store
            .as_ref()
            .map(|store| store.save_written(self.input_queue.queues.clone()))
    }

    /// `pane`'s agent took a prompt, its prompt hook says: its first turn
    /// began, so a start prompt waiting there is the operator's words from
    /// now on, sent at the agent's rest like any line. Only that report ends
    /// it: a start screen can read as working before any turn, and a session
    /// shown at start (Claude Code) is no turn.
    pub(super) fn end_start_line(&mut self, pane: &str) {
        if self.input_queue.queues.end_start(pane) {
            crate::diagnostic!(serde_json::json!({
                "component": "input_queue", "kind": "input_queue.start_ended",
                "pane_id": pane,
            }));
            self.input_queue_changed();
        }
    }

    /// The lines changed: saved, the open thread's section redrawn, and the
    /// panes' questions laid again beside the answers that wait for them.
    pub(super) fn input_queue_changed(&mut self) -> bool {
        self.save_input_queue();
        self.show_input_queue();
        // Answers waiting here are drawn beside the questions they answer.
        self.relay_open_asks();
        true
    }

    /// The open thread's section draws its pane's line as it stands now: the
    /// line changed, or the stop that holds it began or ended.
    pub(super) fn show_input_queue(&mut self) {
        let snapshot = self
            .session_thread_pane()
            .map(str::to_owned)
            .and_then(|pane| self.input_queue_snapshot(&pane));
        self.set_session_thread(|thread| thread.queue = snapshot);
    }

    /// What a screen draws of `pane`'s waiting words.
    pub(crate) fn input_queue_snapshot(
        &self,
        pane: &str,
    ) -> Option<crate::model::InputQueueSnapshot> {
        let mut snapshot = self.input_queue.queues.snapshot(pane)?;
        snapshot.halted = snapshot.state == crate::model::InputQueueState::Waiting
            && !snapshot.lines.is_empty()
            && self
                .delivery_observations
                .get(pane)
                .is_some_and(|observation| self.line_clear(&observation.actor).is_err());
        Some(snapshot)
    }

    /// Every file a waiting line names, which hided's folder for waiting
    /// input never removes.
    pub(crate) fn input_queue_files_in_use(&self) -> Vec<String> {
        self.input_queue.queues.files_in_use()
    }

    /// Whether a line waits in `pane`, so a letter's bell waits behind it
    /// (D-13).
    pub(crate) fn input_queue_waits(&self, pane: &str) -> bool {
        self.input_queue.queues.waits(pane)
    }

    /// Whether the operator's waiting words hold a letter's bell for the
    /// pane `observation` shows: only at the rest those words wait for, so
    /// they go first then; a bell the doorbell lets into a turn (five
    /// minutes, `--now`) rings as it did (D-13).
    pub(crate) fn input_queue_holds_bell(&self, observation: &delivery::Observation) -> bool {
        self.input_queue_waits(&observation.actor.pane_id)
            && self
                .line_verdict(&observation.actor.pane_id, None, observation)
                .is_ok()
    }

    /// Forgets the tries `pane`'s head line made, which a ✕ or a clear
    /// took out of the line.
    pub(super) fn forget_tries(&mut self, pane: &str) {
        self.input_queue.not_before.remove(pane);
        self.input_queue.not_now.remove(pane);
    }

    /// The verdict the line `id` of `pane` (its head with none) goes on. A
    /// task start's first prompt goes as the start types it within its
    /// wait: whenever the engine does not hold the agent at a question of
    /// its own (`doorbell::takes_keys`), and the engine refuses the typing,
    /// typing nothing, until the agent takes input; it reads no session and
    /// no composer, which the agent has not begun. Every other line waits
    /// for the doorbell's rest (`doorbell::judge_operator`).
    fn line_verdict(
        &self,
        pane: &str,
        id: Option<u64>,
        observation: &delivery::Observation,
    ) -> Result<(), Hold> {
        // A line that waited for its turn waits for a stopped mission to go
        // on too; one the operator sends now is their own press.
        if id.is_none() {
            self.line_clear(&observation.actor)?;
        }
        if self.input_queue.queues.starts(pane, id) {
            crate::delivery::doorbell::takes_keys(observation)
        } else {
            crate::delivery::doorbell::judge_operator(observation)
        }
    }

    /// Every pane where the operator's words wait: none of their agents is
    /// put to sleep (D-16, B28).
    pub(crate) fn input_queue_panes(&self) -> HashSet<String> {
        self.input_queue
            .queues
            .panes
            .iter()
            .filter(|(_, queue)| !queue.lines.is_empty())
            .map(|(pane, _)| pane.clone())
            .collect()
    }

    /// A closed pane's line goes with it (B27).
    pub(super) fn input_queue_follow_panes(&mut self, keep: &impl Fn(&str) -> bool) {
        self.asks_answer.follow_panes(keep);
        if self.input_queue.queues.follow_panes(keep) {
            self.input_queue.not_before.retain(|pane, _| keep(pane));
            self.input_queue.not_now.retain(|pane, _| keep(pane));
            self.input_queue.seen.retain(|pane| keep(pane));
            self.save_input_queue();
        }
    }

    /// What the agent in `pane` does now, as far as where new words go, with
    /// the state its turn stands in: at work by the core's turn, asking by a
    /// question or permission of its own or the engine's blocked prompt.
    pub(super) fn queue_agent(&self, pane: &str) -> (Agent, Option<u64>) {
        let Some(observation) = self.delivery_observations.get(pane) else {
            return (Agent::AtRest, None);
        };
        // The turn's phase, the one the conversation draws and the screen's
        // last look before ■'s keys comes back to (`agent_state::agent_turn`).
        // A state no turn was laid for yet (an agent list not confirmed)
        // reads the turn last laid; a pane no turn was ever laid for, at rest.
        let agent = observation
            .projected_turn()
            .copied()
            .or(observation.projected)
            .map_or(crate::model::TurnPhase::Resting, |projected| {
                projected.phase
            });
        let agent = match agent {
            crate::model::TurnPhase::Asking => Agent::Asking,
            crate::model::TurnPhase::Working => Agent::Working,
            _ => Agent::AtRest,
        };
        (agent, observation.turn_since())
    }

    /// Where the operator's words to `pane` go now (D-01, D-09, D-23).
    pub(crate) fn input_route(&self, pane: &str) -> Route {
        let (agent, seq) = self.queue_agent(pane);
        self.input_queue.queues.route(pane, agent, seq)
    }

    /// Holds `text` with the files at `paths` (kept by hided, `bytes`
    /// together) at the end of `pane`'s line; `stage_id` names their staging
    /// on a device when they go. Refused past the line's caps, the words
    /// staying in the box (B8, B9), and for a pane with no agent.
    pub(crate) fn queue_input(
        &mut self,
        pane: &str,
        text: String,
        paths: Vec<String>,
        bytes: u64,
        stage_id: String,
    ) -> Result<u64, &'static str> {
        self.queue_line(pane, text, paths, bytes, stage_id, false)
    }

    /// Holds Hide's `text` telling the agent in `pane` to go on after a stop
    /// at the head of its line, past a pause of the operator's own lines
    /// ([`Queues::push_go_on`]).
    pub(super) fn queue_go_on(&mut self, pane: &str, text: String) -> Result<u64, &'static str> {
        let observation = self.delivery_observations.get(pane).ok_or("pane_gone")?;
        let kind = observation.actor.kind.clone();
        let seq = observation.turn_since();
        let id = self
            .input_queue
            .queues
            .push_go_on(pane, &kind, text, seq, unix_milliseconds())?;
        crate::diagnostic!(serde_json::json!({
            "component": "input_queue", "kind": "input_queue.go_on_queued",
            "pane_id": pane, "line_id": id,
        }));
        self.input_queue.seen.insert(pane.to_owned());
        Ok(id)
    }

    /// [`Self::queue_go_on`] for a `kind` agent just started in `pane` to
    /// take over the work of the one before it: the line is its first, which
    /// goes once it takes input, whatever its start asks before that
    /// ([`Queues::push_taking_over`]). The pane may not be read again since
    /// that start, so the agent is named and counts as not seen yet.
    pub(super) fn queue_first_go_on(
        &mut self,
        pane: &str,
        kind: &str,
        text: String,
    ) -> Result<u64, &'static str> {
        let seq = self
            .delivery_observations
            .get(pane)
            .and_then(|observation| observation.turn_since());
        let id =
            self.input_queue
                .queues
                .push_taking_over(pane, kind, text, seq, unix_milliseconds())?;
        crate::diagnostic!(serde_json::json!({
            "component": "input_queue", "kind": "input_queue.taking_over_queued",
            "pane_id": pane, "agent": kind, "line_id": id,
        }));
        self.input_queue.seen.remove(pane);
        self.input_queue_changed();
        Ok(id)
    }

    /// Whether the first line of the agent that takes `pane` over waits yet.
    pub(super) fn takes_over_unsaid(&self, pane: &str) -> bool {
        self.input_queue.queues.taking_over(pane).is_some()
    }

    /// Takes that line back: the agent ended before it took it.
    pub(super) fn drop_first_go_on(&mut self, pane: &str) {
        self.input_queue.queues.drop_taking_over(pane);
        self.input_queue_changed();
    }

    /// Puts a task start's first prompt, which the agent took no input for
    /// in the start's wait, in `pane`'s line ([`crate::input_queue::Line::start`]).
    pub(crate) fn queue_start_input(
        &mut self,
        pane: &str,
        text: String,
    ) -> Result<u64, &'static str> {
        self.queue_line(pane, text, Vec::new(), 0, String::new(), true)
    }

    fn queue_line(
        &mut self,
        pane: &str,
        text: String,
        paths: Vec<String>,
        bytes: u64,
        stage_id: String,
        start: bool,
    ) -> Result<u64, &'static str> {
        let Some(observation) = self.delivery_observations.get(pane) else {
            return Err("pane_gone");
        };
        let kind = observation.actor.kind.clone();
        let seq = observation.turn_since();
        let files = paths.len();
        let queued = self.input_queue.queues.push(
            pane,
            &kind,
            text,
            paths,
            bytes,
            stage_id,
            seq,
            unix_milliseconds(),
        );
        match queued {
            Ok(id) => {
                if start {
                    self.input_queue.queues.mark_start(pane, id);
                }
                crate::diagnostic!(serde_json::json!({
                    "component": "input_queue", "kind": "input_queue.queued",
                    "pane_id": pane, "line_id": id, "files": files, "start": start,
                }));
                self.input_queue.seen.insert(pane.to_owned());
                self.input_queue_changed();
                Ok(id)
            }
            Err(reason) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "input_queue", "kind": "input_queue.refused",
                    "pane_id": pane, "reason": reason, "files": files,
                }));
                Err(reason)
            }
        }
    }

    pub(super) fn input_queue_event(&mut self, event: QueueEvent) -> bool {
        let now = unix_milliseconds();
        let (pane, line_id, changed, action) = match event {
            QueueEvent::Remove(line) => {
                // The next line is tried at once, on its own count.
                self.forget_tries(&line.pane_id);
                let changed = self.input_queue.queues.remove(&line.pane_id, line.id);
                (line.pane_id, Some(line.id), changed, "removed")
            }
            QueueEvent::Send(line) => {
                // Only a paused line's own `보내기`, while the agent rests:
                // the screen offers it no other time (B16).
                let paused = self
                    .input_queue
                    .queues
                    .panes
                    .get(&line.pane_id)
                    .is_some_and(|queue| queue.paused);
                let resting =
                    self.delivery_observations
                        .get(&line.pane_id)
                        .is_some_and(|observation| {
                            self.line_verdict(&line.pane_id, Some(line.id), observation)
                                .is_ok()
                        });
                let changed =
                    paused && resting && self.start_queued_line(&line.pane_id, Some(line.id));
                (line.pane_id, Some(line.id), changed, "send_pressed")
            }
            QueueEvent::Resume(pane) => {
                let (kind, seq) = self
                    .delivery_observations
                    .get(&pane.pane_id)
                    .map(|observation| (observation.actor.kind.clone(), observation.turn_since()))
                    .unzip();
                let changed = match kind {
                    Some(kind) => {
                        self.input_queue.not_before.remove(&pane.pane_id);
                        self.input_queue
                            .queues
                            .resume(&pane.pane_id, &kind, seq.flatten())
                    }
                    // No agent to send to: the line stays paused (B26).
                    None => false,
                };
                (pane.pane_id, None, changed, "resumed")
            }
            QueueEvent::Clear(pane) => {
                self.forget_tries(&pane.pane_id);
                let changed = self.input_queue.queues.clear(&pane.pane_id, now);
                (pane.pane_id, None, changed, "cleared")
            }
            QueueEvent::Restore(pane) => {
                match self.input_queue.queues.restore(&pane.pane_id, now) {
                    Ok(changed) => (pane.pane_id, None, changed, "restored"),
                    // What was cleared stays to be put back; the screen says why
                    // it could not come back now (B17, engineering 10).
                    Err(reason) => {
                        crate::diagnostic!(serde_json::json!({
                            "component": "input_queue", "kind": "input_queue.restore_refused",
                            "pane_id": pane.pane_id, "reason": reason,
                        }));
                        self.input_queue
                            .queues
                            .refuse_restore(&pane.pane_id, reason);
                        return self.input_queue_changed();
                    }
                }
            }
            QueueEvent::Interrupt(payload) => return self.interrupt_session_thread(payload),
        };
        if !changed {
            return false;
        }
        crate::diagnostic!(serde_json::json!({
            "component": "input_queue", "kind": format!("input_queue.{action}"),
            "pane_id": pane, "line_id": line_id,
        }));
        self.input_queue_changed()
    }

    /// ■ for a caller that types the keys off the lock (`InterruptStep`):
    /// the keys on `Start`, nothing on the others.
    pub(crate) fn interrupt_step(
        &mut self,
        pane: &str,
        step: InterruptStep,
    ) -> Result<Vec<String>, &'static str> {
        match step {
            InterruptStep::Start => self.interrupt_keys(pane),
            InterruptStep::Ready => self.interrupt_still(pane).map(|()| Vec::new()),
            InterruptStep::Answered { written } => {
                self.interrupt_answered(pane, written);
                Ok(Vec::new())
            }
        }
    }

    /// Whether ■ may type into `pane` now: its agent works and asks nothing
    /// (D-24, B12).
    fn interrupt_still(&self, pane: &str) -> Result<(), &'static str> {
        match self.queue_agent(pane).0 {
            Agent::Working => Ok(()),
            Agent::Asking => Err(INTERRUPT_ASKING),
            Agent::AtRest => Err(INTERRUPT_NOT_WORKING),
        }
    }

    /// ■: the keys the agent's definition names to interrupt a turn
    /// (`[interrupt]`), for `pane` while its agent works. Refused, with
    /// nothing typed and nothing paused, while the agent asks (an Esc would
    /// refuse a permission), rests, or has no keys declared. Its line holds
    /// until the keys' answer (`interrupt_answered`), so none of it goes
    /// into the rest the keys may bring. The caller types the keys off the
    /// lock, through `Typed::Interrupt`, the engine's last look.
    fn interrupt_keys(&mut self, pane: &str) -> Result<Vec<String>, &'static str> {
        self.interrupt_still(pane)?;
        let kind = self
            .delivery_observations
            .get(pane)
            .map(|observation| observation.actor.kind.clone())
            .ok_or("pane_gone")?;
        let keys = hide_agent_adapter::definition::find(
            hide_agent_adapter::definition::builtins(),
            hide_agent_adapter::runtime_kind(&kind),
        )
        .and_then(|definition| definition.interrupt.as_ref())
        .map(|interrupt| interrupt.keys.clone())
        .ok_or(INTERRUPT_UNSUPPORTED)?;
        self.input_queue.queues.interrupting(pane, true);
        crate::diagnostic!(serde_json::json!({
            "component": "input_queue", "kind": "input_queue.interrupt",
            "pane_id": pane, "agent": kind,
        }));
        // The keys are the operator's: no draft is left by them, but the
        // doorbell must not judge the pane while they land.
        self.note_hide_typing(pane);
        Ok(keys)
    }

    /// ■'s answer in `pane`, the write as it came back: keys that may have
    /// reached the agent pause its line (D-08); a refusal that typed nothing
    /// lets it go on as it was. The screen's refusal, looked at last before
    /// the keys (D-24), is a fact the agent's turn takes for the engine state
    /// it was read in, so a turn the screen saw at rest or asking is not left
    /// shown working (`agent_state::agent_turn`).
    fn interrupt_answered(
        &mut self,
        pane: &str,
        written: Result<(), crate::operator_input::Unwritten>,
    ) {
        use crate::agent_state::agent_turn::ScreenSaw;
        use crate::operator_input::Unwritten;
        let landed = written
            .as_ref()
            .map_or_else(|unwritten| !unwritten.certain(), |_| true);
        let saw = match written {
            Err(Unwritten::Busy("agent_not_working")) => Some(ScreenSaw::Rest),
            Err(Unwritten::Busy("agent_asking")) => Some(ScreenSaw::Asking),
            _ => None,
        };
        if let Some(saw) = saw {
            let seq = self
                .delivery_observations
                .get(pane)
                .and_then(|observation| observation.state_change_seq);
            self.turns.screen_refused(pane, seq, saw);
            crate::diagnostic!(serde_json::json!({
                "component": "input_queue", "kind": "input_queue.interrupt_screen_refused",
                "pane_id": pane, "seq": seq, "saw": format!("{saw:?}"),
            }));
            self.request_republish();
        }
        self.input_queue.queues.interrupting(pane, false);
        // Keys that may have stopped the turn: its end is the agent's own
        // record, so the session is read now rather than at the next state
        // the engine reads; a read that finds no record yet waits for the
        // file's next write (`labels::worker`, `await_answer`).
        if landed {
            self.queue_session_reread(pane.to_owned());
        }
        if landed && self.input_queue.queues.pause(pane) {
            crate::diagnostic!(serde_json::json!({
                "component": "input_queue", "kind": "input_queue.paused",
                "pane_id": pane, "reason": "stopped",
            }));
        }
        self.input_queue_changed();
    }

    /// ■ under the open thread's box: the keys are typed through the thread's
    /// input and answered on it as a switch line is.
    fn interrupt_session_thread(&mut self, payload: ThreadInterruptPayload) -> bool {
        self.interrupt_session_thread_answered(payload, None)
    }

    pub(crate) fn interrupt_session_thread_answered(
        &mut self,
        payload: ThreadInterruptPayload,
        reply: Option<ThreadInputReply>,
    ) -> bool {
        if !crate::terminal_attachments::valid_request_id(&payload.request_id) {
            if let Some(reply) = reply {
                reply(Err("invalid_request"));
            }
            return false;
        }
        if !self.session_thread_is(payload.generation, &payload.pane_id)
            || !self.delivery_observations.contains_key(&payload.pane_id)
        {
            return self.settle_thread_input_answered(&payload.request_id, Err("closed"), reply);
        }
        let request_id = payload.request_id.clone();
        self.set_session_thread(|thread| {
            thread.input = Some(crate::model::ThreadInputSnapshot {
                request_id: request_id.clone(),
                state: crate::model::ThreadInputState::Sending,
                reason: None,
            });
        });
        let pane_id = payload.pane_id.clone();
        let pressed = self.press_interrupt(
            &pane_id,
            reply.clone(),
            move |runtime, pressed: Result<(), &'static str>| {
                if let Err(reason) = pressed {
                    crate::diagnostic!(serde_json::json!({
                        "component": "input_queue", "kind": "input_queue.interrupt_failed",
                        "pane_id": payload.pane_id, "request_id": payload.request_id,
                        "reason": reason,
                    }));
                }
                runtime.settle_thread_input(&payload.request_id, pressed)
            },
        );
        match pressed {
            Ok(()) => true,
            Err(reason) => self.settle_thread_input_answered(&request_id, Err(reason), reply),
        }
    }

    /// Presses `pane`'s own interrupt as ■ does: its keys (`interrupt_keys`)
    /// typed off the lock by a worker that looks last that the agent still
    /// works, then the press's answer laid on its line and its turn
    /// (`interrupt_answered`). `heard` hears the answer first, off the lock;
    /// `settled` applies it, and says whether the screens are told. Refused,
    /// with nothing typed and neither called, while the agent asks, rests or
    /// has no keys, or while its machine does not answer.
    pub(super) fn press_interrupt(
        &mut self,
        pane: &str,
        heard: Option<ThreadInputReply>,
        settled: impl FnOnce(&mut Runtime, Result<(), &'static str>) -> bool + Send + 'static,
    ) -> Result<(), &'static str> {
        let (raw_pane, device) = self
            .delivery_observations
            .get(pane)
            .map(|observation| {
                (
                    observation.raw_pane_id.clone(),
                    observation.actor.device_id.clone(),
                )
            })
            .ok_or("pane_gone")?;
        let engine = self
            .delivery_engine(&device)
            .map(crate::engine::EngineHandle::new)
            .ok_or("device_unreachable")?;
        let keys = self.interrupt_keys(pane)?;
        let terminals: Arc<dyn hide_node_link::terminal::TerminalRoutes> =
            Arc::clone(&self.terminals);
        let gate = Arc::clone(&self.input_gate);
        let pane_id = pane.to_owned();
        // The keys' answer: the write as it came back, which the line and
        // the turn take, and what the box says.
        let press = move |pane: &str, still: &dyn Fn() -> Result<(), &'static str>| {
            let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
            let written = crate::operator_input::write(
                terminals.as_ref(),
                &gate,
                pane,
                &raw_pane,
                crate::operator_input::Typed::Interrupt(&keys),
                &|| still().map(|()| engine.clone()),
            );
            let pressed = match &written {
                Ok(()) => Ok(()),
                Err(unwritten) => Err(unwritten.reason()),
            };
            if let Some(heard) = heard {
                heard(pressed.map(|()| crate::model::ThreadInputState::Sent));
            }
            (written, pressed)
        };
        let Some(context) = self.worker_context.clone() else {
            let still = self.interrupt_still(pane);
            let (written, pressed) = press(pane, &|| still);
            self.interrupt_answered(pane, written);
            settled(self, pressed);
            return Ok(());
        };
        let spawned = thread::Builder::new()
            .name("hide-interrupt".to_owned())
            .spawn(move || {
                // The agent may have turned to a question since the press:
                // the write looks once more, last, that it still works.
                let still = || {
                    let runtime = context.runtime.upgrade().ok_or("closed")?;
                    let runtime = lock(&runtime);
                    runtime.interrupt_still(&pane_id)
                };
                let (written, pressed) = press(&pane_id, &still);
                apply_queue(&context, move |runtime| {
                    runtime.interrupt_answered(&pane_id, written);
                    settled(runtime, pressed)
                });
            });
        if spawned.is_err() {
            self.interrupt_answered(
                pane,
                Err(crate::operator_input::Unwritten::Unready("unavailable")),
            );
            return Err("unavailable");
        }
        Ok(())
    }

    /// Whether the operator's own words wait in `pane`'s line, not paused.
    pub(super) fn input_queue_runs(&self, pane: &str) -> bool {
        self.input_queue
            .queues
            .panes
            .get(pane)
            .is_some_and(|queue| !queue.paused && !queue.lines.is_empty())
    }

    /// The operator's line in `pane` is paused, as their ■ leaves it.
    #[cfg(test)]
    pub(super) fn pause_input_queue_for_test(&mut self, pane: &str) -> bool {
        self.input_queue.queues.pause(pane)
    }

    /// `▶ 이어 보내기` on `pane`'s line, for a stop that paused it.
    pub(super) fn input_queue_resume(&mut self, pane: &str) -> bool {
        self.input_queue_event(QueueEvent::Resume(PanePayload {
            pane_id: pane.to_owned(),
        }))
    }

    /// One look at every pane's line, from the doorbell's pass before any
    /// letter: a line whose pane lost its agent, or whose turn the agent
    /// reports interrupted, is paused (D-08, D-15); the head of a waiting
    /// line goes when the doorbell's verdict for the operator's words says
    /// the agent rests (D-02). Answers the panes a draft holds, whose
    /// composer the doorbell reads as it does for a letter.
    pub(crate) fn send_queued_lines(&mut self, now: u64) -> Vec<crate::delivery::Actor> {
        let mut changed = self.input_queue.queues.expire(now);
        let panes: Vec<String> = self.input_queue.queues.panes.keys().cloned().collect();
        let mut drafts = Vec::new();
        for pane in panes {
            // An agent that takes the pane over is waited for: a read from
            // before it started still names the one it follows.
            let taker = self.input_queue.queues.taking_over(&pane);
            let observation = self.delivery_observations.get(&pane).filter(|seen| {
                taker.is_none_or(|taker| {
                    hide_agent_adapter::canonical_kind(taker)
                        == hide_agent_adapter::canonical_kind(&seen.actor.kind)
                })
            });
            if observation.is_some() {
                self.input_queue.seen.insert(pane.clone());
            } else if taker.is_some() && self.agent_switch_runs(&pane) {
                // Whether it ended is the switch's to say
                // (`agent_switch_opened`).
                continue;
            }
            if observation.is_some() || self.input_queue.seen.contains(&pane) {
                let interrupted = observation
                    .and_then(|observation| observation.projected_turn())
                    .is_some_and(|projected| projected.turn.interrupted);
                let stands = observation.and_then(|observation| observation.turn_since());
                let kind = observation.map(|observation| observation.actor.kind.as_str());
                if self
                    .input_queue
                    .queues
                    .follow(&pane, kind, stands, interrupted)
                {
                    crate::diagnostic!(serde_json::json!({
                        "component": "input_queue", "kind": "input_queue.paused",
                        "pane_id": pane,
                        "reason": if kind.is_none() { "agent_gone" } else if interrupted { "interrupted" } else { "agent_changed" },
                    }));
                    changed = true;
                }
            }
            let Some(observation) = observation else {
                continue;
            };
            let hold = self.line_verdict(&pane, None, observation);
            let seq = observation.turn_since();
            // The agent's state moved: the tries count again.
            if self
                .input_queue
                .not_now
                .get(&pane)
                .is_some_and(|(met, _)| *met != seq)
            {
                self.input_queue.not_now.remove(&pane);
            }
            let actor = observation.actor.clone();
            // The line typed last: its turn seen, or a line that opened none
            // (D-02, the Conductor's call for a line that moves nothing).
            changed |= self.input_queue.queues.follow_typed(
                &pane,
                seq,
                observation.observed_generation,
                hold.is_ok(),
            );
            if self
                .input_queue
                .not_before
                .get(&pane)
                .is_some_and(|at| now < *at)
                || !self.input_queue.queues.due(&pane, seq)
            {
                continue;
            }
            self.note_queue_hold(&pane, hold.err());
            match hold {
                Ok(()) => changed |= self.start_queued_line(&pane, None),
                Err(Hold::Draft) => drafts.push(actor),
                Err(_) => {}
            }
        }
        if changed {
            self.input_queue_changed();
            if let Some(context) = &self.worker_context {
                context.notifier.notify();
            }
        }
        drafts
    }

    /// Logs why the head of `pane`'s line waits, once per change (D-18): an
    /// expected wait, never the screen's.
    fn note_queue_hold(&mut self, pane: &str, hold: Option<Hold>) {
        let Some(queue) = self.input_queue.queues.panes.get_mut(pane) else {
            return;
        };
        let code = hold.map(Hold::code);
        if queue.hold != code {
            queue.hold = code;
            if let Some(code) = code {
                crate::diagnostic!(serde_json::json!({
                    "component": "input_queue", "kind": "input_queue.held",
                    "pane_id": pane, "reason": code,
                    "line_id": queue.lines.first().map(|line| line.id),
                }));
            }
        }
    }

    /// Types the line `id` of `pane` (its head when none) on a worker: the
    /// file marking it on its way written first, so a restart never types
    /// it again (D-14, B23), then its files staged on the pane's machine,
    /// then its words, as a letter's bell is typed. Whether a line went on
    /// its way.
    fn start_queued_line(&mut self, pane: &str, id: Option<u64>) -> bool {
        let Some(observation) = self.delivery_observations.get(pane).cloned() else {
            return false;
        };
        let seq = observation.turn_since();
        // Not known yet, just after a restart: the line waits for the record.
        let Some(stands) = self.queued_answers_stand(pane, id) else {
            return false;
        };
        let Some(line) = self.input_queue.queues.take(pane, id, seq) else {
            return false;
        };
        if !stands {
            self.ingest_queued_line(pane, line.id, Sent::Failed(Failure::AsksSettled), seq);
            return true;
        }
        let saved = self.save_input_queue_written();
        let device = observation.actor.device_id.clone();
        let Some(engine) = self
            .delivery_engine(&device)
            .map(crate::engine::EngineHandle::new)
        else {
            let failure = if device == self.node.as_str() {
                Sent::NotNow
            } else {
                Sent::Failed(Failure::DeviceUnreachable)
            };
            self.ingest_queued_line(pane, line.id, failure, seq);
            return true;
        };
        let attach = self.input_attach(&device);
        let terminals: Arc<dyn hide_node_link::terminal::TerminalRoutes> =
            Arc::clone(&self.terminals);
        let gate = Arc::clone(&self.input_gate);
        // Before the write, as a bell's: the doorbell does not read the
        // composer as the operator's while the line lands. The turn the
        // words begin is the operator's, as a sent input's is
        // (`type_into_thread`).
        self.note_hide_typing(pane);
        self.turns.typing(pane);
        if !self.input_queue.not_now.contains_key(pane) {
            crate::diagnostic!(serde_json::json!({
                "component": "input_queue", "kind": "input_queue.typing",
                "pane_id": pane, "line_id": line.id, "files": line.paths.len(),
            }));
        }
        let pane_id = pane.to_owned();
        let raw_pane = observation.raw_pane_id.clone();
        let actor = observation.actor.clone();
        let line_id = line.id;
        let kind = self.composer_kind(&actor.pane_id);
        let write = move |still: &dyn Fn() -> Result<(), &'static str>,
                          clear: &dyn Fn() -> Result<crate::engine::Clear, &'static str>|
              -> Typing {
            // Off the lock: nothing is typed before the file says the line
            // is on its way; a save that failed types nothing.
            if let Some(saved) = &saved
                && let Err(reason) = saved.wait(SAVE_WAIT)
            {
                crate::diagnostic!(serde_json::json!({
                    "component": "input_queue", "kind": "input_queue.save_unconfirmed",
                    "line_id": line_id, "reason": reason,
                }));
                return (Sent::NotNow, None);
            }
            let words = match attach.words(&line.text, &line.paths, &line.stage_id) {
                Ok(words) => words,
                Err("device_unreachable") => {
                    return (Sent::Failed(Failure::DeviceUnreachable), None);
                }
                Err(_) => return (Sent::Failed(Failure::FileMissing), None),
            };
            let written = crate::operator_input::write(
                terminals.as_ref(),
                &gate,
                &pane_id,
                &raw_pane,
                crate::operator_input::Typed::AtRest {
                    text: &words,
                    agent: &kind,
                    clear,
                },
                &|| still().map(|()| engine.clone()),
            );
            typing_of(written)
        };
        let Some(context) = self.worker_context.clone() else {
            let clear = self.queued_clear(&observation.actor, id);
            let typed = write(&|| Ok(()), &|| clear);
            self.ingest_typed_line(pane, line_id, typed, seq);
            return true;
        };
        let pane_key = pane.to_owned();
        let spawned = thread::Builder::new()
            .name("hide-input-queue".to_owned())
            .spawn(move || {
                // The pane may have moved on while the files were staged: the
                // write looks once more, last, that it still holds the agent
                // the line was taken for, and that what it answers still waits.
                let still = || {
                    let runtime = context.runtime.upgrade().ok_or("closed")?;
                    let runtime = lock(&runtime);
                    runtime
                        .delivery_observations
                        .get(&pane_key)
                        .filter(|current| current.actor.same_identity(&actor))
                        .filter(|_| {
                            runtime.queued_answers_stand(&pane_key, Some(line_id)) == Some(true)
                        })
                        .map(|_| ())
                        .ok_or("moved")
                };
                let clear = || {
                    let runtime = context.runtime.upgrade().ok_or("closed")?;
                    let runtime = lock(&runtime);
                    runtime.queued_clear(&actor, id)
                };
                let typed = write(&still, &clear);
                apply_queue(&context, move |runtime| {
                    runtime.ingest_typed_line(&pane_key, line_id, typed, seq)
                });
            });
        if spawned.is_err() {
            self.ingest_queued_line(pane, line_id, Sent::NotNow, seq);
        }
        true
    }

    /// The last look before a waiting line's words: the head of a line waits
    /// for a stopped mission, and one the operator sends now (`id`) does not.
    fn queued_clear(
        &self,
        actor: &crate::delivery::Actor,
        id: Option<u64>,
    ) -> Result<crate::engine::Clear, &'static str> {
        match id {
            Some(_) => Ok(crate::engine::Clear::by_operator()),
            None => self.line_clear(actor).map_err(Hold::code),
        }
    }

    /// A line's write came back: the words the terminal's input was read to
    /// hold go to the strip above the box (`runtime/leftover.rs`), a line
    /// they held back saying so, and a line taken lets the strip go; then
    /// the line follows its outcome.
    fn ingest_typed_line(
        &mut self,
        pane: &str,
        id: u64,
        (sent, held): Typing,
        seq: Option<u64>,
    ) -> bool {
        let strip = match (&sent, held) {
            (Sent::Taken, _) => self.note_leftover(pane, None, false),
            (Sent::Held, words @ Some(_)) => self.note_leftover(pane, words, true),
            _ => false,
        };
        self.ingest_queued_line(pane, id, sent, seq) | strip
    }

    /// How the line `id` typed into `pane` under the engine's sequence `seq`
    /// ended.
    fn ingest_queued_line(&mut self, pane: &str, id: u64, sent: Sent, seq: Option<u64>) -> bool {
        let now = unix_milliseconds();
        if matches!(sent, Sent::NotNow | Sent::Held)
            || matches!(sent, Sent::Failed(failure) if failure != Failure::Uncertain)
        {
            self.turns.untyped(pane);
        }
        let observed = self
            .delivery_observations
            .get(pane)
            .map_or(0, |observation| observation.observed_generation);
        // A try that met the agent not taking input again, in the same
        // state, is the one already recorded; the last allowed one pauses
        // the line as refused, with its reason and 보내기, for the operator.
        // Counted only once the line proves to be the one on its way.
        let tries = match sent {
            Sent::NotNow => match self.input_queue.not_now.get(pane) {
                Some((met, tries)) if *met == seq => tries + 1,
                _ => 1,
            },
            _ => 0,
        };
        let capped = tries >= NOT_NOW_TRIES;
        let sent = if capped {
            Sent::Failed(Failure::Refused)
        } else {
            sent
        };
        let taken = (sent == Sent::Taken)
            .then(|| {
                self.waiting_answers(pane)
                    .into_iter()
                    .find(|answers| answers.line == id)
            })
            .flatten();
        if !self
            .input_queue
            .queues
            .settle(pane, id, sent, seq, observed)
        {
            return false;
        }
        if let Some(answers) = taken {
            self.note_answers_typed(pane, &answers.text);
        }
        if tries == 0 {
            self.input_queue.not_now.remove(pane);
        } else {
            self.input_queue
                .not_now
                .insert(pane.to_owned(), (seq, tries));
        }
        if capped {
            crate::diagnostic!(serde_json::json!({
                "component": "input_queue", "kind": "input_queue.retry_capped",
                "pane_id": pane, "line_id": id, "tries": tries,
            }));
        }
        let repeated = tries > 1;
        match sent {
            Sent::Taken => {
                self.input_queue.not_before.remove(pane);
                // A submit the operator made, as a sent input's is.
                self.note_delivery_reply(pane, "input_queue");
                self.record_operator_submit(pane);
            }
            Sent::NotNow => {
                self.input_queue
                    .not_before
                    .insert(pane.to_owned(), now + RETRY_MS);
            }
            Sent::Held | Sent::Failed(_) => {}
        }
        if !repeated {
            crate::diagnostic!(serde_json::json!({
            "component": "input_queue", "kind": "input_queue.sent",
            "pane_id": pane, "line_id": id,
            "outcome": match sent {
                Sent::Taken => "taken",
                Sent::NotNow => "not_now",
                Sent::Held => crate::operator_input::HOLDS,
                Sent::Failed(failure) => failure.code(),
            },
            }));
        }
        self.input_queue_changed()
    }
}

/// A line's write as the line reads it, with the words the terminal's input
/// held when they kept it back.
type Typing = (Sent, Option<String>);

/// A line's write as the line reads it: an agent that moved before the
/// words went leaves the line first in line (D-14, B22); a write whose
/// landing is not known is never typed again on its own (B23); words the
/// terminal's input holds keep it back, paused, as ■ does.
fn typing_of(written: Result<(), crate::operator_input::Unwritten>) -> Typing {
    use crate::operator_input::Unwritten;
    let sent = match written {
        Err(Unwritten::Holds(words)) => return (Sent::Held, Some(words)),
        Ok(()) => Sent::Taken,
        Err(Unwritten::Uncertain) => Sent::Failed(Failure::Uncertain),
        Err(Unwritten::Refused) => Sent::Failed(Failure::Refused),
        Err(
            Unwritten::Busy(_)
            | Unwritten::Unready(_)
            | Unwritten::Asleep
            | Unwritten::Gone
            | Unwritten::Unavailable,
        ) => Sent::NotNow,
    };
    (sent, None)
}

fn apply_queue(context: &RuntimeWorkerContext, change: impl FnOnce(&mut Runtime) -> bool) {
    let Some(runtime) = context.runtime.upgrade() else {
        return;
    };
    let changed = {
        let mut guard = lock(&runtime);
        change(&mut guard)
    };
    drop(runtime);
    if changed {
        context.notifier.notify();
    }
}
