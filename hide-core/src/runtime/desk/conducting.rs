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
        actor
            .desk_thread_number()
            .filter(|_| actor.device_id == self.node.as_str())
    }

    /// Whether the operator's answer `mission` waits on was handed to a
    /// running turn of the thread that conducts it: that Conductor read it,
    /// so a question it changes or a close it makes in that turn ends an
    /// answered question, never an undelivered one (D-07).
    pub(in crate::runtime) fn mission_answer_handed(
        &self,
        mission: &crate::missions::Mission,
    ) -> bool {
        let Some(answer) = mission.answer.as_ref() else {
            return false;
        };
        self.conductor_thread(&mission.conductor.actor)
            .is_some_and(|number| self.desk_answer_handed(number, &mission.id, answer.key))
    }

    /// Where a press on a thread Conductor goes: the thread, in its bot's
    /// room, whose face and name the Conductor wears (D-15, D-23).
    pub(in crate::runtime) fn conductor_thread_ref(
        &self,
        number: u64,
    ) -> crate::model::BotThreadRef {
        crate::model::BotThreadRef {
            bot: self
                .desk
                .threads
                .line(number)
                .and_then(|line| line.bot.clone()),
            thread: number,
        }
    }

    /// Whether thread `number` is there to conduct (D-13, B28, B30, B31):
    /// Hide Bot is on and the thread was not deleted, whether or not a seat
    /// holds its process now, since the next event opens one and loads its
    /// session. Before the threads' index is read, a thread is not taken for
    /// gone.
    pub(in crate::runtime) fn desk_conducts(&self, number: u64) -> bool {
        self.desk.stored.settings.enabled
            && (!self.desk.threads.known() || self.desk.threads.line(number).is_some())
    }

    /// Whether thread `number`, there to conduct, rests (D-13, B29): no turn
    /// of its runs, whether it waits for a seat, for its agent's sign-in or
    /// behind a stop the operator pressed.
    pub(in crate::runtime) fn desk_conductor_rests(&self, number: u64) -> bool {
        self.desk_conducts(number)
            && self.desk.seats.of(number).is_none_or(|seat| {
                self.desk
                    .seats
                    .get(seat)
                    .is_none_or(|held| held.turn.is_none())
            })
    }
}

/// One input a mission the thread conducts owes its next turn (D-03, D-18):
/// a status cell of its Conductor's, by its recipient, subject and revision
/// (newest of its node, as a pane's prompt pull gives it), or the
/// operator's answer to a question, by mission and key. A turn is handed
/// it; it is the thread's once that turn ends done (`desk_mission_taken`).
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum MissionInput {
    Cell {
        recipient: String,
        mission: String,
        cell: CellKey,
    },
    Answer {
        mission: String,
        key: u64,
    },
}

/// A cell as a turn is handed it: what marks it seen once the turn ends
/// done (`Runtime::cells_taken`).
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct CellKey {
    pub(super) subject: String,
    pub(super) revision: u64,
    pub(super) news: bool,
    pub(super) episode: u64,
}

impl MissionInput {
    fn mission(&self) -> &str {
        match self {
            Self::Cell { mission, .. } | Self::Answer { mission, .. } => mission,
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

/// The most text of mission cells one turn reads, as a pane's prompt pull
/// takes (`status_cells::SHOWN_BYTES`): the rest wait for the next turn.
const CELL_TEXT_BYTES: usize = 3 * 1_024;

impl Runtime {
    /// The missions thread `number` conducts now, cancelled ones aside,
    /// which tell no one (D-14: a mission it no longer conducts is not its).
    fn desk_conducted(&self, number: u64) -> impl Iterator<Item = &crate::missions::Mission> {
        self.missions.book.missions.iter().filter(move |mission| {
            mission.status != crate::missions::MissionStatus::Cancelled
                && self.conductor_thread(&mission.conductor.actor) == Some(number)
        })
    }

    /// What the missions thread `number` conducts owe its next turn, each
    /// with the words that turn reads: the cells its Conductor has not seen,
    /// newest first within the room a pane's prompt pull has, then each
    /// operator's answer waiting for it, in the line the doorbell types for
    /// a pane (D-03, D-18). None while Hide Bot is off or the thread left,
    /// when it is no Conductor (D-13).
    pub(super) fn desk_mission_owed(&self, number: u64) -> Vec<(MissionInput, String)> {
        if !self.desk_conducts(number) || self.desk_conducted(number).next().is_none() {
            return Vec::new();
        }
        let ledger = self.delivery_ledger.clone().ok();
        let language = self.interface_language();
        let mut owed = Vec::new();
        let mut bytes = super::super::status_cells::HEADING.len();
        for mission in self.desk_conducted(number) {
            let (recipient, cells) = self.conductor_cells_unseen(mission, ledger.as_deref());
            for cell in cells {
                bytes += cell.line.len() + 4 * cell.line.lines().count().max(1);
                if bytes > CELL_TEXT_BYTES {
                    break;
                }
                let text = super::super::status_cells::render(std::slice::from_ref(&cell));
                owed.push((
                    MissionInput::Cell {
                        recipient: recipient.clone(),
                        mission: mission.id.clone(),
                        cell: CellKey {
                            subject: cell.subject,
                            revision: cell.revision,
                            news: cell.news,
                            episode: cell.episode,
                        },
                    },
                    text.trim_start_matches(super::super::status_cells::HEADING)
                        .to_owned(),
                ));
            }
        }
        for mission in self.desk_conducted(number) {
            let Some(answer) = mission.answer.as_ref().filter(|_| mission.status.open()) else {
                continue;
            };
            owed.push((
                MissionInput::Answer {
                    mission: mission.id.clone(),
                    key: answer.key,
                },
                super::super::mission_events::answer_line(
                    mission.decision.as_deref().unwrap_or_default(),
                    &answer.text,
                    language,
                ),
            ));
        }
        owed
    }

    /// The words a turn reads of `owed`: the cells under the heading a
    /// pane's prompt reads them by, then the answers, each on its line.
    pub(super) fn desk_mission_text(owed: &[(MissionInput, String)]) -> String {
        let mut text = String::new();
        let cells: Vec<&str> = owed
            .iter()
            .filter(|(input, _)| matches!(input, MissionInput::Cell { .. }))
            .map(|(_, line)| line.as_str())
            .collect();
        if !cells.is_empty() {
            text.push_str(super::super::status_cells::HEADING);
            for line in cells {
                text.push_str(line);
            }
        }
        for (input, line) in owed {
            if matches!(input, MissionInput::Answer { .. }) {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(line);
                text.push('\n');
            }
        }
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
                    .push(crate::runtime::status_cells::Cell {
                        subject: cell.subject.clone(),
                        line: String::new(),
                        news: cell.news,
                        revision: cell.revision,
                        episode: cell.episode,
                        mid_turn: false,
                    });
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
