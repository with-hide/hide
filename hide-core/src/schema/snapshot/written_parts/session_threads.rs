//! An agent's session read as a conversation, and the finds in it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::json;

use super::workspaces::input_queue_snapshot;
use super::{Written, assert_described, text, value};
use crate::model::ThreadCapability;
use crate::model::{
    BotConversation, ChoiceFrom, ChoiceValue, FindUnavailable, SessionThreadFindSnapshot,
    SessionThreadHistorySnapshot, SessionThreadSnapshot, ThreadChoice, ThreadFailure,
    ThreadFindHit, ThreadInputSnapshot, ThreadInputState, ThreadLeftover, ThreadOlder,
    ThreadPageSnapshot, ThreadPane, ThreadSession, ThreadState,
};
use hide_session::thread::{HideCall, ViewKind};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("ThreadCapability", value(ThreadCapability::None)),
        ("SessionThreadSection", value(session_thread_snapshot())),
        (
            "SessionThreadSection",
            value(SessionThreadSnapshot::default()),
        ),
        (
            "SessionThreadHistorySection",
            value(session_thread_history_snapshot()),
        ),
        (
            "SessionThreadHistorySection",
            value(SessionThreadHistorySnapshot::default()),
        ),
        (
            "SessionThreadFindSection",
            value(session_thread_find_snapshot()),
        ),
        (
            "SessionThreadFindSection",
            value(SessionThreadFindSnapshot::default()),
        ),
        ("ThreadPart", value(HideCall::Plan)),
        (
            "ThreadPart",
            value(HideCall::Spawn {
                name: Some(text("name")),
                intent: Some(text("intent")),
                agent_id: Some(text("agent_id")),
            }),
        ),
        (
            "ThreadPart",
            value(HideCall::Letter {
                to: Some(text("to")),
                body: Some(text("body")),
                letter_kind: Some(text("letter_kind")),
                reply_to: Some(text("reply_to")),
                intent: Some(text("intent")),
            }),
        ),
        (
            "ThreadPart",
            value(HideCall::View {
                view: ViewKind::Browser,
                target: text("target"),
                view_id: Some(text("view_id")),
            }),
        ),
        (
            "ThreadPart",
            value(HideCall::Mission {
                mission: Some(text("mission")),
            }),
        ),
        ("BotConversation", value(BotConversation::Thread(1))),
        (
            "BotConversation",
            value(BotConversation::Room(text("room"))),
        ),
    ]
}

fn thread_session() -> ThreadSession {
    ThreadSession {
        pane_id: text("pane_id"),
        machine: text("machine"),
        name: Some(text("name")),
        desk_thread: Default::default(),
    }
}

fn thread_page_snapshot() -> ThreadPageSnapshot {
    ThreadPageSnapshot {
        record: text("record"),
        start: 1,
        updates: vec![json!({"sessionUpdate": "tool_call", "toolCallId": "call"})],
        parts: BTreeMap::from([(
            text("parts"),
            HideCall::Spawn {
                name: Some(text("name")),
                intent: Some(text("intent")),
                agent_id: Some(text("agent_id")),
            },
        )]),
        sessions: BTreeMap::from([(text("sessions"), thread_session())]),
    }
}

fn thread_input_snapshot() -> ThreadInputSnapshot {
    ThreadInputSnapshot {
        request_id: text("request_id"),
        state: ThreadInputState::Sending,
        reason: Some(text("reason")),
    }
}

fn thread_leftover() -> ThreadLeftover {
    ThreadLeftover {
        text: text("text"),
        refused: true,
    }
}

fn choice_value(from: ChoiceFrom) -> ChoiceValue {
    ChoiceValue {
        value: text("value"),
        from,
    }
}

pub(super) fn thread_choice() -> ThreadChoice {
    ThreadChoice {
        model: Some(choice_value(ChoiceFrom::Picked)),
        effort: Some(choice_value(ChoiceFrom::Replied)),
    }
}

fn session_thread_snapshot() -> SessionThreadSnapshot {
    SessionThreadSnapshot {
        generation: 1,
        state: ThreadState::Closed,
        pane_id: Some(text("pane_id")),
        machine: Some(text("machine")),
        failure: Some(ThreadFailure::NoRecord),
        pane: ThreadPane::Same,
        connected: true,
        has_older: true,
        older: ThreadOlder::Idle,
        detached: true,
        newer: ThreadOlder::Idle,
        tail: Some(Arc::new(thread_page_snapshot())),
        input: Some(thread_input_snapshot()),
        queue: Some(input_queue_snapshot()),
        leftover: Some(thread_leftover()),
        choice: thread_choice(),
    }
}

fn session_thread_history_snapshot() -> SessionThreadHistorySnapshot {
    SessionThreadHistorySnapshot {
        generation: 1,
        pages: vec![Arc::new(thread_page_snapshot())],
    }
}

fn thread_find_hit() -> ThreadFindHit {
    ThreadFindHit {
        record: text("record"),
        start: 1,
        update: 1,
    }
}

fn session_thread_find_snapshot() -> SessionThreadFindSnapshot {
    SessionThreadFindSnapshot {
        generation: 1,
        term: text("term"),
        index: 1,
        total: 1,
        truncated: true,
        searching: true,
        unavailable_reason: Some(FindUnavailable::Unavailable),
        current: Some(thread_find_hit()),
        bot: Some(BotConversation::Thread(1)),
        item: Some(1),
    }
}
