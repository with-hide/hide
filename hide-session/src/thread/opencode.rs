//! OpenCode keeps every session in one SQLite database (`opencode.rs` owns
//! where it is, the read lock and the proof that a session is the root one
//! of this checkout). 1.x writes a `message` row per message and a `part`
//! row per piece of it; 2.x writes one `session_message` row per message,
//! the pieces inside its data until 2.4, which writes an assistant's pieces
//! as `session_part` rows and reads them back ahead of any the message still
//! holds itself (`crate::opencode::v2`). All are drawn by the same piece reader;
//! titles and kinds follow OpenCode's own ACP server (`opencode acp`, D-04).
//!
//! A page is a run of whole messages, newest first, within the page's byte
//! cap; its cursor is the index of its first message in the session.

use crate::account::Accounts;
use agent_client_protocol_schema::v1::{PlanEntryStatus, ToolKind};
use hide_agent_adapter::HookDialect;
use rusqlite::{Connection, params};
use serde_json::Value;

use super::build::{
    AnswerKey, BackgroundEnd, BackgroundKind, BackgroundResult, Call, FileDiff, Origin, Outcome,
    Part, Step, Thread,
};
use super::{THREAD_PAGE_BYTES, THREAD_TAIL_BYTES, ThreadCursor, ThreadPage, ThreadRead};
use crate::opencode::{Owner, Schema, prove, sql_refusal, with_read};
use crate::{ReadRefusal, SessionReadScope};

/// The most messages one page holds, whatever their size.
const MESSAGES_PER_PAGE: u64 = 200;
/// The most pieces one message kept in rows (a 1.x `part`, a 2.4
/// `session_part`) is read with; past it the rest are counted as
/// `part_capacity`.
const PARTS_PER_MESSAGE: i64 = 256;

/// One message as its row holds it, before it is drawn.
struct Message {
    id: String,
    /// The message's data, `None` when it is past the page cap.
    data: Option<Value>,
    /// The message's pieces kept in rows of their own (1.x, and a 2.4
    /// assistant's), each `None` past the page cap.
    parts: Vec<Option<Value>>,
    bytes: u64,
}

pub(super) fn read(
    accounts: &Accounts,
    scope: &SessionReadScope,
    read: &ThreadRead,
    ends: bool,
) -> Result<ThreadPage, ReadRefusal> {
    with_read(accounts, |connection, schema| {
        let proven = prove(
            connection,
            schema,
            &scope.id,
            Owner::Root {
                cwd: Some(&scope.cwd),
            },
        )?;
        let cursor = |position| -> Result<ThreadCursor, ReadRefusal> {
            Ok(ThreadCursor {
                position,
                incarnation: incarnation(connection, schema, &scope.id, proven.created, position)?,
            })
        };
        if let ThreadRead::Before(given) | ThreadRead::From(given) = read
            && cursor(given.position)? != *given
        {
            return Err(ReadRefusal::from("thread_cursor_stale"));
        }
        let (start, messages, more) = match read {
            ThreadRead::Newest => {
                let (start, messages) = page(connection, schema, &scope.id, None)?;
                (start, messages, false)
            }
            ThreadRead::Before(cursor) => {
                let (start, messages) = page(connection, schema, &scope.id, Some(cursor.position))?;
                (start, messages, false)
            }
            ThreadRead::From(cursor) => {
                let (messages, more) = page_from(connection, schema, &scope.id, cursor.position)?;
                (
                    cursor.position.min(count(connection, schema, &scope.id)?),
                    messages,
                    more,
                )
            }
        };
        let end = start + messages.len() as u64;
        let mut thread = Thread::new(ends);
        for message in &messages {
            draw(message, schema, &mut thread);
        }
        if thread.nothing_readable() {
            return Err(ReadRefusal::from("thread_records_unreadable"));
        }
        Ok(super::page_of(thread, cursor(start)?, cursor(end)?, more))
    })?
}

