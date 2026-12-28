//! The whole answer the turn card's `전체 보기` opens: the agent's last
//! message in the turn the shown request began, read where the session runs.
//!
//! The row carries only the message's first lines
//! (`request_view::TurnAnswerSnapshot`), so a card the operator never opens
//! sends no long answer with every change; the text rides the snapshot for
//! the one answer the operator opened, as a mission node's brief does
//! (`mission_brief.rs`). The read is the backlog origin's: the link record
//! names the session's file and folder, and the session's own node answers
//! that one turn (`Call::SessionWorkTurn`), checked against the witness the
//! turn's judged end kept, on a worker thread off the lock. One read runs at a
//! time and only the newest asked waits behind it.
//!
//! The sheet of a pane that asks reads its open question's answer the same
//! way (`ask_context_read`): the session's record keeps the turn each question
//! was asked in, so one asked many turns ago is read too, and the message
//! that holds the question's sentence is why it was asked.

#[cfg(test)]
use schemars::JsonSchema;
use std::sync::Arc;

use hide_node_link::protocol::Call;
use hide_session::label_transcript::WorkTurn;
use serde::{Deserialize, Serialize};

use super::Runtime;
use crate::links::ledger::{LedgerAnswer, LedgerCall, MissedWork, SessionIdentity};
use crate::links::worker::LinkClient;
use crate::model::ReadPhase;
use crate::node_access::NodeLink;

/// How long the session's node is given to answer.
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// The answer the operator opened, for one card or one question at a time.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "TurnAnswerRead"))]
pub struct TurnAnswerReadSnapshot {
    pub pane_id: Option<String>,
    /// The offset of the request whose turn it answers, for a turn card.
    pub offset: Option<u64>,
    /// The question it asks, by its id on the row, for a pane's sheet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    /// Absent while nothing was asked.
    pub phase: Option<ReadPhase>,
    pub text: Option<String>,
    /// The question's sentence in `text`, when the record kept one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TurnAnswerReadPayload {
    pub pane_id: String,
    pub offset: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AskContextReadPayload {
    pub pane_id: String,
    /// The question's id, as the row's `open_asks` lists it.
    pub id: String,
}

/// What one read needs, taken under the lock.
struct Asked {
    pane_id: String,
    session: SessionIdentity,
    message: Message,
}

/// Which message of which turn a read answers.
enum Message {
    /// The last one of the turn at `offset`, `reply_bytes` long.
    Last {
        offset: u64,
        witness: String,
        reply_bytes: u64,
    },
    /// The one the record's question `id` was asked in.
    Asking { id: String },
}

#[derive(Default)]
pub(super) struct TurnAnswerWork {
    generation: u64,
    running: bool,
    pending: Option<(u64, Asked)>,
}

impl Runtime {
    /// `turn_answer_read`: the card's `전체 보기` was pressed.
    pub(super) fn turn_answer_read(&mut self, payload: TurnAnswerReadPayload) -> bool {
        let shown = &self.snapshot.turn_answer;
        if shown.pane_id.as_deref() == Some(payload.pane_id.as_str())
            && shown.offset == Some(payload.offset)
            && shown.phase != Some(ReadPhase::Failed)
        {
            return false;
        }
        let asked = self.asked_answer(&payload);
        self.read_shown_answer(
            TurnAnswerReadSnapshot {
                pane_id: Some(payload.pane_id),
                offset: Some(payload.offset),
                ..Default::default()
            },
            asked,
        )
    }

    /// `ask_context_read`: the sheet opened a question, to say why it was
    /// asked.
    pub(super) fn ask_context_read(&mut self, payload: AskContextReadPayload) -> bool {
        let shown = &self.snapshot.turn_answer;
        if shown.pane_id.as_deref() == Some(payload.pane_id.as_str())
            && shown.ask.as_deref() == Some(payload.id.as_str())
            && shown.phase != Some(ReadPhase::Failed)
        {
            return false;
        }
        let asked = self
            .agent_row(&payload.pane_id)
            .ok_or("ask_context_row_gone")
            .and_then(|row| row.open_asks.as_ref().ok_or("ask_context_settled"))
            .map(|asks| Asked {
                pane_id: payload.pane_id.clone(),
                session: asks.session.clone(),
                message: Message::Asking {
                    id: payload.id.clone(),
                },
            });
        self.read_shown_answer(
            TurnAnswerReadSnapshot {
                pane_id: Some(payload.pane_id),
                ask: Some(payload.id),
                ..Default::default()
            },
            asked,
        )
    }

