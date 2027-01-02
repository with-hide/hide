//! What Hide AI's label pipeline reads of a Hide Bot thread and what it
//! says back (PRD bot-thread-analysis D-01 to D-07, D-12): the desk tells
//! this Mac's label worker when a thread's turn starts and ends, the
//! worker's reader copies the thread's items after its checkpoint, and each
//! judgment comes back as a [`ThreadLabel`]: the title, the working line,
//! the reply's line and question and the questions it relayed. Nothing here
//! is stored but what a label leaves on the thread's line.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::json;

use super::super::Runtime;
use crate::desk::thread_store::{StandingQuestion, ThreadVerdict};
use crate::labels::analysis::LabelEnd;
use crate::labels::thread::{
    RelayQuestion, ThreadFacts, ThreadNews, ThreadTranscript, ThreadTurn, events_after,
};
use crate::labels::worker::ThreadLabel;

/// The most thread numbers gone that wait for this Mac's worker: one that
/// never runs takes none, so past it the oldest are dropped, logged.
const GONE_WAITING: usize = 256;

/// What a read of a thread found under the runtime's lock.
pub(crate) enum ThreadRead {
    Ready(Box<ThreadTranscript>),
    /// The desk let the body go: the reader reads its file after the lock
    /// is let go, and fills the events in.
    File {
        dir: PathBuf,
        transcript: Box<ThreadTranscript>,
    },
    /// Deleted, or let go past the cap.
    Gone,
}

/// The label pipeline's side of the desk, never stored: the turn news this
/// Mac's worker has not taken, the questions each thread's last reply was
/// handed, and the working line of each turn that runs.
#[derive(Debug, Default)]
pub(in crate::runtime) struct DeskLabels {
    news: BTreeMap<u64, ThreadTurn>,
    gone: BTreeSet<u64>,
    /// Moves on every start and end, so a thread told twice is news twice.
    seq: u64,
    relay: BTreeMap<u64, (u64, Vec<RelayQuestion>)>,
    /// Each thread's last reply whose turn asked by a card, or may have
    /// ([`Runtime::desk_label_carded`]).
    carded: BTreeMap<u64, Carded>,
    working: BTreeMap<u64, String>,
    /// Whether the rows last took Hide AI's titles (B3).
    titled: Option<bool>,
}

/// A reply whose turn asked the operator by a card.
#[derive(Clone, Copy, Debug)]
struct Carded {
    reply: u64,
    /// The turn put up a question card, or its mission asked in it.
    asked: bool,
    /// When the turn began: a mission that asked since asked in it.
    began_ms: u64,
}

impl Runtime {
    /// Thread `thread`'s turn started (`working`) or ended, which its
    /// conversation's analysis is read on, in place of a pane's screen (D-01,
    /// D-03). The line of a turn that ended goes with it, as a session's.
    pub(super) fn desk_label_turn(&mut self, thread: u64, working: bool) {
        let labels = &mut self.desk.labels;
        labels.seq += 1;
        let turn = ThreadTurn {
            working,
            seq: labels.seq,
        };
        labels.news.insert(thread, turn);
        if !working && labels.working.remove(&thread).is_some() {
            self.desk.threads.moved(thread);
        }
        if let Some(services) = self.label_services.as_ref() {
            services.wake_local();
        }
    }

    /// The questions of thread `thread`'s sessions that its reply `reply`
    /// was handed, which the same turn end judges (D-12, B8).
    pub(super) fn desk_label_relay(
        &mut self,
        thread: u64,
        reply: u64,
        questions: Vec<RelayQuestion>,
    ) {
        if questions.is_empty() {
            self.desk.labels.relay.remove(&thread);
        } else {
            self.desk.labels.relay.insert(thread, (reply, questions));
        }
    }

    /// Thread `thread`'s turn, begun at `began_ms`, ended with reply `reply`;
    /// `card` says it put up a question card. Whatever Hide AI reads in the
    /// words beside a card, the thread's or its mission's, the thread asks by
    /// the card alone, and not again once the operator answered it or put it
    /// away.
    pub(super) fn desk_label_carded(&mut self, thread: u64, reply: u64, card: bool, began_ms: u64) {
        let asked = card || self.desk_mission_asked_since(thread, began_ms);
        let carded = Carded {
            reply,
            asked,
            began_ms,
        };
        self.desk.labels.carded.insert(thread, carded);
    }

    /// Whether a mission thread `thread` conducts asks the operator now and
    /// first did so at or after `began_ms`.
    fn desk_mission_asked_since(&self, thread: u64, began_ms: u64) -> bool {
        let line = self.desk.threads.line(thread);
        line.is_some_and(|line| {
            let asks = self.desk_thread_mission_asks(line);
            asks.iter().any(|(since, _)| *since >= began_ms)
        })
    }

