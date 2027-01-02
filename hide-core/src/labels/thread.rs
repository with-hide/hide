//! A Hide Bot thread as one conversation of the label pipeline (PRD
//! bot-thread-analysis D-01 to D-04): the worker reads it beside its panes,
//! from the record Hide keeps of the thread rather than the bot agent's
//! session file (D-03), and judges each of its turns as a session's: the
//! desk says when a turn starts and ends (`Runtime::desk_label_turn`) in
//! place of a pane's screen, and every offset the pipeline keys on is a
//! thread item id, so a missed line names the item it came from (B10).
//!
//! What each item is, read as the session pipeline reads the same fact:
//!
//! | Item | Event |
//! | --- | --- |
//! | `User` (the operator, a connection, an automation) | a request (`Human`, no sender) |
//! | `Reply` | the assistant's words; a stopped one ends its turn unjudged, as an interrupted turn does; one nothing above it asked for (`wake`) comes after a letter from Hide, so its turn is judged by itself |
//! | `Letter` from a session the thread started | a letter (`Human` with its sender), never a request (D-04, B14) |
//! | `SessionEnd` | the line a parent reads for a child's end, a letter from that child |
//! | `Ask` | the assistant's words: the question it put to the operator, whose answer comes as the next `User` |
//! | `Handed`, `Answered`, `Job` | the bot's own tool calls, which no session's events hold either |
//! | `Notice`, `Model`, `Profile`, `Approval` | Hide's lines about the turn, which are no one's words |

use hide_session::label_transcript::{LabelEvent, LabelEventKind};

use crate::model::{DeskItem, DeskReplyState};

/// What the desk says of a thread's turn: whether its bot works on one now,
/// and a count that moves on every start and end, which a pane's
/// `state_change_seq` is the equal of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ThreadTurn {
    pub(crate) working: bool,
    pub(crate) seq: u64,
}

/// A thread's news for the worker since it last took them (`Runtime::take_thread_news`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ThreadNews {
    /// Each thread whose turn started or ended, with where it stands now.
    pub(crate) turns: Vec<(u64, ThreadTurn)>,
    /// Threads deleted or let go: their conversation leaves the worker and
    /// `labels.json`, and the record marks them gone (D-14).
    pub(crate) gone: Vec<u64>,
}

/// A question of a session the thread started that was handed to the turn
/// that ended, which its reply may relay to the operator (PRD
/// hide-bot-threads D-29, this PRD D-12, B8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RelayQuestion {
    pub(crate) key: (String, u64),
    pub(crate) name: String,
    pub(crate) text: String,
}

/// A thread's conversation after a checkpoint, as the label pipeline reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ThreadTranscript {
    pub(crate) events: Vec<LabelEvent>,
    /// The last item read: the next read starts after it.
    pub(crate) checkpoint: Option<u64>,
    /// The newest reply after the newest message ended unjudged: stopped,
    /// or with no words (a command that only ran).
    pub(crate) unanswered: bool,
    /// What the record and the chips name the thread by.
    pub(crate) facts: ThreadFacts,
    /// The questions the turn that ended was handed, with the reply that
    /// ended it.
    pub(crate) relay: Option<(u64, Vec<RelayQuestion>)>,
    /// The words the turn that runs has written so far, which the record
    /// holds only once the turn ends: a turn's start reads them as a
    /// session's start reads the messages its file holds so far (B6).
    pub(crate) running: Option<String>,
}

/// What a thread is named and placed by besides its words: its bot, its
/// title before Hide AI named it, and the projects it worked in (D-11).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ThreadFacts {
    pub(crate) bot: String,
    pub(crate) bot_name: String,
    /// Today's title: its first post's first line, or its automation's name
    /// and day (B3, D-13).
    pub(crate) title: String,
    /// Each project of the thread's record, by its device and folder there;
    /// none for a thread that worked in none.
    pub(crate) places: Vec<(String, String)>,
}

