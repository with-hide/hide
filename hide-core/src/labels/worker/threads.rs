//! The Hide Bot threads a worker follows beside its panes (PRD
//! bot-thread-analysis D-01 to D-04, `super::super::thread`): the desk's
//! turn news makes and moves each one, the reader thread reads its record
//! from its checkpoint, and the same `decide` and `handle_analysis` judge
//! its turns as a pane's. What a judgment says of the thread goes back to
//! the desk as a [`ThreadLabel`] (`Runtime::take_thread_labels`).

use std::time::Instant;

use hide_session::label_transcript::{LabelEvent, LabelEventKind};
use serde_json::json;

use super::super::analysis::{LabelEnd, retain_bounded, turn_key};
use super::super::store::PaneRecord;
use super::super::thread::{RelayQuestion, ThreadFacts, ThreadNews, ThreadTranscript, ThreadTurn};
use super::{
    LabelWorker, READ_RETRY_BACKOFF, ReadFailure, ReaderJob, Schedule, UNAVAILABLE_RETRY, Unit,
    client_in, unit_name,
};
use crate::links::ledger::{LedgerUpdate, RecordedRequest, SessionIdentity, WorkAuthor};

/// Why a read refused a thread the desk no longer keeps.
pub(crate) const THREAD_GONE: &str = "thread_gone";

/// The most thread labels waiting between two takes: one a thread, kept
/// newest; past it the oldest go, logged.
const LABELS_WAITING: usize = 64;

/// A thread the worker follows: made by the desk's first turn news of it
/// since this worker started, so a thread with no new turn since an update
/// is never read (PRD Non-goals, B3).
pub(super) struct ThreadState {
    pub(super) turn: ThreadTurn,
    pub(super) generation: u64,
    /// When its conversation is read and judged, as a pane's is.
    pub(super) schedule: Schedule,
    /// The newest reply after the newest message ended unjudged.
    pub(super) unanswered: bool,
    /// The last event is the running turn's words so far, which the next
    /// read replaces ([`ThreadTranscript::running`]).
    pub(super) provisional: bool,
    pub(super) facts: Option<ThreadFacts>,
    /// The reply the relay questions were handed with, and those questions.
    pub(super) relay: Option<(u64, Vec<RelayQuestion>)>,
}

/// What Hide AI's judgment of a thread's turn says of the thread, for the
/// desk to show and keep (D-05, D-07, D-12).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ThreadLabel {
    pub(crate) number: u64,
    /// The conversation's goal, the thread's short title.
    pub(crate) title: Option<String>,
    /// The line of the turn that runs, at its start.
    pub(crate) working_line: Option<String>,
    /// At a turn's end, the reply it read and how it ended, though a newer
    /// turn may have begun since.
    pub(crate) reply: Option<(u64, LabelEnd)>,
    /// That reply's line, when the judgment stands for the thread's newest
    /// turn.
    pub(crate) line: Option<String>,
    /// The questions of the thread's sessions that reply relayed.
    pub(crate) relayed: Vec<(String, u64)>,
    /// The questions that reply asks anew, by the record's ids, each in its
    /// one sentence, and the ones the judgment read as settled.
    pub(crate) asked: Vec<(String, String)>,
    pub(crate) settled: Vec<String>,
    /// That reply did nothing but ask open questions again, which is no new
    /// one.
    pub(crate) again: bool,
}

/// What a judgment says of a thread's questions ([`ThreadLabel`]).
pub(super) struct ThreadAsks {
    pub(super) relayed: Vec<(String, u64)>,
    pub(super) asked: Vec<(String, String)>,
    pub(super) settled: Vec<String>,
    pub(super) again: bool,
}

/// What a judgment of thread `number`'s turn says of it, read from its
/// record once the judgment landed: the goal as its title and, when the
/// judgment stands for the thread's newest turn (`current`), the turn
/// start's line while the turn works or the turn end's line of `reply`; how
/// that reply ended (`end`) and the questions it relayed in any case.
pub(super) fn thread_label(
    number: u64,
    record: &PaneRecord,
    phase: super::super::analysis::AnalysisPhase,
    (reply, end): (Option<u64>, LabelEnd),
    asks: ThreadAsks,
    current: bool,
) -> ThreadLabel {
    use super::super::analysis::AnalysisPhase;
    let line = Some(record.line.clone()).filter(|line| current && !line.trim().is_empty());
    ThreadLabel {
        number,
        title: record.goal.clone(),
        working_line: line.clone().filter(|_| phase == AnalysisPhase::TurnStart),
        reply: reply
            .filter(|_| phase == AnalysisPhase::TurnEnd)
            .map(|reply| (reply, end)),
        line: line.filter(|_| phase == AnalysisPhase::TurnEnd && reply.is_some()),
        relayed: asks.relayed,
        asked: asks.asked,
        settled: asks.settled,
        again: asks.again,
    }
}