/// The messages from index `start` on, oldest first, ending past
/// [`THREAD_TAIL_BYTES`] or at the page's message cap, and whether
/// messages follow the last one already.
fn page_from(
    connection: &Connection,
    schema: Schema,
    session: &str,
    start: u64,
) -> Result<(Vec<Message>, bool), ReadRefusal> {
    let total = count(connection, schema, session)?;
    let start = start.min(total);
    let end = total.min(start.saturating_add(MESSAGES_PER_PAGE));
    let mut messages = rows(connection, schema, session, start, end)?;
    let mut bytes = 0u64;
    let mut kept = 0;
    for message in &messages {
        if bytes >= THREAD_TAIL_BYTES {
            break;
        }
        bytes = bytes.saturating_add(message.bytes);
        kept += 1;
    }
    messages.truncate(kept);
    let next = start + kept as u64;
    for message in &mut messages {
        message.parts = parts(connection, schema, &message.id)?;
    }
    Ok((messages, next < total))
}

/// The messages that end at index `end` (the newest without one), as many
/// as fit the page, and the index of the first.
fn page(
    connection: &Connection,
    schema: Schema,
    session: &str,
    end: Option<u64>,
) -> Result<(u64, Vec<Message>), ReadRefusal> {
    let total = count(connection, schema, session)?;
    let end = end.unwrap_or(total).min(total);
    let window = end.saturating_sub(MESSAGES_PER_PAGE);
    let mut messages = rows(connection, schema, session, window, end)?;
    // Newest first until the page is full; the newest message always comes,
    // so a page past the cap still moves the cursor.
    let mut bytes = 0u64;
    let mut kept = messages.len();
    for (index, message) in messages.iter().enumerate().rev() {
        if kept < messages.len() && bytes.saturating_add(message.bytes) > THREAD_PAGE_BYTES {
            break;
        }
        bytes = bytes.saturating_add(message.bytes);
        kept = index;
    }
    let start = window + kept as u64;
    messages.drain(..kept);
    for message in &mut messages {
        message.parts = parts(connection, schema, &message.id)?;
    }
    Ok((start, messages))
}

/// Which session and which past a position belongs to: the session, when it
/// was created, and the message just before the position. A session replaced
/// under the same id, or rewound past the position (an OpenCode revert drops
/// the newest messages and writes new ones in their place), gives another, so
/// a cursor taken before is refused rather than read from a stranger's index.
fn incarnation(
    connection: &Connection,
    schema: Schema,
    session: &str,
    created: u64,
    position: u64,
) -> Result<String, ReadRefusal> {
    let before = match position.checked_sub(1) {
        None => String::new(),
        Some(index) => rows(connection, schema, session, index, position)?
            .pop()
            .map(|message| message.id)
            .ok_or(ReadRefusal::from("thread_cursor_stale"))?,
    };
    Ok(format!("opencode:{session}:{created}:{before}"))
}

/// How many messages the session holds.
fn count(connection: &Connection, schema: Schema, session: &str) -> Result<u64, ReadRefusal> {
    let count = match schema {
        Schema::V1 => "SELECT count(*) FROM message WHERE session_id = ?1",
        Schema::V2 { .. } => "SELECT count(*) FROM session_message WHERE session_id = ?1",
    };
    Ok(connection
        .query_row(count, params![session], |row| row.get::<_, i64>(0))
        .map_err(|error| sql_refusal(&error))?
        .try_into()
        .unwrap_or(0))
}