/// The events of `items` after the item `after`, and the last item read. A
/// reply nothing in the thread asked for (its agent woke by itself, or on an
/// event of its mission the thread keeps no item of) comes after the line of
/// a turn of its own ([`LabelEvent::own_turn`]).
pub(crate) fn events_after(
    items: &[DeskItem],
    after: Option<u64>,
) -> (Vec<LabelEvent>, Option<u64>, bool) {
    let mut events = Vec::new();
    let mut last = after;
    let mut unanswered = false;
    // Whether a message or a letter came since the reply before.
    let mut asked = true;
    for item in items {
        let read = after.is_some_and(|after| item.id() <= after);
        // A called bot's answer is judged in its thread, where it was asked.
        if item.called_answer() {
            if !read {
                last = Some(last.map_or(item.id(), |last| last.max(item.id())));
            }
            continue;
        }
        let own_turn = matches!(item, DeskItem::Reply { wake: true, .. }) && !asked;
        match item {
            DeskItem::User { .. } | DeskItem::Letter { .. } | DeskItem::SessionEnd { .. } => {
                asked = true;
            }
            DeskItem::Reply { .. } => asked = false,
            _ => {}
        }
        if read {
            continue;
        }
        last = Some(last.map_or(item.id(), |last| last.max(item.id())));
        let event = |kind, text: &str, at_unix_ms, sender: Option<&str>, images| LabelEvent {
            kind,
            at_unix_ms,
            text: text.to_owned(),
            offset: item.id(),
            images,
            sender: sender.map(str::to_owned),
        };
        match item {
            DeskItem::User {
                text,
                at_ms,
                attachments,
                ..
            } => {
                unanswered = false;
                events.push(event(
                    LabelEventKind::Human,
                    text,
                    *at_ms,
                    None,
                    u32::try_from(attachments.len()).unwrap_or(u32::MAX),
                ));
            }
            DeskItem::Letter {
                name,
                line,
                body,
                at_ms,
                ..
            } => {
                unanswered = false;
                let text = if body.is_empty() { line } else { body };
                events.push(event(LabelEventKind::Human, text, *at_ms, Some(name), 0));
            }
            DeskItem::SessionEnd {
                name, end, at_ms, ..
            } => {
                unanswered = false;
                let text = hide_session::bell_line::end_notice(name, end.reason());
                events.push(event(LabelEventKind::Human, &text, *at_ms, Some(name), 0));
            }
            DeskItem::Reply {
                text, at_ms, state, ..
            } => {
                unanswered = *state == DeskReplyState::Stopped || text.trim().is_empty();
                if !text.trim().is_empty() {
                    if own_turn {
                        events.push(LabelEvent::own_turn(item.id(), *at_ms));
                    }
                    events.push(event(LabelEventKind::Assistant, text, *at_ms, None, 0));
                }
            }
            DeskItem::Ask {
                question, at_ms, ..
            } => {
                events.push(event(LabelEventKind::Assistant, question, *at_ms, None, 0));
            }
            // The operator's answer to a mission is no message to the bot
            // (mission-149): it starts no turn and owes no reply, so Hide AI
            // does not read it as a request, which would read the thread as
            // waiting on its bot, nor title the thread after a mission's step.
            DeskItem::MissionAnswer { .. }
            | DeskItem::Handed { .. }
            | DeskItem::Answered { .. }
            | DeskItem::Job { .. }
            | DeskItem::Notice { .. }
            | DeskItem::Model { .. }
            | DeskItem::Topic { .. }
            | DeskItem::Profile { .. }
            | DeskItem::Approval { .. } => {}
        }
    }
    (events, last, unanswered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::AdapterId;
    use crate::model::{DeskThreadOpener, SessionEnd};

    fn user(id: u64, text: &str) -> DeskItem {
        DeskItem::User {
            id,
            text: text.into(),
            at_ms: id,
            mentions: Vec::new(),
            attachments: Vec::new(),
            author: DeskThreadOpener::default(),
            intent: None,
            spoken: false,
            call: None,
        }
    }

    fn reply(id: u64, text: &str, state: DeskReplyState) -> DeskItem {
        serde_json::from_value(serde_json::json!({
            "kind": "reply", "id": id, "agent": AdapterId::CLAUDE, "text": text,
            "at_ms": id, "state": state,
        }))
        .unwrap()
    }

    fn letter(id: u64, name: &str, body: &str) -> DeskItem {
        DeskItem::Letter {
            thread: None,
            id,
            agent_id: "a1".into(),
            pane_id: "w1:p1".into(),
            name: name.into(),
            letter_kind: "request".into(),
            line: body.lines().next().unwrap_or_default().into(),
            body: body.into(),
            letter_id: "l1".into(),
            at_ms: id,
            agent_kind: None,
            mark: None,
        }
    }

    /// A reply nothing in the thread asked for, its agent waking by itself or
    /// on an event of its mission, is a turn of its own to judge: a letter
    /// from Hide stands before it, never a request, also when the read starts
    /// at that reply. One a letter woke has that letter.
    #[test]
    fn a_reply_nothing_asked_for_comes_after_a_letter_from_hide() {
        let woken = |id| {
            serde_json::from_value(serde_json::json!({
                "kind": "reply", "id": id, "agent": AdapterId::CLAUDE, "text": "통과",
                "at_ms": id, "state": "done", "wake": true,
            }))
            .unwrap()
        };
        let items = [
            user(1, "테스트 돌려줘"),
            reply(2, "돌리는 중이에요", DeskReplyState::Done),
            woken(3),
            letter(4, "worker", "끝났어요"),
            woken(5),
        ];
        let senders = |after| -> Vec<(u64, Option<String>)> {
            events_after(&items, after)
                .0
                .into_iter()
                .filter(|event| event.kind == LabelEventKind::Human)
                .map(|event| (event.offset, event.sender))
                .collect()
        };
        let (hide, worker) = (Some("Hide".to_owned()), Some("worker".to_owned()));
        assert_eq!(
            senders(None),
            [(1, None), (3, hide.clone()), (4, worker.clone())]
        );
        assert_eq!(senders(Some(2)), [(3, hide), (4, worker)]);
    }

    /// D-04, B14: the operator's post is a request with no sender, a child's
    /// letter and its end are named senders, and offsets are item ids.
    #[test]
    fn a_threads_items_read_as_requests_letters_and_replies_by_item_id() {
        let items = vec![
            user(1, "시안 두 개 만들어줘"),
            reply(2, "만들고 있어요", DeskReplyState::Done),
            letter(3, "worker", "PR을 열까요?"),
            DeskItem::SessionEnd {
                id: 4,
                agent_id: "a1".into(),
                pane_id: "w1:p1".into(),
                name: "worker".into(),
                end: SessionEnd::Done,
                turn: 1,
                at_ms: 4,
            },
            DeskItem::Job {
                id: 5,
                job_id: "j1".into(),
            },
            reply(6, "열었어요", DeskReplyState::Done),
        ];
        let (events, last, unanswered) = events_after(&items, None);
        let read: Vec<_> = events
            .iter()
            .map(|event| (event.kind, event.offset, event.sender.as_deref()))
            .collect();
        assert_eq!(
            read,
            [
                (LabelEventKind::Human, 1, None),
                (LabelEventKind::Assistant, 2, None),
                (LabelEventKind::Human, 3, Some("worker")),
                (LabelEventKind::Human, 4, Some("worker")),
                (LabelEventKind::Assistant, 6, None),
            ]
        );
        assert_eq!(events[2].text, "PR을 열까요?");
        assert_eq!((last, unanswered), (Some(6), false));

        // A read goes on after its checkpoint.
        let (events, last, _) = events_after(&items, Some(4));
        assert_eq!(
            events.iter().map(|event| event.offset).collect::<Vec<_>>(),
            [6]
        );
        assert_eq!(last, Some(6));
    }

    /// A called bot's answer in its room is read past, never judged there,
    /// and the message before it still waits for the room's own reply.
    #[test]
    fn a_called_bot_s_answer_is_judged_in_its_thread_alone() {
        let called: DeskItem = serde_json::from_value(serde_json::json!({
            "kind": "reply", "id": 2, "agent": AdapterId::CLAUDE, "text": "어느 쪽으로 할까요?",
            "at_ms": 2, "state": "done", "bot": "b1", "automation_threads": [7],
        }))
        .unwrap();
        let (events, last, _) = events_after(&[user(1, "오늘 일정"), called], None);
        let read: Vec<_> = events.iter().map(|event| event.offset).collect();
        assert_eq!((read, last), (vec![1], Some(2)));
    }

    /// A reply the operator stopped, or one with no words, leaves its turn
    /// unanswered, as an interrupted session's turn is.
    #[test]
    fn a_stopped_or_wordless_reply_leaves_its_turn_unanswered() {
        let stopped = vec![user(1, "go"), reply(2, "half", DeskReplyState::Stopped)];
        assert!(events_after(&stopped, None).2);
        let wordless = vec![user(1, "/compact"), reply(2, " ", DeskReplyState::Done)];
        let (events, _, unanswered) = events_after(&wordless, None);
        assert!(unanswered);
        assert_eq!(events.len(), 1);
    }

    /// D-02: a conversation stored as the thread agent with a number is
    /// that thread's, and any other is a session's.
    #[test]
    fn a_stored_conversation_is_a_threads_only_under_the_thread_agent() {
        use crate::links::ledger::{Conversation, THREAD_AGENT};
        assert_eq!(
            Conversation::stored(THREAD_AGENT, "81", ()),
            Conversation::Thread(81)
        );
        assert_eq!(
            Conversation::stored("claude", "81", ()),
            Conversation::Session(())
        );
        assert_eq!(
            Conversation::stored(THREAD_AGENT, "w1:p2", ()),
            Conversation::Session(())
        );
    }
}
