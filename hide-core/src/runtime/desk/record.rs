//! Desk's agent's own record, read for what its ACP stream leaves out:
//! where the agent's background work started and ended, and where it
//! compacted its conversation. Claude Code's ACP adapter sends nothing when a
//! background command or subagent ends, while the agent's record holds it, so
//! Desk reads that record by the reader a session's conversation is read by
//! (`hide_session::thread`), through the core's own node
//! (`Call::SessionThread`), for every agent whose thread Hide reads. The
//! reader alone decides what an end is, only for an agent whose definition
//! file declares `[session] background_ends`, and what a compaction is, only
//! for a format whose record marks one; Desk only places them among a turn's
//! lines ([`crate::desk::kept_mark`]).
//!
//! The record is read on a thread of its own ([`Follow`]), never on Desk's
//! worker, so a slow node never holds back the turn's ACP messages; what it
//! finds reaches the worker as an order. It is read forward from where the
//! last read ended, so each record is read once; the first read of a session
//! reads its newest page. A mark belongs to the turn whose prompt went out
//! last before the record wrote it, as a turn owns only the ACP messages
//! that came after its prompt ([`hide_desk::session::Arrivals`]): an end
//! written before the newest two turns, such as one a resumed session's
//! newest page holds, is no turn's.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use hide_desk::AdapterId;
use hide_node_link::protocol::Call;
use hide_session::thread::{ThreadCursor, ThreadPage, ThreadRead, ThreadRequest};
use serde_json::{Value, json};

use super::seat::SeatOrder;
use crate::node_access::NodeLink;

/// How long one page of a read may take; a read takes at most
/// [`MAX_PAGES`] of them.
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Forward pages one read takes at most; past it the rest is read next time,
/// from where this read ended.
const MAX_PAGES: usize = 8;
/// The turns a mark may belong to: the running one and the one before it,
/// whose end a read taken as it closed, or the next turn's read after the
/// agent rested, may still be bringing in.
pub(super) const TURNS: usize = 2;

/// Where background work started or ended, or where the agent compacted,
/// for turn `tag`: the reader's update kept as a turn's line
/// (`crate::desk::kept_mark`), dated by the record (`_meta.hide.at_ms`).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Mark {
    pub tag: u64,
    pub line: Value,
}

/// What Desk has read of its session's record.
pub(super) struct Record {
    request: ThreadRequest,
    /// Where the last read ended; `None` before the first read, or after
    /// the file was replaced.
    cursor: Option<ThreadCursor>,
    /// The newest turns, oldest first, each with when its prompt went out.
    turns: VecDeque<(u64, u64)>,
    /// A refused read was logged; the next is logged only after one
    /// succeeds.
    refused: bool,
}

impl Record {
    /// The record of `adapter`'s session `session_id`, run in `cwd` in the
    /// operator's own account, when Hide reads its agent's thread.
    pub(super) fn of(adapter: AdapterId, session_id: &str, cwd: &str) -> Option<Self> {
        let agent = hide_session::Agent::from_format(adapter.catalog().session?);
        if !hide_session::thread::reads(agent.format()) {
            return None;
        }
        Some(Self {
            request: ThreadRequest {
                agent,
                reference_kind: "id".into(),
                reference_value: session_id.to_owned(),
                cwd: Some(cwd.to_owned()),
                account: Default::default(),
                read: ThreadRead::Newest,
            },
            cursor: None,
            turns: VecDeque::new(),
            refused: false,
        })
    }

    /// Turn `tag`'s prompt went out at `since_ms`.
    fn turn(&mut self, tag: u64, since_ms: u64) {
        if self.turns.back().is_some_and(|(held, _)| *held == tag) {
            return;
        }
        if self.turns.len() == TURNS {
            self.turns.pop_front();
        }
        self.turns.push_back((tag, since_ms));
    }

