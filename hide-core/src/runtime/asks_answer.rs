//! Answers the operator wrote on a pane's own sheet (`확인할 것`), sent to its
//! agent as one message that names each question before its answer
//! (`crate::session_answer`; docs/ui-behavior/pane-asks.md).
//!
//! The sheet stands over the terminal, so no conversation has to be open, and
//! the words are no answer to what the terminal shows: they are typed only at
//! the agent's rest (`Typed::AtRest`, the engine's letter rule as its last
//! door), so their Enter never answers an approval. At work they join the
//! pane's waiting line (`runtime/input_queue.rs`), which types them the same
//! way at the rest after. Anything else is refused, nothing typed, with the
//! reason the sheet words.
//!
//! One answer to a question goes once: a send is refused while another one's
//! write is under way in the pane, and for a question that no longer waits,
//! which one whose answer waits in line or was just typed does not.

use super::*;
use crate::input_queue::{Agent, Failure, Line, Route};
use crate::links::ledger::SessionIdentity;
use crate::model::{ThreadInputState, TurnPhase, WaitingAnswersSnapshot};
use crate::operator_input::Unwritten;
use crate::recover::lock;
use crate::session_answer::{self, Answered};
use crate::terminal_attachments as ingress;

/// Why answers were not taken, beside the operator write's own reasons.
const PANE_GONE: &str = "pane_gone";
const PANE_CHANGED: &str = "pane_changed";
const ASLEEP: &str = "asleep";
const AGENT_ASKING: &str = "agent_asking";
/// A question the message names waits no more, or its answer already waits.
const ASKS_SETTLED: &str = "asks_settled";

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AsksAnswerPayload {
    pub pane_id: String,
    /// The session whose questions the sheet showed: another one in the pane
    /// since takes none of their answers.
    pub session_id: String,
    pub request_id: String,
    /// The one message, as `sessionAnswers` (web/src/deskQuote.ts) writes it.
    pub text: String,
}

/// `취소` on the answers a pane's sheet left waiting: the lines they stand in.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AsksTakeBackPayload {
    pub pane_id: String,
    pub request_id: String,
    pub ids: Vec<u64>,
}

#[derive(Default)]
pub(super) struct AsksAnswerWork {
    /// The panes a write of answers is under way in.
    sending: HashSet<String>,
    /// What the answers typed into each pane's session answered, until its
    /// record says so itself (`SessionFacts::answered`), so an answered
    /// question leaves the row with the Enter and is not sent again
    /// meanwhile. One a pane, of the session it runs, gone with the pane.
    typed: HashMap<String, TypedAnswers>,
}

struct TypedAnswers {
    session: SessionIdentity,
    answered: Answered,
    /// The number of the turn the newest of them came after, none for one
    /// already past or that carries no number.
    turn: Option<u64>,
}

impl AsksAnswerWork {
    /// Whether answers just typed into `pane` answered `question` of `session`.
    pub(super) fn settles(
        &self,
        pane: &str,
        session: Option<&SessionIdentity>,
        question: &str,
        asked_unix_ms: u64,
    ) -> bool {
        self.typed.get(pane).is_some_and(|typed| {
            session == Some(&typed.session) && typed.answered.settles(question, asked_unix_ms)
        })
    }

    /// Whether answers were typed into `agent`'s `session` after the turn its
    /// row still shows: they begin the next one, so what that turn ended on
    /// asks no more, and the questions left are the session's list alone.
    pub(super) fn follow(
        &self,
        agent: &SidebarAgentSnapshot,
        session: Option<&SessionIdentity>,
    ) -> bool {
        self.typed.get(&agent.pane_id).is_some_and(|typed| {
            session == Some(&typed.session) && typed.turn == Some(agent.turn.number)
        })
    }

    pub(super) fn follow_panes(&mut self, keep: &impl Fn(&str) -> bool) {
        self.typed.retain(|pane, _| keep(pane));
    }
}

impl Runtime {
    pub(super) fn answer_session_asks(&mut self, payload: AsksAnswerPayload) -> bool {
        self.answer_session_asks_answered(payload, None)
    }