/// The session's messages from index `start` up to `end`, oldest first,
/// each row past the page cap without its data.
fn rows(
    connection: &Connection,
    schema: Schema,
    session: &str,
    start: u64,
    end: u64,
) -> Result<Vec<Message>, ReadRefusal> {
    let rows = match schema {
        Schema::V1 => {
            "SELECT id, CASE WHEN length(data) <= ?2 THEN data END, length(data) \
             + (SELECT coalesce(sum(length(data)), 0) FROM part WHERE part.message_id = message.id) \
             FROM message WHERE session_id = ?1 ORDER BY time_created, id LIMIT ?3 OFFSET ?4"
        }
        Schema::V2 { parts: false } => {
            "SELECT id, CASE WHEN length(data) <= ?2 THEN json_set(data, '$.type', type) END, \
             length(data) FROM session_message WHERE session_id = ?1 ORDER BY seq LIMIT ?3 OFFSET ?4"
        }
        Schema::V2 { parts: true } => {
            "SELECT id, CASE WHEN length(data) <= ?2 THEN json_set(data, '$.type', type) END, \
             length(data) + (SELECT coalesce(sum(length(data)), 0) FROM session_part \
             WHERE session_part.message_id = message.id) \
             FROM session_message AS message WHERE session_id = ?1 ORDER BY seq LIMIT ?3 OFFSET ?4"
        }
    };
    let mut statement = connection
        .prepare(rows)
        .map_err(|error| sql_refusal(&error))?;
    statement
        .query_map(
            params![
                session,
                THREAD_PAGE_BYTES as i64,
                end.saturating_sub(start) as i64,
                start as i64
            ],
            |row| {
                Ok(Message {
                    id: row.get(0)?,
                    data: row
                        .get::<_, Option<String>>(1)?
                        .and_then(|data| serde_json::from_str(&data).ok()),
                    parts: Vec::new(),
                    bytes: row.get::<_, i64>(2)?.try_into().unwrap_or(u64::MAX),
                })
            },
        )
        .map_err(|error| sql_refusal(&error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| sql_refusal(&error))
}

/// The pieces of `message` kept in rows of their own, in OpenCode's order:
/// none for a 2.x database without `session_part`, and none for a message
/// with no part rows.
fn parts(
    connection: &Connection,
    schema: Schema,
    message: &str,
) -> Result<Vec<Option<Value>>, ReadRefusal> {
    let parts = match schema {
        Schema::V1 => {
            "SELECT CASE WHEN length(data) <= ?2 THEN data END FROM part \
             WHERE message_id = ?1 ORDER BY id LIMIT ?3"
        }
        Schema::V2 { parts: true } => {
            "SELECT CASE WHEN length(data) <= ?2 THEN data END FROM session_part \
             WHERE message_id = ?1 ORDER BY ordinal LIMIT ?3"
        }
        Schema::V2 { parts: false } => return Ok(Vec::new()),
    };
    let mut statement = connection
        .prepare(parts)
        .map_err(|error| sql_refusal(&error))?;
    statement
        .query_map(
            params![message, THREAD_PAGE_BYTES as i64, PARTS_PER_MESSAGE + 1],
            |row| {
                Ok(row
                    .get::<_, Option<String>>(0)?
                    .and_then(|data| serde_json::from_str(&data).ok()))
            },
        )
        .map_err(|error| sql_refusal(&error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| sql_refusal(&error))
}

fn draw(message: &Message, schema: Schema, thread: &mut Thread) {
    let id = Some(message.id.as_str());
    let Some(data) = &message.data else {
        thread.skip("line_capacity");
        return;
    };
    thread.at(data["time"]["created"].as_u64());
    match schema {
        Schema::V1 => {
            let role = data["role"].as_str();
            if !matches!(role, Some("user" | "assistant")) {
                thread.unreadable("opencode_message_shape");
                return;
            }
            pieces(id, &message.parts, role == Some("user"), thread);
        }
        Schema::V2 { .. } => match data["type"].as_str() {
            Some("user") => {
                let mut parts = Vec::new();
                if let Some(text) = data["text"].as_str() {
                    parts.push(Part::Text(text));
                }
                parts.extend(
                    data["files"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(file),
                );
                let origin = if data["synthetic"] == true {
                    Origin::Injected
                } else {
                    Origin::Operator
                };
                thread.user(id, origin, parts);
            }
            // OpenCode reads an assistant as its part rows followed by its
            // own `content`, which an older build may still write after the
            // split (`SessionHistory.withParts`).
            Some("assistant") => match data["content"].as_array() {
                Some(content) => {
                    pieces(id, &message.parts, false, thread);
                    content
                        .iter()
                        .for_each(|item| piece(id, item, false, thread));
                }
                None if !message.parts.is_empty() => pieces(id, &message.parts, false, thread),
                None => thread.unreadable("opencode_message_shape"),
            },
            Some("synthetic") => background_end(data, thread),
            // Turn ends, compactions and the like are not conversation.
            _ => {}
        },
    }
}

/// What OpenCode 2.x hands the agent when a background job ends: a
/// `synthetic` message whose `metadata` says the job's `source` (`shell`,
/// `subagent`), its id and `state` (`completed`, `error`, `cancelled`) and a
/// command's `exit`, with the command or the subagent's description and,
/// for a subagent, what it handed back inside its tag. Any other synthetic
/// message is not background work and stays out, as before.
fn background_end(data: &Value, thread: &mut Thread) {
    let meta = &data["metadata"];
    let (kind, task) = match meta["source"].as_str() {
        Some("shell") => (
            BackgroundKind::Command,
            meta["jobID"].as_str().or(meta["shellID"].as_str()),
        ),
        Some("subagent") => (BackgroundKind::Subagent, meta["childID"].as_str()),
        _ => return,
    };
    let exit_code = meta["exit"].as_i64();
    let result = match meta["state"].as_str() {
        Some("completed") if exit_code.is_none_or(|code| code == 0) => BackgroundResult::Ended,
        Some("completed" | "error") => BackgroundResult::Failed,
        Some("cancelled") => BackgroundResult::Stopped,
        _ => {
            thread.skip("opencode_background_end_unknown");
            return;
        }
    };
    let Some(task) = task else {
        thread.skip("opencode_background_end_unknown");
        return;
    };
    let mut end = BackgroundEnd::new(task, kind, result);
    end.exit_code = exit_code;
    end.description = data["description"].as_str().map(str::to_owned);
    if kind == BackgroundKind::Subagent {
        end.output = data["text"]
            .as_str()
            .map(|text| untagged(text, "subagent").to_owned());
    }
    thread.background_end(end);
}

/// The words inside `<tag …>` and `</tag>`, or the whole text without them.
fn untagged<'a>(text: &'a str, tag: &str) -> &'a str {
    let inner = text
        .strip_prefix(&format!("<{tag}"))
        .and_then(|rest| rest.split_once('>'))
        .map_or(text, |(_, rest)| rest);
    inner
        .trim_end()
        .strip_suffix(&format!("</{tag}>"))
        .unwrap_or(inner)
        .trim()
}

/// The pieces of a message kept in rows, up to [`PARTS_PER_MESSAGE`].
fn pieces(id: Option<&str>, parts: &[Option<Value>], user: bool, thread: &mut Thread) {
    if parts.len() as i64 > PARTS_PER_MESSAGE {
        thread.skip("part_capacity");
    }
    for part in parts.iter().take(PARTS_PER_MESSAGE as usize) {
        match part {
            Some(part) => piece(id, part, user, thread),
            None => thread.skip("line_capacity"),
        }
    }
}

/// One piece of a message: a 1.x part or an item of a 2.x message.
fn piece(id: Option<&str>, piece: &Value, user: bool, thread: &mut Thread) {
    match piece["type"].as_str() {
        Some("text") => {
            let text = piece["text"].as_str().unwrap_or_default();
            if user {
                // A part OpenCode or a plugin wrote into the operator's
                // message, such as Hide's Memory receipt.
                let origin = if piece["synthetic"] == true {
                    Origin::Injected
                } else {
                    Origin::Operator
                };
                thread.user(id, origin, [Part::Text(text)]);
            } else {
                thread.agent(id, Part::Text(text));
            }
        }
        Some("file") if user => thread.user(id, Origin::Operator, file(piece)),
        Some("reasoning") => thread.thought(id, piece["text"].as_str().unwrap_or_default()),
        Some("tool") => tool(piece, thread),
        // Step marks, snapshots, patches and the like are not conversation.
        _ => {}
    }
}

/// An attached file: 2.x keeps its data inline, 1.x as a `data:` URL; a
/// file named by its path is linked.
fn file(file: &Value) -> Option<Part<'_>> {
    let mime = file["mime"].as_str()?;
    if !mime.starts_with("image/") {
        return None;
    }
    if let Some(data) = file["data"].as_str() {
        return Some(Part::Image { data, mime });
    }
    let url = file["url"].as_str()?;
    if let Some(data) = url
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(";base64,"))
        .map(|(_, data)| data)
    {
        return Some(Part::Image { data, mime });
    }
    url.strip_prefix("file://").map(|path| Part::ImagePath {
        path: path.to_owned(),
        mime: Some(mime.to_owned()),
    })
}