    /// Shows `shown` as being read and reads what it `asked`.
    fn read_shown_answer(
        &mut self,
        shown: TurnAnswerReadSnapshot,
        asked: Result<Asked, &'static str>,
    ) -> bool {
        self.turn_answer_work.generation = self.turn_answer_work.generation.wrapping_add(1);
        let generation = self.turn_answer_work.generation;
        let pane_id = shown.pane_id.clone().unwrap_or_default();
        self.snapshot.turn_answer = TurnAnswerReadSnapshot {
            phase: Some(ReadPhase::Reading),
            ..shown
        };
        let asked = match asked {
            Ok(asked) => asked,
            Err(code) => {
                self.fail_turn_answer(&pane_id, code);
                return true;
            }
        };
        if self.turn_answer_work.running {
            self.turn_answer_work.pending = Some((generation, asked));
        } else {
            self.start_turn_answer_read(generation, asked);
        }
        true
    }

    /// The row's session, the turn's witness and the message's length: an
    /// answer the card offered whole has all three.
    fn asked_answer(&self, payload: &TurnAnswerReadPayload) -> Result<Asked, &'static str> {
        let row = self
            .snapshot
            .navigator
            .agents
            .iter()
            .chain(
                self.snapshot
                    .status
                    .remote
                    .iter()
                    .filter_map(|remote| remote.session.as_ref())
                    .flat_map(|session| session.agents.iter()),
            )
            .find(|row| row.pane_id == payload.pane_id)
            .ok_or("turn_answer_row_gone")?;
        let facts = row.row_facts.as_ref().ok_or("turn_answer_unread")?;
        let witness = facts
            .recent_turns
            .iter()
            .find(|turn| turn.offset == payload.offset)
            .and_then(|turn| turn.witness.clone())
            .ok_or("turn_answer_unjudged")?;
        let reply = facts
            .replies
            .iter()
            .find(|reply| reply.request_offset == payload.offset)
            .ok_or("turn_answer_unread")?;
        let session = SessionIdentity {
            device_id: row.device_id.0.clone(),
            agent: hide_session::Agent::from_kind(&row.agent_kind)
                .ok_or("turn_answer_unreadable")?
                .as_str()
                .to_owned(),
            session_id: row.session_id.clone().ok_or("turn_answer_unread")?,
        };
        Ok(Asked {
            pane_id: payload.pane_id.clone(),
            session,
            message: Message::Last {
                offset: payload.offset,
                witness,
                reply_bytes: reply.bytes,
            },
        })
    }