    /// `session_asks_answer`: `보내기` on a pane's sheet.
    pub(crate) fn answer_session_asks_answered(
        &mut self,
        payload: AsksAnswerPayload,
        reply: Option<ThreadInputReply>,
    ) -> bool {
        let pane = payload.pane_id.clone();
        let request = payload.request_id.clone();
        match self.start_asks_answer(payload, reply.clone()) {
            Ok(changed) => changed,
            Err(reason) => {
                self.refuse_asks_answer(&pane, &request, reason, reply.as_ref());
                false
            }
        }
    }

    /// `session_asks_take_back`: the sheet has its answers back only once this
    /// says they left the line, since one on its way into the terminal does
    /// not and would be sent twice.
    pub(crate) fn take_back_asks_answers(
        &mut self,
        payload: AsksTakeBackPayload,
        reply: Option<&ThreadInputReply>,
    ) -> bool {
        let AsksTakeBackPayload {
            pane_id,
            request_id,
            ids,
        } = payload;
        if !self.input_queue.queues.take_back(&pane_id, &ids) {
            self.refuse_asks_answer(
                &pane_id,
                &request_id,
                crate::operator_input::IN_FLIGHT,
                reply,
            );
            return false;
        }
        self.forget_tries(&pane_id);
        crate::diagnostic!(serde_json::json!({
            "component": "asks_answer", "kind": "asks_answer.taken_back",
            "pane_id": pane_id, "request_id": request_id, "lines": ids,
        }));
        self.input_queue_changed();
        if let Some(reply) = reply {
            reply(Ok(ThreadInputState::TakenBack));
        }
        true
    }

    fn refuse_asks_answer(
        &self,
        pane: &str,
        request: &str,
        reason: &'static str,
        reply: Option<&ThreadInputReply>,
    ) {
        crate::diagnostic!(serde_json::json!({
            "component": "asks_answer", "kind": "asks_answer.refused",
            "pane_id": pane, "request_id": request, "reason": reason,
        }));
        if let Some(reply) = reply {
            reply(Err(reason));
        }
    }

