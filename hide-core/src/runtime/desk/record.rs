//! Desk's agent's own record, read for what its ACP stream leaves out:
//! where the agent's background work started and ended. Claude Code's ACP
//! adapter sends nothing when a background command or subagent ends, while
//! the agent's record holds it, so Desk reads that record by the reader a
//! session's conversation is read by (`hide_session::thread`), through the
//! core's own node (`Call::SessionThread`). The reader alone decides what an
//! end is, and only for an agent whose definition file declares
//! `[session] background_ends`; Desk only places it among a turn's lines.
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

use super::worker::Order;
use crate::node_access::NodeLink;

/// How long one read of the record may take.
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Forward pages one read takes at most; past it the rest is read next time,
/// from where this read ended.
const MAX_PAGES: usize = 8;
/// The turns a mark may belong to: the running one and the one before it,
/// whose end a read taken as it closed may still be bringing in.
const TURNS: usize = 2;

/// Where background work started or ended, for turn `tag`: the reader's
/// update, and the newest call the record wrote before it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Mark {
    pub tag: u64,
    pub after: Option<String>,
    pub update: Value,
}

/// What Desk has read of its session's record.
pub(super) struct Record {
    request: ThreadRequest,
    /// Where the last read ended; `None` before the first read, or after
    /// the file was replaced.
    cursor: Option<ThreadCursor>,
    /// The newest call the record wrote, across reads.
    last_call: Option<String>,
    /// The newest turns, oldest first, each with when its prompt went out.
    turns: VecDeque<(u64, u64)>,
    /// A refused read was logged; the next is logged only after one
    /// succeeds.
    refused: bool,
}

impl Record {
    /// The record of `adapter`'s session `session_id`, run in `cwd` in the
    /// operator's own account, when its agent's definition file says its
    /// record writes where background work ended.
    pub(super) fn of(adapter: AdapterId, session_id: &str, cwd: &str) -> Option<Self> {
        let agent = hide_session::Agent::from_format(adapter.catalog().session?);
        if !agent.reports_background_ends() || !hide_session::thread::reads(agent.format()) {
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
            last_call: None,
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
    /// wrote it. Each other call moves the newest call. A mark with no time
    /// is the newest turn's only when read forward, where everything came
    /// after the last read.
    fn marks(&mut self, updates: impl IntoIterator<Item = Value>, forward: bool) -> Vec<Mark> {
        let mut marks = Vec::new();
        for update in updates {
            let hide = update.pointer("/_meta/hide");
            let is_mark = hide.is_some_and(|hide| {
                hide.get("background_end").is_some() || hide.get("background_start").is_some()
            });
            if !is_mark {
                if update.get("sessionUpdate").and_then(Value::as_str) == Some("tool_call")
                    && let Some(id) = update.get("toolCallId").and_then(Value::as_str)
                {
                    self.last_call = Some(id.to_owned());
                }
                continue;
            }
            let owner = match hide
                .and_then(|hide| hide.get("at_ms"))
                .and_then(Value::as_u64)
            {
                Some(at) => self
                    .turns
                    .iter()
                    .rev()
                    .find(|(_, since)| *since <= at)
                    .map(|(tag, _)| *tag),
                None => self.turns.back().filter(|_| forward).map(|(tag, _)| *tag),
            };
            if let Some(tag) = owner {
                marks.push(Mark {
                    tag,
                    after: self.last_call.clone(),
                    update,
                });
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
/// channel, and the thread ends after the read under way, which
/// [`READ_TIMEOUT`] bounds; the worker never waits for it.
pub(super) struct Follow {
    asks: Sender<Ask>,
}

impl Follow {
    /// Starts the thread over `record`; what it finds goes to the worker as
    /// [`Order::Background`].
    pub(super) fn start(record: Record, orders: Sender<Order>) -> std::io::Result<Self> {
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
fn follow(mut record: Record, asks: &Receiver<Ask>, orders: &Sender<Order>) {
    while let Ok(mut ask) = asks.recv() {
        record.turn(ask.tag, ask.since_ms);
        while let Ok(next) = asks.try_recv() {
            record.turn(next.tag, next.since_ms);
            ask = next;
        }
        for mark in record.read(ask.node.as_ref()) {
            let Some(line) = crate::desk::kept_background(&mark.update) else {
                continue;
            };
            let sent = orders.send(Order::Background {
                tag: mark.tag,
                after: mark.after,
                line,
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

    /// An end stands after the newest call the record wrote before it, a
    /// call of an earlier read included, and belongs to the turn whose
    /// prompt went out last before the record wrote it; one written before
    /// the turns Desk follows, as a resumed session's newest page holds, is
    /// no turn's.
    #[test]
    fn each_end_belongs_to_the_turn_it_was_written_in_after_the_call_before_it() {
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
        let owned: Vec<(u64, Option<&str>, &str)> = next
            .iter()
            .map(|mark| {
                (
                    mark.tag,
                    mark.after.as_deref(),
                    mark.update["toolCallId"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            owned,
            [
                (7, Some("toolu_1"), "bg:b1"),
                (8, Some("toolu_2"), "bg:b2"),
                (8, Some("toolu_2"), "bg:b3"),
            ]
        );
        // A newest page read again after a replaced file takes no end it
        // cannot place in time.
        assert_eq!(record.marks([end("b4", None)], false), []);
    }

    /// Which agents' records are read follows `[session] background_ends`
    /// in their definition files: Claude Code's declares it, Pi's does not.
    #[test]
    fn only_an_agent_whose_record_writes_its_ends_is_read() {
        assert!(Record::of(AdapterId::CLAUDE, "s1", "/desk").is_some());
        assert!(Record::of(AdapterId::PI, "s1", "/desk").is_none());
    }
}
