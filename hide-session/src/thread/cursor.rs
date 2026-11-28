//! Cursor's local chats: a read-only SQLite content-addressed graph
//! (`crate::cursor` owns the store, its proof and its units). A chat is a
//! list of turns; each turn is a request and its steps, and a unit is the
//! request (unit zero) or one step. Cursor's record keeps a step's answer
//! text and nothing of its tool calls and thinking but their kind, so the
//! thread holds the operator's requests and the agent's answers.
//!
//! A position is a unit's ordinal, `(turn << 32) | unit`, as the store's
//! pages name it. The graph can rewrite its past, so a cursor's incarnation
//! is the witness of everything before its position (`Checkpoint::witness`):
//! a cursor whose past changed is refused stale rather than read from a
//! stranger's ordinal.

use std::path::Path;

use super::build::{Origin, Part, Thread};
use super::{THREAD_TAIL_BYTES, ThreadCursor, ThreadPage, ThreadRead};
use crate::account::Accounts;
use crate::cursor::{self, Checkpoint, PageLimits};
use crate::{EventKind, ParsedSession, SessionError, SessionReadScope};

pub(super) fn read(
    accounts: &Accounts,
    path: &Path,
    scope: &SessionReadScope,
    read: &ThreadRead,
) -> Result<ThreadPage, String> {
    let home = accounts.home();
    let at = |ordinal| {
        cursor::checkpoint_at(home, path, &scope.id, &scope.cwd, ordinal)
            .map(|checkpoint| position(&checkpoint))
            .map_err(refusal)
    };
    let held = |given: &ThreadCursor| -> Result<(), String> {
        if at(given.position)? == *given {
            Ok(())
        } else {
            Err("thread_cursor_stale".to_owned())
        }
    };
    let (parsed, start, end, more) = match read {
        ThreadRead::Newest | ThreadRead::Before(_) => {
            let before = match read {
                ThreadRead::Before(cursor) => {
                    held(cursor)?;
                    Some(cursor.position)
                }
                _ => None,
            };
            let page = cursor::page_before(
                home,
                path,
                &scope.id,
                &scope.cwd,
                before,
                PageLimits::default(),
            )
            .map_err(refusal)?;
            let end = match read {
                ThreadRead::Before(cursor) => cursor.clone(),
                _ => position(&page.tail),
            };
            (page.parsed, at(page.before.unwrap_or(0))?, end, false)
        }
        ThreadRead::From(cursor) => {
            let checkpoint = cursor::checkpoint_at(home, path, &scope.id, &scope.cwd, cursor.position)
                .map_err(refusal)?;
            if position(&checkpoint) != *cursor {
                return Err("thread_cursor_stale".to_owned());
            }
            let read = cursor::read(
                home,
                path,
                &scope.id,
                &scope.cwd,
                Some(checkpoint),
                THREAD_TAIL_BYTES,
            )
            .map_err(refusal)?;
            if read.parsed.rescan_reason.is_some() {
                return Err("thread_cursor_stale".to_owned());
            }
            (read.parsed, cursor.clone(), position(&read.checkpoint), read.has_more)
        }
    };
    let mut thread = Thread::default();
    draw(parsed, &mut thread);
    thread.end_turn();
    Ok(super::page_of(thread, start, end, more))
}

/// A checkpoint as the thread cursor that names it.
fn position(checkpoint: &Checkpoint) -> ThreadCursor {
    ThreadCursor {
        position: checkpoint.offset(),
        incarnation: format!("cursor:{}", checkpoint.witness()),
    }
}

/// The store's refusal by its reason, as every thread refusal is named.
fn refusal(error: SessionError) -> String {
    match error {
        SessionError::Checkpoint(reason) => reason,
        SessionError::Capacity { resource, .. } => resource.to_owned(),
        other => other.to_string(),
    }
}

/// Each unit as its own message: a request as the operator's (a letter or an
/// interruption is told by its words, as every format's is), an answer as
/// the agent's, and context Cursor put in itself left out.
fn draw(parsed: ParsedSession, thread: &mut Thread) {
    for (event, ordinal) in parsed.events.into_iter().zip(parsed.event_offsets) {
        let message = ordinal.to_string();
        thread.at((event.at_unix_ms > 0).then_some(event.at_unix_ms));
        match event.kind {
            EventKind::Human => {
                thread.end_turn();
                thread.user(Some(&message), Origin::Operator, [Part::Text(&event.text)]);
            }
            EventKind::Assistant => thread.agent(Some(&message), Part::Text(&event.text)),
            EventKind::Injected | EventKind::Interrupted => thread.skip("injected"),
        }
    }
}