    /// Whether `text` may go to the session it was written for: the pane
    /// still runs it, awake and asking nothing on its own screen, and every
    /// question the message names still waits for an answer. Read at the
    /// press and once more right before the words are typed.
    fn asks_answerable(
        &self,
        pane: &str,
        session_id: &str,
        text: &str,
    ) -> Result<(), &'static str> {
        let row = self.agent_row(pane).ok_or(PANE_GONE)?;
        if row.sleep.is_some() {
            return Err(ASLEEP);
        }
        if row.session_id.as_deref() != Some(session_id) {
            return Err(PANE_CHANGED);
        }
        let observation = self.delivery_observations.get(pane).ok_or(PANE_GONE)?;
        if self.queue_agent(pane).0 == Agent::Asking
            || crate::delivery::doorbell::takes_keys(observation)
                == Err(crate::delivery::doorbell::Hold::NotReady)
        {
            return Err(AGENT_ASKING);
        }
        let named = session_answer::named_questions(text);
        if named.is_empty() {
            return Err("invalid_request");
        }
        let asks = row.open_asks.as_ref().ok_or(ASKS_SETTLED)?;
        let waiting: Vec<String> = asks
            .waiting
            .iter()
            .flat_map(|line| session_answer::named_questions(&line.text))
            .collect();
        let open = |line: &String| {
            !waiting.contains(line)
                && asks
                    .items
                    .iter()
                    .any(|ask| session_answer::question_line(&ask.text) == *line)
        };
        if named.iter().all(open) {
            Ok(())
        } else {
            Err(ASKS_SETTLED)
        }
    }

    fn start_asks_answer(
        &mut self,
        payload: AsksAnswerPayload,
        reply: Option<ThreadInputReply>,
    ) -> Result<bool, &'static str> {
        let AsksAnswerPayload {
            pane_id,
            session_id,
            request_id,
            text,
        } = payload;
        if !ingress::valid_request_id(&request_id) {
            return Err("invalid_request");
        }
        if let Some(problem) = crate::operator_input::problem(&text, 0) {
            return Err(problem);
        }
        if self.asks_answer.sending.contains(&pane_id) {
            return Err(crate::operator_input::IN_FLIGHT);
        }
        self.asks_answerable(&pane_id, &session_id, &text)?;
        if self.input_route(&pane_id) == Route::Queue {
            self.queue_asks_answer(&pane_id, session_id, text, request_id)?;
            if let Some(reply) = reply {
                reply(Ok(ThreadInputState::Queued));
            }
            return Ok(true);
        }
        let observation = self.delivery_observations.get(&pane_id).ok_or(PANE_GONE)?;
        let actor = observation.actor.clone();
        let raw_pane = observation.raw_pane_id.clone();
        let Some(engine) = self
            .delivery_engine(&actor.device_id)
            .map(crate::engine::EngineHandle::new)
        else {
            return Err(if actor.device_id == self.node.as_str() {
                "unavailable"
            } else {
                "device_unreachable"
            });
        };
        let agent = self.composer_kind(&pane_id);
        let terminals: Arc<dyn hide_node_link::terminal::TerminalRoutes> =
            Arc::clone(&self.terminals);
        let gate = Arc::clone(&self.input_gate);
        self.asks_answer.sending.insert(pane_id.clone());
        // Before the write, as a waiting line's: the doorbell does not read
        // the composer as the operator's while the words land, and the turn
        // they begin is the operator's.
        self.note_hide_typing(&pane_id);
        self.turns.typing(&pane_id);
        let write = {
            let (pane_id, text) = (pane_id.clone(), text.clone());
            move |still: &dyn Fn() -> Result<(), &'static str>| {
                crate::operator_input::write(
                    terminals.as_ref(),
                    &gate,
                    &pane_id,
                    &raw_pane,
                    crate::operator_input::Typed::AtRest {
                        text: &text,
                        agent: &agent,
                        clear: &|| Ok(crate::engine::Clear::by_operator()),
                    },
                    &|| still().map(|()| engine.clone()),
                )
            }
        };
        let Some(context) = self.worker_context.clone() else {
            // Nothing moves between here and the write without a worker.
            let written = write(&|| Ok(()));
            self.finish_asks_answer(
                &pane_id,
                session_id,
                text,
                request_id,
                written,
                reply.as_ref(),
            );
            return Ok(true);
        };
        let spawned = thread::Builder::new()
            .name("hide-asks-answer".to_owned())
            .spawn({
                let pane_id = pane_id.clone();
                move || {
                    let still = || {
                        let runtime = context.runtime.upgrade().ok_or("closed")?;
                        let runtime = lock(&runtime);
                        runtime.asks_answerable(&pane_id, &session_id, &text)?;
                        runtime
                            .delivery_observations
                            .get(&pane_id)
                            .filter(|current| current.actor.same_identity(&actor))
                            .map(|_| ())
                            .ok_or(PANE_CHANGED)
                    };
                    let written = write(&still);
                    let Some(runtime) = context.runtime.upgrade() else {
                        return;
                    };
                    lock(&runtime).finish_asks_answer(
                        &pane_id,
                        session_id,
                        text,
                        request_id,
                        written,
                        reply.as_ref(),
                    );
                    drop(runtime);
                    context.notifier.notify();
                }
            });
        if spawned.is_err() {
            self.asks_answer.sending.remove(&pane_id);
            self.turns.untyped(&pane_id);
            return Err("unavailable");
        }
        Ok(true)
    }

    fn queue_asks_answer(
        &mut self,
        pane: &str,
        session_id: String,
        text: String,
        request_id: String,
    ) -> Result<(), &'static str> {
        let line = self.queue_input(pane, text, Vec::new(), 0, request_id)?;
        self.input_queue.queues.mark_answers(pane, line, session_id);
        self.input_queue_changed();
        self.note_feature_used(crate::product_analytics::Feature::PaneAnswer);
        Ok(())
    }

    /// The write came back. An agent that began to work between the press and
    /// the typing takes the answers at its next rest, as one already at work.
    fn finish_asks_answer(
        &mut self,
        pane: &str,
        session_id: String,
        text: String,
        request_id: String,
        written: Result<(), Unwritten>,
        reply: Option<&ThreadInputReply>,
    ) {
        self.asks_answer.sending.remove(pane);
        let request = request_id.clone();
        if written.is_err() && written != Err(Unwritten::Uncertain) {
            self.turns.untyped(pane);
        }
        let taken = match written {
            Ok(()) => {
                // The strip over a conversation's box goes with the words it
                // showed, which the write found gone.
                self.note_leftover(pane, None, false);
                self.note_delivery_reply(pane, "asks_answer");
                self.record_operator_submit(pane);
                self.note_answers_typed(pane, &text);
                self.relay_open_asks();
                self.note_feature_used(crate::product_analytics::Feature::PaneAnswer);
                Ok(ThreadInputState::Sent)
            }
            Err(Unwritten::Busy("agent_busy")) => self
                .queue_asks_answer(pane, session_id, text, request_id)
                .map(|()| ThreadInputState::Queued),
            Err(unwritten) => {
                if let Unwritten::Holds(words) = &unwritten {
                    self.note_leftover(pane, Some(words.clone()), true);
                }
                Err(unwritten.reason())
            }
        };
        match taken {
            Ok(state) => {
                if let Some(reply) = reply {
                    reply(Ok(state));
                }
            }
            Err(reason) => self.refuse_asks_answer(pane, &request, reason, reply),
        }
    }

    /// `text` was typed into `pane`: the questions it names are answered on
    /// the row from now on, before the session's record is read again. Words
    /// that name none are the record's to read.
    pub(super) fn note_answers_typed(&mut self, pane: &str, text: &str) {
        if session_answer::named_questions(text).is_empty() {
            return;
        }
        let Some((session, turn)) = self.agent_row(pane).and_then(|row| {
            let over = row.turn.phase != TurnPhase::Working && row.turn.number != 0;
            let session = row.open_asks.as_ref()?.session.clone();
            Some((session, over.then_some(row.turn.number)))
        }) else {
            return;
        };
        let typed = self
            .asks_answer
            .typed
            .entry(pane.to_owned())
            .or_insert_with(|| TypedAnswers {
                session: session.clone(),
                answered: Answered::default(),
                turn,
            });
        if typed.session != session {
            typed.session = session;
            typed.answered = Answered::default();
        }
        typed.turn = turn;
        typed.answered.note(text, unix_milliseconds());
    }

    /// Whether what the line `id` of `pane` answers (its first line with
    /// none) still waits: the pane runs the session it was written for and
    /// each question it names is still asked. None while that is not known,
    /// before the session's record was read; a line that is no sheet's
    /// answers stands, and so does one in its session while nothing keeps the
    /// questions.
    pub(super) fn queued_answers_stand(&self, pane: &str, id: Option<u64>) -> Option<bool> {
        let Some((session, text)) = self
            .input_queue
            .queues
            .line(pane, id)
            .and_then(|line| Some((line.answers.as_deref()?, line.text.as_str())))
        else {
            return Some(true);
        };
        let row = self.agent_row(pane)?;
        if row.session_id.as_deref()? != session {
            return Some(false);
        }
        if !super::backlog::summaries_on(self.ai_settings.as_ref()) {
            return Some(true);
        }
        self.snapshot
            .link_summaries
            .as_ref()?
            .projects
            .values()
            .flat_map(|project| &project.work)
            .find(|work| work.session.session_id == session)?;
        let asked = |line: &String| {
            row.open_asks.as_ref().is_some_and(|asks| {
                asks.items
                    .iter()
                    .any(|ask| session_answer::question_line(&ask.text) == *line)
            })
        };
        Some(session_answer::named_questions(text).iter().all(asked))
    }

    /// Whether answers wait in any pane's line.
    pub(super) fn answers_wait(&self) -> bool {
        self.input_queue
            .queues
            .panes
            .values()
            .flat_map(|queue| &queue.lines)
            .any(|line| !session_answer::named_questions(&line.text).is_empty())
    }

    /// The answers to a session's questions that wait in `pane`'s line.
    pub(super) fn waiting_answers(&self, pane: &str) -> Vec<WaitingAnswersSnapshot> {
        let over_words = self
            .leftover_snapshot(pane)
            .is_some_and(|words| words.refused);
        let answers = |line: &Line| !session_answer::named_questions(&line.text).is_empty();
        let Some(queue) = self.input_queue.queues.panes.get(pane) else {
            return Vec::new();
        };
        let resumes = queue.paused
            && queue
                .lines
                .iter()
                .all(|line| answers(line) && line.failure != Some(Failure::Uncertain));
        queue
            .lines
            .iter()
            .filter(|line| answers(line))
            .map(|line| WaitingAnswersSnapshot {
                line: line.id,
                text: line.text.clone(),
                session_id: line.answers.clone(),
                paused: queue.paused,
                resumes,
                typing: queue.typing == Some(line.id),
                over_words: queue.paused && over_words,
                failure: line.failure,
            })
            .collect()
    }
}