impl ThreadState {
    pub(super) fn turns(&mut self, number: u64) -> super::Turns<'_> {
        super::Turns {
            schedule: &mut self.schedule,
            working: self.turn.working,
            since: 0,
            told_first: false,
            asking: false,
            left_end_due: None,
            generation: self.generation,
            reference: Some(unit_name(&Unit::Thread(number)).into_owned()),
            tools: None,
            agent: None,
            relay: self.relay.as_ref(),
        }
    }

    fn new(turn: ThreadTurn, generation: u64) -> Self {
        Self {
            turn,
            generation,
            schedule: Schedule {
                needs_read: true,
                ..Schedule::default()
            },
            unanswered: false,
            provisional: false,
            facts: None,
            relay: None,
        }
    }
}

/// A thread's first record: its name proves itself, since a thread is one
/// conversation whatever session its bot ran it in (B19).
fn new_record(number: u64, now_unix_ms: u64) -> PaneRecord {
    let owner = unit_name(&Unit::Thread(number)).into_owned();
    PaneRecord {
        owner: Some(owner.clone()),
        proven_reference: Some(owner),
        ..PaneRecord::first_seen(0, now_unix_ms)
    }
}

impl LabelWorker {
    /// Takes the desk's turn news: a thread whose turn started or ended is
    /// read again, one met for the first time is followed from now, and a
    /// gone one leaves the worker, `labels.json` and the record's lists.
    /// Returns whether anything a row shows changed.
    pub(crate) fn observe_threads(
        &mut self,
        news: ThreadNews,
        now: Instant,
        now_unix_ms: u64,
    ) -> bool {
        let mut changed = false;
        for number in news.gone {
            if self.threads.remove(&number).is_some() {
                self.waiting.retain(|unit| *unit != Unit::Thread(number));
            }
            if self.thread_records.remove(&number).is_some() {
                self.dirty = true;
            }
            self.thread_labels.retain(|label| label.number != number);
            if let Some(client) = client_in(&self.ledger)
                && let Err(code) = client.ledger(LedgerUpdate::ThreadGone {
                    session: self.thread_session(number),
                })
            {
                crate::diagnostic!(
                    json!({"component":"labels","kind":"ledger.enqueue_failed","thread":number,"code":code})
                );
            }
        }
        for (number, turn) in news.turns {
            let record = self.thread_records.entry(number).or_insert_with(|| {
                changed = true;
                new_record(number, now_unix_ms)
            });
            if record.state_change_seq != turn.seq {
                record.state_change_seq = turn.seq;
                record.changed_unix_ms = now_unix_ms;
                self.dirty = true;
            }
            // A turn that started ends the last one's line and end, as a
            // pane that runs again does.
            if turn.working && record.end.is_some_and(|end| end != LabelEnd::Working) {
                record.line.clear();
                record.end = None;
                self.dirty = true;
                changed = true;
            }
            match self.threads.get_mut(&number) {
                Some(thread) => {
                    if thread.turn != turn {
                        thread.turn = turn;
                        thread.schedule.needs_read = true;
                        thread.schedule.read_retries = 0;
                    }
                    if turn.working {
                        thread.schedule.context_wait = None;
                    }
                }
                None => {
                    self.next_generation += 1;
                    self.threads
                        .insert(number, ThreadState::new(turn, self.next_generation));
                }
            }
        }
        self.schedule(now);
        self.persist(now);
        changed
    }

    /// The labels the judgments since the last take made, oldest first.
    pub(crate) fn take_thread_labels(&mut self) -> Vec<ThreadLabel> {
        std::mem::take(&mut self.thread_labels)
    }

    /// Thread `number`'s conversation in the record, on this worker's node.
    pub(super) fn thread_session(&self, number: u64) -> SessionIdentity {
        SessionIdentity::thread(
            self.target.strip_prefix("device:").unwrap_or(&self.target),
            number,
        )
    }