    /// A read of the whole last answer of the turn at `offset` in `pane_id`,
    /// to run on a worker: the answer an automation's run passes on to its
    /// next run (PRD automations D-10).
    pub(super) fn whole_answer_reader(
        &mut self,
        pane_id: String,
        offset: u64,
    ) -> Result<impl FnOnce() -> Result<String, String> + Send + 'static, &'static str> {
        let asked = self.asked_answer(&TurnAnswerReadPayload { pane_id, offset })?;
        let client = self
            .links_work
            .client
            .clone()
            .ok_or("turn_answer_record_unavailable")?;
        let (_, node) = self
            .linked_node(&asked.session.device_id)
            .map_err(|_| "turn_answer_device_unavailable")?;
        Ok(move || {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                read_answer(&client, node, &asked).map(|read| read.text)
            }))
            .unwrap_or_else(|_| Err("turn_answer_reader_stopped".into()))
        })
    }

    fn start_turn_answer_read(&mut self, generation: u64, asked: Asked) {
        let pane_id = asked.pane_id.clone();
        let Some(client) = self.links_work.client.clone() else {
            self.fail_turn_answer(&pane_id, "turn_answer_record_unavailable");
            return;
        };
        let node = match self.linked_node(&asked.session.device_id) {
            Ok((_, node)) => node,
            Err(_) => {
                self.fail_turn_answer(&pane_id, "turn_answer_device_unavailable");
                return;
            }
        };
        self.turn_answer_work.running = true;
        let spawned = self.spawn_issue_worker(
            "turn-answer",
            move || {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    read_answer(&client, node, &asked)
                }))
                .unwrap_or_else(|_| Err("turn_answer_reader_stopped".into()))
            },
            move |runtime, result| runtime.finish_turn_answer(generation, result),
        );
        if let Err(error) = spawned {
            self.turn_answer_work.running = false;
            crate::diagnostic!(serde_json::json!({
                "component": "turn_card", "kind": "turn_answer.worker_unavailable", "error": error,
            }));
            self.fail_turn_answer(&pane_id, "turn_answer_worker_unavailable");
        }
    }

    fn finish_turn_answer(&mut self, generation: u64, result: Result<Read, String>) -> bool {
        self.turn_answer_work.running = false;
        let mut changed = false;
        if generation == self.turn_answer_work.generation {
            let pane_id = self
                .snapshot
                .turn_answer
                .pane_id
                .clone()
                .unwrap_or_default();
            match result {
                Ok(Read { text, quote }) => {
                    self.snapshot.turn_answer.phase = Some(ReadPhase::Ready);
                    self.snapshot.turn_answer.text = Some(text);
                    self.snapshot.turn_answer.quote = quote;
                }
                Err(code) => self.fail_turn_answer(&pane_id, &code),
            }
            changed = true;
        }
        if let Some((next, asked)) = self.turn_answer_work.pending.take() {
            self.start_turn_answer_read(next, asked);
            changed = true;
        }
        changed
    }

    /// The card says the whole answer could not be read; why goes to the
    /// log, since the operator can act on none of it (design principle 13).
    fn fail_turn_answer(&mut self, pane_id: &str, code: &str) {
        crate::diagnostic!(serde_json::json!({
            "component": "turn_card", "kind": "turn_answer.read_failed",
            "pane_id": pane_id, "code": code,
        }));
        self.snapshot.turn_answer.phase = Some(ReadPhase::Failed);
        self.snapshot.turn_answer.text = None;
    }
}

/// One message, and the sentence in it a question was asked with.
struct Read {
    text: String,
    quote: Option<String>,
}

/// The line that says where `asked` was put to the operator. A question a
/// message closed and the turn after listed again is a new line in the same
/// words with no sentence of its own, so the newest line before it that has
/// one says so.
fn asked_first<'a>(missed: &'a [MissedWork], asked: &'a MissedWork) -> &'a MissedWork {
    if asked.quote.is_some() {
        return asked;
    }
    missed
        .iter()
        .filter(|before| {
            before.kind == asked.kind
                && before.quote.is_some()
                && before.turn_offset < asked.turn_offset
                && before.text.trim() == asked.text.trim()
        })
        .max_by_key(|before| before.turn_offset)
        .unwrap_or(asked)
}