    /// Reads what the record wrote since the last read and answers the
    /// marks a turn owns, in record order.
    fn read(&mut self, node: &dyn NodeLink) -> Vec<Mark> {
        let mut marks = Vec::new();
        for _ in 0..MAX_PAGES {
            let forward = self.cursor.is_some();
            let mut request = self.request.clone();
            request.read = match &self.cursor {
                Some(cursor) => ThreadRead::From(cursor.clone()),
                None => ThreadRead::Newest,
            };
            let page = match crate::node_access::call_as::<ThreadPage>(
                node,
                Call::SessionThread { request },
                READ_TIMEOUT,
            ) {
                Ok(page) => page,
                Err(error) => {
                    if !std::mem::replace(&mut self.refused, true) {
                        crate::diagnostic!(json!({
                            "component": "desk",
                            "kind": "desk.record_unread",
                            "agent": self.request.agent.as_str(),
                            "error": error.to_string(),
                        }));
                    }
                    // A replaced file refuses the cursor: the next read
                    // starts again from its newest page.
                    if forward {
                        self.cursor = None;
                    }
                    return marks;
                }
            };
            self.refused = false;
            let more = page.more;
            self.cursor = Some(page.end.clone());
            let updates = page
                .updates
                .iter()
                .filter_map(|update| serde_json::to_value(update).ok());
            marks.extend(self.marks(updates, forward));
            if !more {
                break;
            }
        }
        marks
    }

    /// The marks among `updates`, read in record order, each with the turn
    /// it belongs to: the newest whose prompt went out before the record
    /// wrote it. A mark with no time is the newest turn's only when read
    /// forward, where everything came after the last read.
    fn marks(&mut self, updates: impl IntoIterator<Item = Value>, forward: bool) -> Vec<Mark> {
        let mut marks = Vec::new();
        for update in updates {
            let Some(line) = crate::desk::kept_mark(&update) else {
                continue;
            };
            let owner = match line.pointer("/_meta/hide/at_ms").and_then(Value::as_u64) {
                Some(at) => self
                    .turns
                    .iter()
                    .rev()
                    .find(|(_, since)| *since <= at)
                    .map(|(tag, _)| *tag),
                None => self.turns.back().filter(|_| forward).map(|(tag, _)| *tag),
            };
            if let Some(tag) = owner {
                marks.push(Mark { tag, line });
            }
        }
        marks
    }
}

/// One read the worker asks for: turn `tag`, whose prompt went out at
/// `since_ms`, through `node`, the core's own.
struct Ask {
    tag: u64,
    since_ms: u64,
    node: Arc<dyn NodeLink>,
}

/// The thread that reads one Desk session's record. Dropping it closes its
/// channel, and the thread ends after the read under way and one ask that
/// waited behind it, each at most [`MAX_PAGES`] pages of [`READ_TIMEOUT`]
/// (160 s together); the seat's runner never waits for it.
pub(super) struct Follow {
    asks: Sender<Ask>,
}

impl Follow {
    /// Starts the thread over `record`; what it finds goes to the seat's
    /// runner as [`SeatOrder::Background`].
    pub(super) fn start(record: Record, orders: Sender<SeatOrder>) -> std::io::Result<Self> {
        let (asks, received) = mpsc::channel();
        std::thread::Builder::new()
            .name("hide-core-desk-record".into())
            .spawn(move || follow(record, &received, &orders))?;
        Ok(Self { asks })
    }

    /// Asks for what the record wrote since the last read, for turn `tag`.
    pub(super) fn read(&self, tag: u64, since_ms: u64, node: Arc<dyn NodeLink>) {
        let _ = self.asks.send(Ask {
            tag,
            since_ms,
            node,
        });
    }
}