    /// Keeps what a judgment said of a thread for the desk, one label a
    /// thread: a newer one takes an older one's place, keeping what it does
    /// not say again.
    pub(super) fn note_thread_label(&mut self, label: ThreadLabel) {
        if let Some(held) = self
            .thread_labels
            .iter_mut()
            .find(|held| held.number == label.number)
        {
            let mut relayed = std::mem::take(&mut held.relayed);
            relayed.extend(label.relayed.iter().cloned());
            relayed.sort_unstable();
            relayed.dedup();
            let mut settled = std::mem::take(&mut held.settled);
            settled.extend(label.settled.iter().cloned());
            let (reply, line, asked, again) = match label.reply {
                Some(_) => (
                    label.reply,
                    label.line.clone(),
                    label.asked.clone(),
                    label.again,
                ),
                None => (
                    held.reply,
                    held.line.take(),
                    std::mem::take(&mut held.asked),
                    held.again,
                ),
            };
            *held = ThreadLabel {
                relayed,
                settled,
                reply,
                line,
                asked,
                again,
                ..label
            };
            return;
        }
        if self.thread_labels.len() >= LABELS_WAITING {
            self.thread_labels.remove(0);
            crate::diagnostic!(json!({
                "component": "labels",
                "kind": "thread.labels_capped",
                "limit": LABELS_WAITING,
            }));
        }
        self.thread_labels.push(label);
    }

    /// Hands the reader the first thread that owes a read; whether one went.
    pub(super) fn schedule_thread_read(&mut self) -> bool {
        let Some((&number, thread)) = self
            .threads
            .iter_mut()
            .find(|(_, thread)| thread.schedule.needs_read)
        else {
            return false;
        };
        thread.schedule.needs_read = false;
        let record = self.thread_records.get(&number);
        // As a pane's reader: one with its events goes on after its
        // checkpoint, one that lost them (a restart) at its last message,
        // and one with no goal yet from the start, so its first context
        // holds the requests from the first on.
        let after = if thread.schedule.events_loaded {
            record.and_then(|record| record.thread_checkpoint)
        } else if self.summaries && record.is_none_or(PaneRecord::needs_initial_context) {
            None
        } else {
            record
                .and_then(|record| record.thread_anchor)
                .map(|anchor| anchor.saturating_sub(1))
        };
        self.read_in_flight = Some(Unit::Thread(number));
        self.reader.submit_thread(ReaderJob::Thread {
            number,
            generation: thread.generation,
            after,
            from_start: !thread.schedule.events_loaded,
        });
        true
    }

    /// A thread's read landed: its events join the conversation, the record
    /// learns its requests and places, and its turn is decided.
    pub(super) fn accept_thread_read(
        &mut self,
        number: u64,
        generation: u64,
        from_start: bool,
        result: Result<ThreadTranscript, ReadFailure>,
        now: Instant,
    ) -> bool {
        if self.read_in_flight == Some(Unit::Thread(number)) {
            self.read_in_flight = None;
        }
        let asks = self.asks();
        let Some(thread) = self
            .threads
            .get_mut(&number)
            .filter(|thread| thread.generation == generation)
        else {
            return false;
        };
        let transcript = match result {
            Ok(transcript) => transcript,
            // A thread the desk let go past its cap since is gone as a
            // deleted one is.
            Err(ReadFailure::Refused(reason)) if reason == THREAD_GONE => {
                return self.observe_threads(
                    ThreadNews {
                        turns: Vec::new(),
                        gone: vec![number],
                    },
                    now,
                    crate::links::now_ms(),
                );
            }
            Err(failure) => {
                let (kind, reason) = match &failure {
                    ReadFailure::Unavailable(reason) => ("read.unavailable", reason),
                    ReadFailure::Pending(reason) => ("read.pending", reason),
                    ReadFailure::Refused(reason) => ("read.refused", reason),
                };
                let logged = format!("{kind}:{reason}");
                if thread.schedule.last_failure.as_deref() != Some(logged.as_str()) {
                    crate::diagnostic!(json!({
                        "component": "labels",
                        "kind": kind,
                        "target": self.target,
                        "thread": number,
                        "reason": reason,
                    }));
                    thread.schedule.last_failure = Some(logged);
                }
                // A thread gone since is told as gone; any other failure is
                // tried again on the backoff, then waits for its next turn.
                if !matches!(failure, ReadFailure::Refused(_)) {
                    let wait = READ_RETRY_BACKOFF
                        .get(usize::from(thread.schedule.read_retries))
                        .copied()
                        .unwrap_or(UNAVAILABLE_RETRY);
                    thread.schedule.read_retries = thread.schedule.read_retries.saturating_add(1);
                    if usize::from(thread.schedule.read_retries) <= READ_RETRY_BACKOFF.len() {
                        thread.schedule.follow_up_at = Some(now + wait);
                    }
                }
                return false;
            }
        };
        thread.schedule.last_failure = None;
        thread.schedule.read_retries = 0;
        if std::mem::take(&mut thread.provisional) {
            thread.schedule.events.pop_back();
        }
        if from_start {
            thread.schedule.events.clear();
        }
        thread
            .schedule
            .events
            .extend(transcript.events.iter().cloned());
        // The running turn's words so far stand last until the record holds
        // its reply, after every item read.
        if thread.turn.working
            && let Some(words) = transcript.running.clone()
        {
            let offset = thread
                .schedule
                .events
                .back()
                .map_or(0, |event| event.offset)
                .max(transcript.checkpoint.unwrap_or(0))
                + 1;
            thread.schedule.events.push_back(LabelEvent {
                kind: LabelEventKind::Assistant,
                at_unix_ms: crate::links::now_ms(),
                text: words,
                offset,
                images: 0,
                sender: None,
            });
            thread.provisional = true;
        }
        retain_bounded(&mut thread.schedule.events);
        thread.schedule.events_loaded = true;
        thread.unanswered = transcript.unanswered;
        if transcript.relay.is_some() {
            thread.relay.clone_from(&transcript.relay);
        }
        thread.facts = Some(transcript.facts.clone());
        let anchor = thread
            .schedule
            .events
            .iter()
            .rfind(|event| event.kind == LabelEventKind::Human)
            .map(|event| event.offset);
        let events = thread.schedule.events.make_contiguous().to_vec();
        let unanswered = thread.unanswered;
        let record = self
            .thread_records
            .entry(number)
            .or_insert_with(|| new_record(number, crate::links::now_ms()));
        record.thread_checkpoint = transcript.checkpoint.or(record.thread_checkpoint);
        record.thread_anchor = anchor.or(record.thread_anchor);
        self.dirty = true;
        // A turn the operator stopped, or one that left no words, is settled
        // unjudged, as a session's interrupted turn is.
        let mut changed = false;
        if unanswered
            && let Some(turn) = turn_key(&events)
            && (record.analysis_turn_start != Some(turn) || record.analysis_turn_end != Some(turn))
        {
            record.analysis_turn_start = Some(turn);
            record.analysis_turn_end = Some(turn);
            changed |= !record.line.is_empty() || record.end.is_some();
            record.line.clear();
            record.end = None;
        }
        self.record_thread(number, &transcript, asks);
        changed | self.decide(&Unit::Thread(number), now)
    }

