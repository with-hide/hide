//! A Hide Bot thread as the Conductor of the mission it made (PRD
//! bot-thread-conductor D-02, D-13, D-15): a thread is a session like any
//! other, so a mission it conducts takes the paths a pane Conductor's takes
//! (presence, rest, the operator's answer, the mission's events) and differs
//! only in the last step of delivery, its next turn's input, and where it is
//! drawn. The mission side asks here (`Runtime::conductor_present`,
//! `conductor_rests`, `conductor_takes_answers`), the one place a thread's
//! answers are judged.

use super::super::Runtime;
use crate::delivery::Actor;

impl Runtime {
    /// The Hide Bot thread of this machine that `actor` is, by its number:
    /// a mission it conducts is that thread's (D-02).
    pub(in crate::runtime) fn conductor_thread(&self, actor: &Actor) -> Option<u64> {
        actor.desk_thread_on(self.node.as_str())
    }

    /// Where a press on a thread Conductor goes: the thread, in its bot's
    /// room, whose face and name the Conductor wears (D-15, D-23). A
    /// deleted thread still identifies the Conductor but has no destination.
    pub(in crate::runtime) fn conductor_thread_ref(
        &self,
        number: u64,
    ) -> Option<crate::model::BotThreadRef> {
        let line = self.desk.threads.line(number)?;
        Some(crate::model::BotThreadRef {
            bot: line.bot.clone(),
            thread: number,
        })
    }

    /// Whether thread `number` is there to conduct (D-13, B28, B30, B31):
    /// Hide Bot is on and the thread was not deleted, whether or not a seat
    /// holds its process now, since the next event opens one and loads its
    /// session. Before the threads' index is read, a thread is not taken for
    /// gone.
    pub(in crate::runtime) fn desk_conducts(&self, number: u64) -> bool {
        self.desk.stored.settings.enabled && self.desk_thread_not_deleted(number)
    }

    pub(in crate::runtime) fn desk_thread_not_deleted(&self, number: u64) -> bool {
        !self.desk.threads.known() || self.desk.threads.line(number).is_some()
    }

    /// Whether thread `number`, there to conduct, rests (D-13, B29): no turn
    /// of its runs, whether it waits for a seat, for its agent's sign-in or
    /// behind a stop the operator pressed. As on a pane, while its own
    /// question waits for the operator it has already asked for help.
    pub(in crate::runtime) fn desk_conductor_rests(&self, number: u64) -> bool {
        self.desk_conducts(number)
            && self
                .desk
                .threads
                .line(number)
                .is_none_or(|line| line.open_ask().is_none())
            && self.desk.seats.of(number).is_none_or(|seat| {
                self.desk
                    .seats
                    .get(seat)
                    .is_none_or(|held| held.turn.is_none())
            })
    }
}

/// A mission the operator stopped (`runtime/mission_halt.rs`), on the side
/// of the thread that conducts it.
impl Runtime {
    /// Whether a turn of thread `number` runs.
    pub(in crate::runtime) fn desk_turn_runs(&self, number: u64) -> bool {
        self.desk
            .seats
            .of(number)
            .and_then(|seat| self.desk.seats.get(seat))
            .is_some_and(|held| held.turn.is_some())
    }

    /// Whether the operator's messages wait in thread `number`, not paused.
    pub(in crate::runtime) fn desk_line_runs(&self, number: u64) -> bool {
        self.desk
            .threads
            .line(number)
            .is_some_and(|line| line.queued > 0 && !line.paused)
    }

    /// The messages of thread `number` a mission's stop paused wait for its
    /// next turn again.
    pub(in crate::runtime) fn desk_line_resume(&mut self, number: u64) {
        if let Some(line) = self.desk.threads.line_mut(number) {
            line.paused = false;
            self.desk.threads.line_changed(number);
        }
        self.desk_halt_moved(number);
    }

    /// What thread `number` may take moved with its mission's stop: what it
    /// owes is judged again, and a turn it may take now goes.
    pub(in crate::runtime) fn desk_halt_moved(&mut self, number: u64) {
        self.desk_mission_inputs_changed();
        self.tick_desk_mission_inputs();
        self.desk.threads.moved(number);
        self.desk_load_owed_bodies();
        if self.desk_dispatch() {
            self.compose_desk_live();
        }
        self.compose_desk_threads();
    }

    /// What the plan of a mission going on waits on while thread `number`,
    /// which took the operator's words in a turn that ended done, changes it:
    /// none once it rests with nothing asked since `since`; a question it
    /// left open before is not that turn's.
    pub(in crate::runtime) fn desk_halt_plan(
        &self,
        number: u64,
        since: u64,
    ) -> Option<super::super::mission_halt::HaltPlan> {
        use super::super::mission_halt::HaltPlan;
        use crate::desk::thread_store::ThreadStopped;
        let line = self.desk.threads.line(number)?;
        if self.desk_turn_runs(number) {
            return Some(HaltPlan::Conductor);
        }
        if line.open_asks().any(|ask| ask.at_ms >= since) || line.open_verdict().is_some() {
            return Some(HaltPlan::Question);
        }
        if let Some(stopped) = line.stopped {
            return Some(match stopped {
                ThreadStopped::SignIn => HaltPlan::Question,
                ThreadStopped::Process | ThreadStopped::Failed => HaltPlan::Error,
            });
        }
        if line.cut_turn().is_some() {
            return Some(HaltPlan::Interrupted);
        }
        // A message of the operator's or an answer still to take.
        self.desk_goes(line).then_some(HaltPlan::Conductor)
    }
}

use super::super::status_cells::Cell;
use std::collections::BTreeMap;