/// Reads the record on each ask. Asks that waited behind a slow read are
/// taken as one read, since one read takes everything written until then.
fn follow(mut record: Record, asks: &Receiver<Ask>, orders: &Sender<SeatOrder>) {
    while let Ok(mut ask) = asks.recv() {
        record.turn(ask.tag, ask.since_ms);
        while let Ok(next) = asks.try_recv() {
            record.turn(next.tag, next.since_ms);
            ask = next;
        }
        for mark in record.read(ask.node.as_ref()) {
            let sent = orders.send(SeatOrder::Background {
                tag: mark.tag,
                line: mark.line,
            });
            if sent.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        Record::of(AdapterId::CLAUDE, "s1", "/desk").expect("Claude Code writes its ends")
    }

    fn call(id: &str) -> Value {
        json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": "Bash"})
    }

    fn end(task: &str, at: Option<u64>) -> Value {
        let mut hide = json!({"background_end": {"result": "failed", "kind": "command"}});
        if let Some(at) = at {
            hide["at_ms"] = json!(at);
        }
        json!({"sessionUpdate": "tool_call", "toolCallId": format!("bg:{task}"), "title": "", "_meta": {"hide": hide}})
    }

    /// An end belongs to the turn whose prompt went out last before the
    /// record wrote it; one written before the turns Desk follows, as a
    /// resumed session's newest page holds, is no turn's, and one with no
    /// time is the newest turn's only when read forward.
    #[test]
    fn each_end_belongs_to_the_turn_it_was_written_in() {
        let mut record = record();
        record.turn(7, 100);
        let first = record.marks(
            [call("toolu_old"), end("old", Some(90)), call("toolu_1")],
            false,
        );
        assert_eq!(first, []);
        record.turn(8, 200);
        let next = record.marks(
            [
                end("b1", Some(150)),
                call("toolu_2"),
                end("b2", Some(210)),
                end("b3", None),
            ],
            true,
        );
        let owned: Vec<(u64, &str)> = next
            .iter()
            .map(|mark| (mark.tag, mark.line["toolCallId"].as_str().unwrap()))
            .collect();
        assert_eq!(owned, [(7, "bg:b1"), (8, "bg:b2"), (8, "bg:b3")]);
        // A newest page read again after a replaced file takes no end it
        // cannot place in time.
        assert_eq!(record.marks([end("b4", None)], false), []);
    }

    /// Past [`TURNS`] the oldest turn goes: an end written in it is no
    /// turn's, since no reply it left is still remembered.
    #[test]
    fn an_end_of_a_turn_older_than_the_last_two_is_no_turn_s() {
        let mut record = record();
        record.turn(1, 100);
        record.turn(2, 200);
        record.turn(3, 300);
        let marks = record.marks([end("old", Some(150)), end("b2", Some(250))], true);
        let owned: Vec<(u64, &str)> = marks
            .iter()
            .map(|mark| (mark.tag, mark.line["toolCallId"].as_str().unwrap()))
            .collect();
        assert_eq!(owned, [(2, "bg:b2")]);
    }

    /// The core's own node as the record read meets it: each read answers
    /// the next of `answers`, and every read is kept.
    struct Pages {
        answers: std::sync::Mutex<VecDeque<Result<Value, hide_node_link::LinkError>>>,
        reads: std::sync::Mutex<Vec<ThreadRead>>,
    }

    impl Pages {
        fn of(answers: impl IntoIterator<Item = Result<Value, hide_node_link::LinkError>>) -> Self {
            Self {
                answers: std::sync::Mutex::new(answers.into_iter().collect()),
                reads: std::sync::Mutex::default(),
            }
        }

        fn reads(&self) -> Vec<ThreadRead> {
            std::mem::take(&mut *self.reads.lock().unwrap())
        }
    }

    impl NodeLink for Pages {
        fn reader_features(&self) -> Option<&hide_node_link::sessions::ReaderFeatures> {
            static READERS: std::sync::LazyLock<hide_node_link::sessions::ReaderFeatures> =
                std::sync::LazyLock::new(hide_node_link::sessions::ReaderFeatures::implemented);
            Some(&READERS)
        }

        fn call(
            &self,
            call: Call,
            _: Duration,
        ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
            let Call::SessionThread { request } = call else {
                panic!("the record read asks only for the session's thread");
            };
            self.reads.lock().unwrap().push(request.read);
            let answer = self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .expect("an answer for each read");
            answer.map(hide_node_link::LinkAnswer::Parsed)
        }
    }

    /// A page ending at `at`, with `updates`, saying whether more follow.
    fn page(at: usize, updates: Value, more: bool) -> Result<Value, hide_node_link::LinkError> {
        let cursor = |at: usize| json!({"position": at, "incarnation": "f"});
        Ok(
            json!({"updates": updates, "start": cursor(at.saturating_sub(1)), "before": null,
            "end": cursor(at), "more": more, "skipped": {}}),
        )
    }

    fn refused(message: &str) -> Result<Value, hide_node_link::LinkError> {
        Err(hide_node_link::LinkError::Refused(
            hide_node_link::HostError::new(hide_node_link::ErrorCode::NotFound, message),
        ))
    }

    /// Where a forward read began, `None` for the newest page.
    fn position(read: &ThreadRead) -> Option<u64> {
        match read {
            ThreadRead::From(cursor) => serde_json::to_value(cursor).ok()?["position"].as_u64(),
            _ => None,
        }
    }

    /// One read takes at most [`MAX_PAGES`] forward pages; the next goes on
    /// from where it stopped, so nothing is skipped or read twice.
    #[test]
    fn a_read_stops_after_its_page_cap_and_the_next_goes_on_from_there() {
        let mut record = record();
        record.turn(1, 100);
        let pages = Pages::of(std::iter::once(page(1, json!([]), false)).chain(
            (2..=MAX_PAGES + 2).map(|at| {
                page(
                    at,
                    json!([end(&format!("b{at}"), Some(150))]),
                    at <= MAX_PAGES + 1,
                )
            }),
        ));
        assert_eq!(record.read(&pages), []);
        assert_eq!(pages.reads(), [ThreadRead::Newest]);
        assert_eq!(record.read(&pages).len(), MAX_PAGES);
        let reads = pages.reads();
        assert_eq!(reads.len(), MAX_PAGES);
        assert_eq!(position(&reads[0]), Some(1));
        let next = record.read(&pages);
        assert_eq!(next[0].line["toolCallId"], format!("bg:b{}", MAX_PAGES + 2));
        assert_eq!(position(&pages.reads()[0]), Some(MAX_PAGES as u64 + 1));
    }

    /// A refused read keeps what its earlier pages found and draws nothing
    /// more: a refused first read is asked again from the newest page, and
    /// a refused forward read starts again from the newest page, where an
    /// end with a time still finds its turn and the turn's line takes it
    /// once (`TurnLines::background`).
    #[test]
    fn a_refused_read_keeps_what_it_found_and_starts_again_from_the_newest_page() {
        let mut record = record();
        record.turn(1, 100);
        let pages = Pages::of([
            refused("session_file_missing"),
            page(4, json!([]), false),
            page(5, json!([end("b1", Some(150))]), true),
            refused("thread_cursor_stale"),
            page(9, json!([end("b1", Some(150)), end("b2", None)]), false),
        ]);
        assert_eq!(record.read(&pages), []);
        assert_eq!(record.read(&pages), []);
        let found = record.read(&pages);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line["toolCallId"], "bg:b1");
        let again = record.read(&pages);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].line["toolCallId"], "bg:b1");
        let reads = pages.reads();
        assert_eq!(
            reads.iter().map(position).collect::<Vec<_>>(),
            [None, None, Some(4), Some(5), None]
        );
    }

    /// Every Desk agent whose thread Hide reads has its record read, Pi's
    /// too, whose record writes no background end but marks where it
    /// compacted.
    #[test]
    fn every_agent_whose_thread_hide_reads_is_read() {
        for adapter in [
            AdapterId::CLAUDE,
            AdapterId::CODEX,
            AdapterId::PI,
            AdapterId::OMP,
            AdapterId::ANTIGRAVITY,
            AdapterId::GROK,
        ] {
            assert!(Record::of(adapter, "s1", "/desk").is_some(), "{adapter:?}");
        }
    }
}