fn tool(piece: &Value, thread: &mut Thread) {
    let name = piece["name"]
        .as_str()
        .or(piece["tool"].as_str())
        .unwrap_or_default();
    let Some(id) = piece["id"].as_str().or(piece["callID"].as_str()) else {
        thread.unreadable("opencode_tool_shape");
        return;
    };
    let state = &piece["state"];
    let input = &state["input"];
    let path = input["path"].as_str().or(input["filePath"].as_str());
    let text = |key: &str| input[key].as_str().unwrap_or_default();
    let call = match name {
        // The to-do list is the plan, not a call (B5).
        "todowrite" => {
            thread.plan(todos(input));
            return;
        }
        "shell" | "bash" => Call::new(id, name, ToolKind::Execute)
            .title(text("command"))
            .shell(HookDialect::OpenCode),
        "read" => {
            Call::new(id, name, ToolKind::Read).title(format!("Read {}", path.unwrap_or_default()))
        }
        "write" => {
            let mut call = Call::new(id, name, ToolKind::Edit)
                .title(format!("Write {}", path.unwrap_or_default()));
            if let Some(path) = path {
                call = call.diff(FileDiff {
                    path: path.to_owned(),
                    before: None,
                    after: text("content").to_owned(),
                });
            }
            call
        }
        "edit" => {
            let mut call = Call::new(id, name, ToolKind::Edit)
                .title(format!("Edit {}", path.unwrap_or_default()));
            if let Some(path) = path {
                call = call.diff(FileDiff {
                    path: path.to_owned(),
                    before: Some(text("oldString").to_owned()),
                    after: text("newString").to_owned(),
                });
            }
            call
        }
        "glob" | "grep" | "list" => Call::new(id, name, ToolKind::Search),
        "webfetch" | "websearch" => Call::new(id, name, ToolKind::Fetch),
        "task" => Call::new(id, name, ToolKind::Think).title(match text("description") {
            "" => name,
            description => description,
        }),
        _ => Call::new(id, name, ToolKind::Other),
    };
    let call = match path {
        Some(path) => call.path(path),
        None => call,
    };
    // A tool says when it ran and ended (2.x `ran`/`completed`, 1.x
    // `state.time`); without that it is dated by its message.
    let message_at = thread.at_ms();
    let time = (&piece["time"], &state["time"]);
    thread.at(time.0["ran"]
        .as_u64()
        .or(time.1["start"].as_u64())
        .or(message_at));
    thread.call(call.input(input));
    thread.at(time.0["completed"].as_u64().or(time.1["end"].as_u64()));

    let status = state["status"].as_str();
    let exit = state["metadata"]["exit"].as_i64();
    let failed = status == Some("error") || exit.is_some_and(|exit| exit != 0);
    let mut texts = state["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["text"].as_str())
        .chain(state["output"].as_str())
        .collect::<Vec<_>>();
    texts.extend(state["error"].as_str());
    // A file change shows its diff; its result text only confirms it.
    let output = (!matches!(name, "edit" | "write") || failed).then(|| texts.join("\n"));
    thread.result(
        id,
        Outcome {
            failed,
            running: matches!(status, Some("pending" | "running")),
            output,
            images: state["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|item| item["type"] == "file" || item["type"] == "image")
                .filter_map(file)
                .collect(),
            diffs: Vec::new(),
            // A `question` call keeps the operator's picks by question.
            answers: state["metadata"]["answers"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .filter_map(|(at, answer)| {
                    Some((
                        AnswerKey::Index(at),
                        crate::turns::native::answer_text(answer)?,
                    ))
                })
                .collect(),
            background: None,
        },
    );
    thread.at(message_at);
}

fn todos(input: &Value) -> Vec<Step> {
    input["todos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|todo| Step {
            text: todo["content"].as_str().unwrap_or_default().to_owned(),
            status: match todo["status"].as_str() {
                Some("in_progress") => PlanEntryStatus::InProgress,
                Some("completed") => PlanEntryStatus::Completed,
                _ => PlanEntryStatus::Pending,
            },
        })
        .collect()
}