    /// Writes what the read found to the record: the thread's requests and
    /// letters (D-04), its title before Hide AI named it, and its bot and
    /// places (D-09, D-11).
    fn record_thread(&self, number: u64, transcript: &ThreadTranscript, asks: bool) {
        let Some(client) = client_in(&self.ledger) else {
            return;
        };
        let session = self.thread_session(number);
        let requests: Vec<RecordedRequest> = transcript
            .events
            .iter()
            .filter(|event| {
                event.kind == LabelEventKind::Human
                    && (!event.text.trim().is_empty() || event.images > 0)
            })
            .map(|event| RecordedRequest {
                offset: event.offset,
                at_unix_ms: event.at_unix_ms,
                text: hide_session::links::cut(&event.text),
                author: WorkAuthor::Operator,
                images: event.images,
                letter_from: event.sender.clone(),
                count: 1,
                ..RecordedRequest::default()
            })
            .collect();
        let unjudged = requests
            .iter()
            .filter(|request| {
                request.letter_from.is_none()
                    && (!asks || request.at_unix_ms < self.summaries_on_since)
            })
            .map(|request| request.offset)
            .collect();
        let facts = &transcript.facts;
        for update in [
            LedgerUpdate::Thread {
                session: session.clone(),
                bot: facts.bot.clone(),
                bot_name: facts.bot_name.clone(),
                places: facts.places.clone(),
            },
            LedgerUpdate::Requests {
                session: session.clone(),
                cwd: String::new(),
                path: None,
                requests,
            },
            LedgerUpdate::Unjudged {
                session: session.clone(),
                offsets: unjudged,
            },
            LedgerUpdate::Title {
                session,
                native_title: Some(facts.title.clone()).filter(|title| !title.is_empty()),
                manual_title: None,
                settled: true,
                state: if self
                    .threads
                    .get(&number)
                    .is_some_and(|thread| thread.turn.working)
                {
                    "working".to_owned()
                } else {
                    "done".to_owned()
                },
            },
        ] {
            if let Err(code) = client.ledger(update) {
                crate::diagnostic!(
                    json!({"component":"labels","kind":"ledger.enqueue_failed","thread":number,"code":code})
                );
            }
        }
    }
}