    /// Threads `numbers` left: their conversation leaves the worker and the
    /// record's lists (D-14, B17).
    pub(super) fn desk_label_gone(&mut self, numbers: &[u64]) {
        let labels = &mut self.desk.labels;
        for number in numbers {
            labels.news.remove(number);
            labels.relay.remove(number);
            labels.carded.remove(number);
            labels.working.remove(number);
            labels.gone.insert(*number);
        }
        let over = labels.gone.len().saturating_sub(GONE_WAITING);
        if over > 0 {
            let dropped: Vec<u64> = labels.gone.iter().take(over).copied().collect();
            for number in &dropped {
                labels.gone.remove(number);
            }
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.label_gone_capped",
                "dropped": dropped.len(), "limit": GONE_WAITING,
            }));
        }
        if let Some(services) = self.label_services.as_ref() {
            services.wake_local();
        }
    }

    /// The threads' news since this Mac's worker last took it.
    pub(crate) fn take_thread_news(&mut self) -> ThreadNews {
        let labels = &mut self.desk.labels;
        ThreadNews {
            turns: std::mem::take(&mut labels.news).into_iter().collect(),
            gone: std::mem::take(&mut labels.gone).into_iter().collect(),
        }
    }

    /// Thread `number`'s items after `after`, with what names and places it
    /// (D-03, D-09, D-11), for the label worker's reader. A body the desk let
    /// go is left for the reader to read from its file.
    pub(crate) fn desk_thread_transcript(&self, number: u64, after: Option<u64>) -> ThreadRead {
        let Some(line) = self.desk.threads.line(number) else {
            return ThreadRead::Gone;
        };
        let bot = self.desk.bots.owner(line.bot.as_deref()).to_owned();
        let bot_name = self
            .desk
            .bots
            .names()
            .and_then(|names| names.get(&bot).cloned())
            .unwrap_or_else(|| bot.clone());
        let places = line
            .projects
            .iter()
            .filter_map(|project| {
                self.catalog_workspaces()
                    .find(|workspace| workspace.id == project.id)
                    .map(|workspace| (workspace.device_id.clone(), workspace.path.clone()))
            })
            .collect();
        let mut transcript = Box::new(ThreadTranscript {
            facts: ThreadFacts {
                bot,
                bot_name,
                title: super::threads::thread_title(line),
                places,
            },
            relay: self.desk.labels.relay.get(&number).cloned(),
            running: self
                .desk
                .seats
                .iter()
                .find_map(|(_, seat)| seat.turn.as_ref().filter(|turn| turn.thread == number))
                .map(|turn| turn.answer.text().to_owned())
                .filter(|words| !words.trim().is_empty()),
            ..ThreadTranscript::default()
        });
        match self.desk.threads.body(number) {
            Some(body) => {
                let (events, checkpoint, unanswered) =
                    events_after(&body.conversation.items, after);
                transcript.events = events;
                transcript.checkpoint = checkpoint;
                transcript.unanswered = unanswered;
                ThreadRead::Ready(transcript)
            }
            None => match self.desk.threads.dir() {
                Some(dir) => ThreadRead::File { dir, transcript },
                None => ThreadRead::Gone,
            },
        }
    }

    /// What the label worker's judgments said of threads: the title stays
    /// on the thread's line (D-05), the working line while its turn runs
    /// (D-07), and the reply's line and question as its verdict (D-30 of
    /// PRD hide-bot-threads), with the questions it relayed (D-12). A label
    /// for a thread gone, or with Hide Bot off, is dropped. Returns whether
    /// a row changed.
    pub(crate) fn desk_thread_labels(&mut self, labels: Vec<ThreadLabel>) -> bool {
        if !self.desk.stored.settings.enabled {
            return false;
        }
        let mut changed = false;
        for label in labels {
            changed |= self.desk_thread_label(label);
        }
        if changed {
            self.compose_desk_threads();
            self.compose_desk_mentions();
        }
        changed
    }

    fn desk_thread_label(&mut self, label: ThreadLabel) -> bool {
        let thread = label.number;
        if self.desk.threads.line(thread).is_none() {
            return false;
        }
        let running = self
            .desk
            .seats
            .iter()
            .any(|(_, seat)| seat.turn.as_ref().is_some_and(|turn| turn.thread == thread));
        // The operator's own words after the reply, in the conversation or in
        // line, answer what it asks; a letter's or a wake's do not.
        let answered = label.reply.is_some_and(|(reply, _)| {
            self.desk.threads.body(thread).is_some_and(|body| {
                body.queued.iter().any(|one| one.author.is_operator())
                    || body.conversation.items.iter().any(|item| {
                        matches!(item, crate::model::DeskItem::User { id, author, .. }
                            if *id > reply && author.is_operator())
                    })
            })
        });
        // A mission's question can reach its record after the turn that asked
        // it ended, so both are looked at.
        let carded = self
            .desk
            .labels
            .carded
            .get(&thread)
            .copied()
            .filter(|one| one.asked || self.desk_mission_asked_since(thread, one.began_ms))
            .map(|one| one.reply);
        let asks_no_one = label.reply.is_some_and(|(reply, _)| {
            carded == Some(reply) || self.desk_reply_to_lead(thread, reply)
        });
        let mut changed = false;
        // A newer reply supersedes the row's summary, but it cannot unsay a
        // question an earlier reply conveyed.
        if let Some((reply, _)) = label.reply
            && self.desk_asks_replied(thread, &label.relayed, reply)
        {
            self.desk.threads.moved(thread);
            changed = true;
        }
        let threads = &self.desk.threads;
        let returned = threads
            .line(thread)
            .is_some_and(|line| threads.returned(line));
        let held = self.desk.threads.line_mut(thread).expect("checked above");
        let mut line_moved = false;
        if label.title.is_some() && held.ai_title != label.title {
            held.ai_title.clone_from(&label.title);
            line_moved = true;
        }
        let said = label.line.clone();
        line_moved |= held.settle_questions(&label.settled);
        // A turn began over the reply before its question was read: it waits
        // all the same.
        let asked = label.asked.first().map(|(_, text)| text.clone());
        let ids: Vec<String> = label.asked.into_iter().map(|(id, _)| id).collect();
        if let Some((reply, LabelEnd::Question)) = label.reply
            && (running || label.line.is_none() || held.last_reply != Some(reply))
            && !answered
            && !asks_no_one
            && !label.again
            && let Some(line) = asked
        {
            held.stands(StandingQuestion {
                reply,
                line,
                at_ms: held.last_at_ms,
                ids: ids.clone(),
            });
            held.reporting |= returned;
            line_moved = true;
        }
        // How an answer ended holds though a report woke the thread again
        // before this came.
        if let Some((reply, end)) = label.reply {
            line_moved |= held.answer_judged(reply, end);
        }
        if let (Some((reply, end)), Some(line)) = (label.reply, label.line)
            && held.last_reply == Some(reply)
        {
            // Words the operator already queued answer the question, so a
            // late verdict never puts the thread back on Needs You, and one
            // that only asks an open question again asks nothing new.
            let asks = end == LabelEnd::Question && !(label.again && held.asks());
            let verdict = ThreadVerdict {
                reply,
                line,
                question: asks && !running && !answered && !asks_no_one,
                end: Some(end),
                ids,
            };
            if held.verdict.as_ref() != Some(&verdict) {
                held.verdict = Some(verdict);
                // Read after its reply went back: the answer goes on with the
                // work that reply was of.
                held.reporting |= returned && held.asks();
                line_moved = true;
            }
        }
        let copy = held.host.zip(held.copied);
        if line_moved {
            self.desk.threads.line_changed(thread);
            changed = true;
        }
        if !running {
            changed |= self.desk_room_judged(thread);
        }
        if let (Some((reply, end)), Some((host, copied))) = (label.reply, copy)
            && copied.reply == reply
        {
            changed |= self.desk_label_copied(host, copied.item, end, said);
        }
        if let Some(working) = label.working_line
            && running
            && self.desk.labels.working.get(&thread) != Some(&working)
        {
            self.desk.labels.working.insert(thread, working);
            self.desk.threads.moved(thread);
            changed = true;
        }
        changed
    }

    /// Whether reply `reply`, in a guest's own seat `thread` or in the thread
    /// it takes part in, answers a call of the bot that leads that thread and
    /// no words of the operator's: what it asks is that bot's to answer or to
    /// ask on, since it alone asks the operator (mission-194, M4).
    fn desk_reply_to_lead(&self, thread: u64, reply: u64) -> bool {
        use crate::model::DeskItem;
        let Some((line, body)) = self.desk.threads.parts(thread) else {
            return false;
        };
        let items = body.conversation.items.iter().rev();
        let mut before = items.skip_while(|item| item.id() != reply);
        let Some(DeskItem::Reply { bot, .. }) = before.next() else {
            return false;
        };
        let seat = line.is_guest_seat();
        let guest = bot.as_deref().filter(|bot| line.guest_of(bot).is_some());
        (seat || guest.is_some())
            && before
                .find_map(|item| match item {
                    DeskItem::User { author, .. } if author.is_operator() => Some(false),
                    DeskItem::User { call, .. } => {
                        let to = call.as_ref().map(|call| call.to.as_str());
                        (seat || to == guest).then_some(true)
                    }
                    _ => None,
                })
                .unwrap_or(false)
    }

    /// Hide AI read the guest's reply that stands in thread `host` as `item`
    /// to end as `end`, in the line `said`: it is that thread's to show and
    /// to be read by, while a question it ends on is called from the guest's
    /// own seat, and one the thread's own bot still waits on stays the
    /// thread's. Whether that moved the thread's line.
    fn desk_label_copied(
        &mut self,
        host: u64,
        item: u64,
        end: LabelEnd,
        said: Option<String>,
    ) -> bool {
        let Some(line) = self.desk.threads.line_mut(host) else {
            return false;
        };
        let mut moved = line.answer_judged(item, end);
        let asks = line.verdict.as_ref().is_some_and(|held| held.question);
        if let Some(said) = said.filter(|_| line.last_reply == Some(item) && !asks) {
            let verdict = ThreadVerdict {
                reply: item,
                line: said,
                question: false,
                end: Some(end),
                ids: Vec::new(),
            };
            moved |= line.verdict.as_ref() != Some(&verdict);
            line.verdict = Some(verdict);
        }
        if moved {
            self.desk.threads.line_changed(host);
        }
        moved
    }

    /// The operator put away the questions `ids` of thread `thread`, or took
    /// them back (`open`), and the session record keeps the same: its lists and
    /// the next reading of the thread go by it. A record that cannot be
    /// written keeps them open there, which the log says; the thread's own
    /// line has moved already.
    pub(super) fn desk_record_put_away(&self, thread: u64, ids: Vec<String>, open: bool) {
        use crate::links::ledger::{LedgerUpdate, MissedStatus, SessionIdentity};
        let Some(client) = self.links_work.client.as_ref() else {
            return;
        };
        let session = SessionIdentity::thread(self.node.as_str(), thread);
        for id in ids {
            let status = if open {
                MissedStatus::Open
            } else {
                MissedStatus::Dismissed
            };
            if let Err(code) = client.ledger(LedgerUpdate::MissedStatus {
                session: session.clone(),
                id,
                status,
            }) {
                crate::diagnostic!(json!({
                    "component": "desk", "kind": "desk.question_unrecorded",
                    "thread": thread, "code": code,
                }));
            }
        }
    }

    /// The bot of the thread its seat's `grant` works for settled the
    /// question the record keeps as `id`: it leaves the thread's line, and the
    /// record is folded by what this answers, the thread's conversation there.
    pub(in crate::runtime) fn desk_question_settled(
        &mut self,
        grant: u64,
        id: &str,
    ) -> Result<crate::links::ledger::SessionIdentity, &'static str> {
        if !self.desk_grant_live(grant) {
            return Err("desk_not_running");
        }
        let thread = self.desk_grant_thread(grant).ok_or("desk_not_running")?;
        let line = self
            .desk
            .threads
            .line_mut(thread)
            .ok_or("ask_session_unknown")?;
        if line.settle_questions(&[id.to_owned()]) {
            self.desk.threads.line_changed(thread);
            self.compose_desk_threads();
        }
        Ok(crate::links::ledger::SessionIdentity::thread(
            self.node.as_str(),
            thread,
        ))
    }

    /// The questions of thread `thread`'s sessions its last reply was
    /// handed, with that reply.
    #[cfg(test)]
    pub(super) fn desk_label_relay_of(&self, thread: u64) -> Option<&(u64, Vec<RelayQuestion>)> {
        self.desk.labels.relay.get(&thread)
    }

    /// Hide AI's summaries were switched on or off: every thread's title
    /// follows, Hide AI's or its first post's (D-05, B3).
    pub(in crate::runtime) fn desk_titles_follow_summaries(&mut self) {
        let on = self.agent_summary();
        if self.desk.labels.titled.replace(on) == Some(on) {
            return;
        }
        self.compose_desk_threads();
        self.compose_desk_mentions();
    }

    /// The working line of thread `thread`'s turn that runs (D-07, B6),
    /// shown only while Hide AI's summaries are, as a session's line is.
    pub(super) fn desk_working_line(&self, thread: u64) -> Option<String> {
        self.agent_summary()
            .then(|| self.desk.labels.working.get(&thread).cloned())
            .flatten()
    }
}