/// The actual revision given to a turn, or the key of the answer. A later
/// change to the same node or question must survive this turn's completion.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MissionInput {
    Cell {
        recipient: String,
        mission: Option<String>,
        #[serde(with = "whole_cell")]
        cell: Cell,
    },
    Answer {
        mission: String,
        key: u64,
    },
}

/// A cell with what its form for an agent leaves out, so a turn a later Hide
/// takes over still tells it from a newer one of the same subject.
mod whole_cell {
    use super::Cell;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    type Whole = (String, String, bool, u64, u64, bool);

    pub(super) fn serialize<S: Serializer>(cell: &Cell, to: S) -> Result<S::Ok, S::Error> {
        (
            &cell.subject,
            &cell.line,
            cell.news,
            cell.revision,
            cell.episode,
            cell.mid_turn,
        )
            .serialize(to)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Cell, D::Error> {
        let (subject, line, news, revision, episode, mid_turn) = Whole::deserialize(from)?;
        Ok(Cell {
            subject,
            line,
            news,
            revision,
            episode,
            mid_turn,
        })
    }
}

impl MissionInput {
    fn mission(&self) -> Option<&str> {
        match self {
            Self::Cell { mission, .. } => mission.as_deref(),
            Self::Answer { mission, .. } => Some(mission),
        }
    }

    /// The kind a log line names it by (B36), never its words.
    fn kind(&self) -> &'static str {
        match self {
            Self::Cell { .. } => "status_cell",
            Self::Answer { .. } => "answer",
        }
    }
}

impl Runtime {
    /// Read once for all threads. Only a changed set of inputs moves a
    /// thread. During a turn, the book remains the durable pending queue.
    pub(super) fn desk_mission_inputs(&self) -> BTreeMap<u64, Vec<MissionInput>> {
        let mut owed = BTreeMap::<u64, Vec<_>>::new();
        if !self.desk.stored.settings.enabled {
            return owed;
        }
        for (number, cells) in self.thread_cells(self.delivery_ledger.as_deref().ok()) {
            owed.entry(number)
                .or_default()
                .extend(
                    cells
                        .into_iter()
                        .map(|(recipient, mission, cell)| MissionInput::Cell {
                            recipient,
                            mission,
                            cell,
                        }),
                );
        }
        for mission in &self.missions.book.missions {
            if mission.status != crate::missions::MissionStatus::Cancelled
                && let Some(number) = self.conductor_thread(&mission.conductor.actor)
                && self.desk_conducts(number)
            {
                let keys = mission
                    .turn_answers
                    .iter()
                    .map(|a| a.answer.key)
                    .chain(mission.answer.iter().map(|a| a.key))
                    .chain(
                        mission
                            .halt
                            .iter()
                            .filter_map(|halt| Some(halt.telling()?.key)),
                    );
                for key in keys {
                    owed.entry(number).or_default().push(MissionInput::Answer {
                        mission: mission.id.clone(),
                        key,
                    });
                }
            }
        }
        owed
    }

    /// Re-read at dispatch: a session could have taken over or a newer
    /// revision arrived since the pass that put this thread in line.
    pub(super) fn desk_mission_text(&self, inputs: &[MissionInput]) -> String {
        let mut cells = Vec::new();
        let mut answers = String::new();
        for input in inputs {
            match input {
                MissionInput::Cell { cell, .. } => cells.push(cell.clone()),
                MissionInput::Answer { mission, key } => {
                    let Some(mission) = self.missions.book.get(mission) else {
                        continue;
                    };
                    // The words a stopped mission goes on with.
                    if let Some(words) = mission
                        .halt
                        .as_ref()
                        .and_then(crate::mission_halt::Halt::telling)
                        .filter(|words| words.key == *key)
                    {
                        answers.push_str(&super::super::mission_halt::words_line(
                            &words.text,
                            self.interface_language(),
                        ));
                        answers.push('\n');
                    } else if let Some((question, answer, _)) = mission.turn_answer(*key) {
                        answers.push_str(&super::super::mission_events::answer_line(
                            question,
                            &answer.text,
                            self.interface_language(),
                        ));
                        answers.push('\n');
                    }
                }
            }
        }
        if cells.is_empty() {
            return answers;
        }
        let mut text = super::super::status_cells::render(&cells);
        text.push_str(&answers);
        text
    }

    /// A turn of thread `number` was handed `inputs` (B36): logged by
    /// mission, thread and kind, never their words.
    pub(super) fn desk_mission_handed(&self, number: u64, inputs: &[MissionInput]) {
        for input in inputs {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk.mission_input_handed",
                "thread": number, "mission": input.mission(), "input": input.kind(),
            }));
        }
    }

    /// A turn of thread `number` that was handed `inputs` ended done (D-03,
    /// D-18, B9): its cells are seen, as a pane's prompt pull marks them, and
    /// each answer is delivered, settled once however often a restart hands
    /// it again; a failed or stopped turn confirms nothing, so the next turn
    /// reads them again.
    pub(super) fn desk_mission_taken(&mut self, number: u64, inputs: &[MissionInput]) {
        let mut cells: std::collections::BTreeMap<&str, Vec<crate::runtime::status_cells::Cell>> =
            std::collections::BTreeMap::new();
        for input in inputs {
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk.mission_input_taken",
                "thread": number, "mission": input.mission(), "input": input.kind(),
            }));
            if let MissionInput::Cell {
                recipient, cell, ..
            } = input
            {
                cells
                    .entry(recipient.as_str())
                    .or_default()
                    .push(cell.clone());
            }
        }
        for (recipient, given) in cells {
            self.cells_taken(recipient, &given);
        }
        for input in inputs {
            if let MissionInput::Answer { mission, key } = input {
                self.mission_answer_taken(mission, *key, number);
            }
        }
    }
}