/// Reads the turn on the session's node and keeps the one message asked for.
fn read_answer(
    client: &LinkClient,
    node: Arc<dyn NodeLink>,
    asked: &Asked,
) -> Result<Read, String> {
    let LedgerAnswer::Record(record) = client.call(LedgerCall::Record(asked.session.clone()))?
    else {
        return Err("turn_answer_record_invalid".into());
    };
    let cwd = record.cwd.clone().ok_or("turn_answer_record_unplaced")?;
    let agent =
        hide_session::Agent::from_kind(&asked.session.agent).ok_or("turn_answer_unreadable")?;
    let missed = match &asked.message {
        Message::Last { .. } => None,
        Message::Asking { id } => Some(asked_first(
            &record.missed,
            record
                .missed
                .iter()
                .find(|missed| missed.id == *id)
                .ok_or("ask_context_unrecorded")?,
        )),
    };
    let (offset, witness) = match (&asked.message, missed) {
        (
            Message::Last {
                offset, witness, ..
            },
            _,
        ) => (*offset, witness.clone()),
        (Message::Asking { .. }, missed) => {
            let missed = missed.ok_or("ask_context_unrecorded")?;
            let witness = missed.turn_witness.clone();
            (
                missed.turn_offset,
                witness.ok_or("ask_context_unwitnessed")?,
            )
        }
    };
    let turn = crate::node_access::call_as::<WorkTurn>(
        node.as_ref(),
        Call::SessionWorkTurn {
            request: hide_session::label_transcript::WorkTurnRequest {
                agent,
                session_id: asked.session.session_id.clone(),
                path: record.path.clone(),
                cwd,
                offset,
                witness,
            },
        },
        READ_TIMEOUT,
    )
    .map_err(|error| error.to_string())?;
    let quote = missed.and_then(|missed| missed.quote.as_deref());
    let text = match &asked.message {
        // The turn's text is its messages joined by line breaks, so its last
        // `reply_bytes` are the message the card's head was taken from.
        Message::Last { reply_bytes, .. } => last_message(&turn.assistant, *reply_bytes),
        Message::Asking { .. } => asking_message(&turn, quote).ok_or("ask_context_empty")?,
    };
    Ok(Read {
        text: text.to_owned(),
        quote: quote.map(str::to_owned),
    })
}

/// The newest of the turn's messages that holds the question's sentence, read
/// as Hide AI's quote check reads it, or the turn's last one for a question
/// kept without its sentence.
fn asking_message<'a>(turn: &'a WorkTurn, quote: Option<&str>) -> Option<&'a str> {
    let quote = quote.map(crate::labels::quote_form);
    let said = || turn.said().filter(|said| !said.trim().is_empty());
    quote
        .filter(|quote| !quote.is_empty())
        .and_then(|quote| {
            said().rfind(|said| crate::labels::quote_form(said).contains(quote.as_str()))
        })
        .or_else(|| said().next_back())
}

/// The last `bytes` of `text` with its trailing line breaks left out, or the
/// whole text when it is shorter or the cut would split a character.
fn last_message(text: &str, bytes: u64) -> &str {
    let text = text.trim_end_matches('\n');
    usize::try_from(bytes)
        .ok()
        .and_then(|bytes| text.len().checked_sub(bytes))
        .filter(|start| text.is_char_boundary(*start))
        .map_or(text, |start| &text[start..])
}

#[cfg(test)]
mod tests {
    use super::{asking_message, last_message};
    use hide_session::label_transcript::WorkTurn;

    /// The message a question was asked in, not the notes the agent wrote on
    /// the way to it or after it; a node that does not say where each message
    /// begins gives the whole turn.
    #[test]
    fn why_a_question_was_asked_is_the_message_that_holds_its_sentence() {
        let (note, asking, after) = (
            "문서를 읽어 볼게요.",
            "토스가 하루 빨라요.\n\n**어느 쪽을** 먼저 할까요?",
            "목록은 다 됐어요.",
        );
        let assistant = [note, asking, after].join("\n");
        let mut turn = WorkTurn {
            request: "결제를 붙여줘".into(),
            messages: vec![0, note.len() + 1, note.len() + asking.len() + 2],
            assistant: assistant.clone(),
        };
        let quote = Some("어느 쪽을 먼저 할까요?");
        assert_eq!(asking_message(&turn, quote), Some(asking));
        assert_eq!(asking_message(&turn, None), Some(after));
        turn.messages.clear();
        assert_eq!(asking_message(&turn, quote), Some(assistant.as_str()));
        turn.assistant.clear();
        assert_eq!(asking_message(&turn, quote), None);
    }

    #[test]
    fn the_last_message_is_cut_from_the_turns_text_by_its_length() {
        let last = "네, 실제로 생길 수 있습니다.\n| 상황 | 예 |";
        let turn = format!("먼저 확인해 볼게요\n{last}\n");
        assert_eq!(last_message(&turn, last.len() as u64), last);
        assert_eq!(last_message("짧음", 100), "짧음");
        // A length that falls inside a character keeps the whole text.
        assert_eq!(last_message("가나", 2), "가나");
    }
}
