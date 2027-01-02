//! Background work a Claude Code or agy (Antigravity CLI) session started and
//! that will wake the agent again when it ends (PRD agent-blocked-state B18,
//! D-26).
//!
//! Only a record the agent's own process wrote proves a device: in Claude
//! Code, the start text its tool returned, the `task-notification` that ends
//! it, the result of a `TaskStop` call that says it stopped the task, and the
//! `SessionStart` hook record that marks a new process (a device never
//! outlives the process that started it); in agy, the step it leaves running
//! for a call it moved to the background, the message the task sends when it
//! ends, and the notice that a restart stopped every task ([`antigravity`]).
//! Anything the records do not show is not a device.
//!
//! A record too large to keep is read by structure, never by its words: which
//! record kind it is, which tool a call names and which call a result answers
//! (`conversation_cursor::LargeRecord`). The calls to tools that can start or
//! stop work are marked here, so the result of one that cannot be read is
//! known to be one that may have started or stopped a device.

use serde_json::Value;

use super::{NATIVE_ID_LIMIT_BYTES, TurnMark, WakeMark, native::TOOL_MARK_LIMIT};
use crate::SkipReason;
use crate::claude_attachment::Attachment;

/// How the message of a shell command that runs on opens, each before its id.
const COMMAND_STARTED: [&str; 3] = [
    "Command running in background with ID: ",
    "Command was moved to the background (ID: ",
    "Command was manually backgrounded by user with ID: ",
];
const TIMED_OUT: &str = "Command did not complete within its ";
const MOVED_TO_BACKGROUND: &str = "was moved to the background (ID: ";
/// An MCP server's call that runs on: `MCP tool "<name>" was moved to the
/// background as task <id>…`, `…is still running after 30s. It was moved to the
/// background as task <id>…`, `…, running in the background as task <id>`.
const MCP_TOOL: &str = "MCP tool \"";
const BACKGROUND_TASK: &str = " the background as task ";
const MONITOR_STARTED: &str = "Monitor started (task ";
const AGENT_LAUNCHED: &str = "Async agent launched successfully";
const NOTIFICATION: &str = "<task-notification>";

/// Whether the result of a call to the tool `name` may say that background
/// work started or was stopped: a shell command that runs on or moves to the
/// background, a monitor, a launched agent (`Task` is the name an older Claude
/// Code gave `Agent`), a `TaskStop`. The result of any other tool is not read
/// for either by a record too large to keep; a record that is kept is read for
/// both whatever tool wrote it.
pub(crate) fn moves_work(name: &str) -> bool {
    matches!(
        name,
        "Bash" | "PowerShell" | "Monitor" | "Agent" | "Task" | "TaskStop"
    )
}

/// Whether the records follow what a call to the tool `name` starts: it ends
/// with its call, or its result says what runs on ([`task_start`]). Every other
/// tool counts as one that may leave work nothing names, a tool a later Claude
/// Code adds among them, since the operator's own CLI updates by itself: today
/// a timer that wakes the agent later (`CronCreate`, `ScheduleWakeup`), a
/// `Workflow`, and a subagent taken up again (`SendMessage`). An MCP server's
/// tools (`mcp__…`) are the one exception to the names: a call of theirs moved
/// to the background is read, and what the server does by itself after its
/// answer is not the agent's work and is not seen.
pub(crate) fn followed(name: &str) -> bool {
    moves_work(name)
        || name.starts_with("mcp__")
        || matches!(
            name,
            "AskUserQuestion"
                | "CronDelete"
                | "CronList"
                | "Edit"
                | "EnterPlanMode"
                | "ExitPlanMode"
                | "Glob"
                | "Grep"
                | "LSP"
                | "ListMcpResourcesTool"
                | "MultiEdit"
                | "NotebookEdit"
                | "Read"
                | "ReadMcpResourceTool"
                | "Skill"
                | "TaskCreate"
                | "TaskGet"
                | "TaskList"
                | "TaskOutput"
                | "TaskUpdate"
                | "TodoWrite"
                | "ToolSearch"
                | "WebFetch"
                | "WebSearch"
                | "Write"
        )
}

pub(crate) type Parser = fn(&Value) -> Result<Option<TurnMark>, SkipReason>;

/// The kinds of session record [`claude`] takes marks from; a record of any
/// other kind carries none. A record too large to keep is told apart by this
/// kind alone, so a kind added here is one the compiler has the large-record
/// reader decide as well (`conversation_cursor::LargeRecord::wake_mark`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Record {
    /// A hook that began a process, or a queued command that ends a task.
    Attachment,
    /// A queued notification that ends a task.
    QueueOperation,
    /// A tool's result, which may start or stop a task.
    User,
    /// A call to a tool that may start or stop a task.
    Assistant,
}

impl Record {
    pub(crate) fn of(kind: &str) -> Option<Self> {
        match kind {
            "attachment" => Some(Self::Attachment),
            "queue-operation" => Some(Self::QueueOperation),
            "user" => Some(Self::User),
            "assistant" => Some(Self::Assistant),
            _ => None,
        }
    }
}

/// The wake marks one Claude Code record carries; empty for most records.
pub(crate) fn claude(item: &Value) -> Result<Option<TurnMark>, SkipReason> {
    let mut marks = Vec::new();
    match item
        .get("type")
        .and_then(Value::as_str)
        .and_then(Record::of)
    {
        Some(Record::Attachment) => attachment(item, &mut marks),
        Some(Record::QueueOperation)
            if item.get("operation").and_then(Value::as_str) == Some("enqueue") =>
        {
            if let Some(text) = item.get("content").and_then(Value::as_str) {
                notifications(text, &mut marks);
            }
        }
        Some(Record::User) => user(item, &mut marks),
        Some(Record::Assistant) => assistant(item, &mut marks),
        Some(Record::QueueOperation) | None => {}
    }
    Ok((!marks.is_empty()).then_some(TurnMark::Wake(marks)))
}

/// Keeps a record's marks bounded. A record with more than the limit, or a
/// task or call id too long to keep, is one this reader cannot follow, so what
/// it says about devices is lost (`WakeMark::Lost`); it never fails the read
/// the turn and label depend on.
fn push(marks: &mut Vec<WakeMark>, mark: Option<WakeMark>) {
    match mark {
        Some(mark) if marks.len() < TOOL_MARK_LIMIT => marks.push(mark),
        _ if marks.last() == Some(&WakeMark::Lost) => {}
        _ => marks.push(WakeMark::Lost),
    }
}

fn attachment(item: &Value, marks: &mut Vec<WakeMark>) {
    match Attachment::of(item) {
        Some(Attachment::HookSuccess {
            hook_name: Some("SessionStart:startup" | "SessionStart:resume"),
        }) => push(marks, Some(WakeMark::Boot)),
        Some(Attachment::QueuedCommand { prompt: Some(text) }) => notifications(text, marks),
        _ => {}
    }
}

/// Every `<task-notification>` in `text` that names a finished task. A
/// `running` status, or a notification with none, is an event of a task that
/// goes on.
fn notifications(text: &str, marks: &mut Vec<WakeMark>) {
    for end in task_ends(text) {
        push(marks, id_of(end.id).map(|id| WakeMark::Ended { id }));
    }
}

/// How a task a `<task-notification>` names ended, by its `status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TaskStatus {
    Completed,
    Failed,
    /// `killed` or `stopped`: ended by Claude, the operator or a process that
    /// went away, not by itself.
    Stopped,
}

/// One `<task-notification>` that says a task ended, in Claude Code's own
/// tags: the one reading both the wait (`WakeMark::Ended`) and the
/// conversation's line where the work ended (`thread::claude`) take, so the
/// two never say different things.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TaskEnd<'a> {
    pub id: &'a str,
    pub status: TaskStatus,
    /// The call that started the task (`tool-use-id`).
    pub call: Option<&'a str>,
    /// Claude Code's one line about it: `Background command "<what>"
    /// completed (exit code 0)`, `Agent "<what>" finished`, `Monitor
    /// "<what>" stream ended`.
    pub summary: Option<&'a str>,
    /// What a subagent handed back.
    pub result: Option<&'a str>,
    /// A subagent's `<usage>`: its `tool_uses` and `duration_ms` tags.
    pub usage: Option<&'a str>,
}

/// The tasks `text`'s notifications say ended, in order; an event of a task
/// that goes on (a monitor's, with no status or `running`) is none.
pub(crate) fn task_ends(text: &str) -> impl Iterator<Item = TaskEnd<'_>> {
    text.split(NOTIFICATION).skip(1).filter_map(|part| {
        let part = part.split("</task-notification>").next().unwrap_or(part);
        let status = match tag(part, "status")?.trim() {
            "completed" => TaskStatus::Completed,
            "failed" => TaskStatus::Failed,
            "killed" | "stopped" => TaskStatus::Stopped,
            _ => return None,
        };
        // A subagent's text comes last and may hold anything, so it is read
        // from its own tags only after the fixed ones.
        let result = part.find("<result>").and_then(|start| {
            let body = &part[start + "<result>".len()..];
            Some(&body[..body.rfind("</result>")?])
        });
        Some(TaskEnd {
            id: tag(part, "task-id")?.trim(),
            status,
            call: tag(part, "tool-use-id").map(str::trim),
            summary: tag(part, "summary").map(str::trim),
            result,
            usage: tag(part, "usage"),
        })
    })
}

/// The number in `usage`'s `<name>` tag.
pub(crate) fn usage_number(usage: &str, name: &str) -> Option<u64> {
    tag(usage, name)?.trim().parse().ok()
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let rest = &text[text.find(&open)? + open.len()..];
    Some(&rest[..rest.find(&format!("</{name}>"))?])
}

fn id_of(id: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= NATIVE_ID_LIMIT_BYTES).then(|| id.to_owned())
}

/// Background work a tool result's own message says its call started.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TaskStart<'a> {
    /// A shell command, run there at once or moved there while it ran.
    Command(&'a str),
    /// An MCP server's call, moved there while it ran.
    McpCall(&'a str),
    /// A monitor, with the text after its id, which may say when it expires.
    Monitor {
        id: &'a str,
        rest: &'a str,
    },
    Subagent(&'a str),
}

/// What the tool result `block` of the user record `record` says its call
/// started in the background: the one reading of a start, which the wait and
/// the thread's start mark both take. The record's own fields say it first,
/// whatever the words are and wherever they stand (a command that timed out
/// says it after its output); the words are read for what has no field.
pub(crate) fn task_start<'a>(record: &'a Value, block: &'a Value) -> Option<TaskStart<'a>> {
    if block["is_error"] == true {
        return None;
    }
    let result = &record["toolUseResult"];
    if let Some(id) = result["backgroundTaskId"].as_str() {
        return Some(TaskStart::Command(id));
    }
    // A subagent, or a skill that runs as one, that goes on past its call.
    if result["status"] == "async_launched"
        || (result["status"] == "forked" && result["background"] == true)
    {
        return result["agentId"].as_str().map(TaskStart::Subagent);
    }
    match &block["content"] {
        Value::String(text) => started_by(text),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .find_map(started_by),
        _ => None,
    }
}

/// Whether the result in `record` says its call left something in a state this
/// reader cannot follow: a teammate it spawned (`teammate_spawned`), whose end
/// no record names, an agent elsewhere (`remote_launched`), a state a later
/// Claude Code adds, or one that goes on with no id. Work may run on there that
/// no start names. A forked skill's result is written once the skill ended,
/// unless it says `background`.
pub(crate) fn start_unknown(record: &Value) -> bool {
    let result = &record["toolUseResult"];
    match result["status"].as_str() {
        None | Some("completed") => false,
        Some("forked") if result["background"] != true => false,
        Some("async_launched" | "forked") => !result["agentId"].is_string(),
        Some(_) => true,
    }
}

/// A task a call stopped, as the call's result names it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TaskStopped<'a> {
    pub id: &'a str,
    /// The task was a subagent. A command and a monitor are both `local_bash`
    /// to a stop, which does not say which of the two it stopped.
    pub subagent: bool,
    /// What it ran: a command's or a monitor's command line, a subagent's
    /// description.
    pub command: Option<&'a str>,
}

/// The task the tool result `block` of the user record `record` says its call
/// stopped, in the record's own fields: the one reading of a stop, which the
/// wait and the thread's end line both take. A refused stop is an error and
/// stops nothing. The result says it by itself, with no need of its call, since
/// a page of the thread may begin between the two; and it is often all that
/// does: Claude Code writes no `<task-notification>` for a command or a monitor
/// its agent stopped, nor for a subagent stopped while it waited on its own
/// work (2.1.312 and 2.1.358, `tests/fixtures/thread/background-end`).
pub(crate) fn task_stopped<'a>(record: &'a Value, block: &Value) -> Option<TaskStopped<'a>> {
    if block["is_error"] == true {
        return None;
    }
    let result = &record["toolUseResult"];
    let (id, kind) = (result["task_id"].as_str()?, result["task_type"].as_str()?);
    Some(TaskStopped {
        id,
        subagent: kind == "local_agent",
        command: result["command"].as_str(),
    })
}

/// What a tool result's `text` says its call started.
fn started_by(text: &str) -> Option<TaskStart<'_>> {
    let timed_out = opening(text, TIMED_OUT).and_then(|rest| after(rest, MOVED_TO_BACKGROUND));
    if let Some(id) = COMMAND_STARTED
        .iter()
        .find_map(|marker| opening(text, marker))
        .or(timed_out)
        .and_then(token)
    {
        return Some(TaskStart::Command(id));
    }
    if let Some(id) = opening(text, MCP_TOOL)
        .and_then(|rest| after(rest, BACKGROUND_TASK))
        .and_then(token)
    {
        return Some(TaskStart::McpCall(id));
    }
    if let Some(rest) = opening(text, MONITOR_STARTED)
        && let Some(id) = token(rest)
    {
        return Some(TaskStart::Monitor { id, rest });
    }
    if text.trim_start().starts_with(AGENT_LAUNCHED)
        && let Some(id) = after(text, "agentId: ").and_then(token)
    {
        return Some(TaskStart::Subagent(id));
    }
    None
}

/// The task id that begins at the start of `text`.
fn token(text: &str) -> Option<&str> {
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .unwrap_or(text.len());
    (end > 0).then(|| &text[..end])
}

fn after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    Some(&text[text.find(marker)? + marker.len()..])
}

/// What follows `marker` when the tool's own message opens with it. A start
/// marker quoted in a file or a search result the agent read sits mid-text and
/// proves nothing.
fn opening<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    text.trim_start().strip_prefix(marker)
}

fn user(item: &Value, marks: &mut Vec<WakeMark>) {
    let Some(blocks) = item.pointer("/message/content").and_then(Value::as_array) else {
        return;
    };
    let at = || crate::timestamp_ms(item.get("timestamp")).ok();
    for block in blocks {
        if block.get("type").and_then(Value::as_str) != Some("tool_result") {
            continue;
        }
        // A call id too long to keep names no call this tracker holds.
        if let Some(call) = block
            .get("tool_use_id")
            .and_then(Value::as_str)
            .and_then(id_of)
        {
            push(marks, Some(WakeMark::Answered { call, read: true }));
        }
        if let Some(stopped) = task_stopped(item, block) {
            push(marks, id_of(stopped.id).map(|id| WakeMark::Ended { id }));
            continue;
        }
        let Some(start) = task_start(item, block) else {
            continue;
        };
        let (id, subagent, rest) = match start {
            TaskStart::Command(id) | TaskStart::McpCall(id) => (id, false, None),
            TaskStart::Subagent(id) => (id, true, None),
            TaskStart::Monitor { id, rest } => (id, false, Some(rest)),
        };
        let expires = match rest {
            None => None,
            Some(rest) => {
                // A monitor that announces an expiry but has no time to
                // count it from cannot be proven alive.
                let expires = match after(rest, "expires in ").and_then(duration_ms) {
                    Some(ms) => at().map(|at| Some(at.saturating_add(ms))),
                    None => Some(None),
                };
                let Some(expires) = expires else {
                    push(marks, None);
                    continue;
                };
                expires
            }
        };
        push(
            marks,
            id_of(id).map(|id| WakeMark::Started {
                id,
                expires_at_unix_ms: expires,
                subagent,
            }),
        );
    }
}

/// `30m`, `90s`, `2h` at the start of `text`.
fn duration_ms(text: &str) -> Option<u64> {
    let digits = text.find(|c: char| !c.is_ascii_digit())?;
    let value: u64 = text[..digits].parse().ok()?;
    let unit = match text[digits..].chars().next()? {
        's' => 1_000,
        'm' => 60_000,
        'h' => 3_600_000,
        _ => return None,
    };
    value.checked_mul(unit)
}

/// A call to a tool that can start or stop work. It does neither by itself:
/// the result of the call says so (a refused stop, or one with no result yet,
/// leaves its task running). A call whose id cannot be kept cannot be paired
/// with its result, so what it says is lost.
fn assistant(item: &Value, marks: &mut Vec<WakeMark>) {
    let Some(blocks) = item.pointer("/message/content").and_then(Value::as_array) else {
        return;
    };
    for block in blocks {
        if block.get("type").and_then(Value::as_str) != Some("tool_use") {
            continue;
        }
        let Some(name) = block.get("name").and_then(Value::as_str) else {
            continue;
        };
        if moves_work(name) {
            let call = block.get("id").and_then(Value::as_str).and_then(id_of);
            push(marks, call.map(|call| WakeMark::Call { call }));
        }
    }
}

/// The line of the step agy leaves running for a call it moved to the
/// background, and the line after it that says what the task runs.
const AGY_STARTED: &str = "Tool is running as a background task with task id: ";
const AGY_DESCRIPTION: &str = "Task Description: ";
/// How the description of a `schedule` call's one-shot timer opens
/// (`Timer: 6m, Prompt: <what it will say>`).
const AGY_TIMER: &str = "Timer: ";
/// How a message to the conversation opens: `[Message] timestamp=<when>
/// sender=<task, subagent or system> priority=<…> content=<text>`.
const AGY_MESSAGE: &str = "[Message] ";
const AGY_SENDER: &str = " sender=";
const AGY_CONTENT: &str = " content=";
/// agy's own messages, which no task sends.
const AGY_SYSTEM: &str = "system";
/// agy's notice, on the first prompt after it restarted, that the restart
/// ended every task the process before it ran.
const AGY_ALL_STOPPED: &str = "[Notice] All your subagents and background tasks have been stopped";
/// The one message a task sends that does not end it: a command still
/// running past the time its call set.
const AGY_STILL_RUNNING: &str = "Background command is still running after ";

/// A call agy moved to the background, as the result step it leaves
/// `RUNNING` names it: the task's id and what it runs. The one reading of an
/// agy start, which the wait and the conversation's start mark both take; a
/// finished step that only quotes the words (a command that printed a
/// transcript) starts nothing.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AgyStart<'a> {
    pub id: &'a str,
    pub description: &'a str,
}

pub(crate) fn agy_task_start(step: &Value) -> Option<AgyStart<'_>> {
    if step.get("type").and_then(Value::as_str) != Some("GENERIC")
        || step.get("status").and_then(Value::as_str) != Some("RUNNING")
    {
        return None;
    }
    let content = step.get("content").and_then(Value::as_str)?;
    let field = |name: &str| {
        content
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .map(str::trim)
    };
    Some(AgyStart {
        id: field(AGY_STARTED)?,
        description: field(AGY_DESCRIPTION)?,
    })
}

/// The wake marks one agy step carries; empty for most steps.
///
/// agy writes no record when a process starts. The conversation's first step
/// is written by the process that began it, and a later process says it
/// began only on its first prompt, in a notice that the restart stopped every
/// task: until that prompt, the tasks of the process before still read as
/// running. A task ends with the message it sends the conversation (a
/// command's result, a canceled task's, a timer's prompt). A timer with a
/// condition ends early and silently when a message it waits for comes
/// first, so a timer counts only until it is due.
pub(crate) fn antigravity(step: &Value) -> Result<Option<TurnMark>, SkipReason> {
    let mut marks = Vec::new();
    if crate::antigravity::step_index(step) == Some(0) {
        push(&mut marks, Some(WakeMark::Boot));
    }
    // A timer that cannot be timed is not proven alive.
    if let Some(start) = agy_task_start(step)
        && let Some(expires_at_unix_ms) = agy_expiry(step, start.description)
    {
        push(
            &mut marks,
            id_of(start.id).map(|id| WakeMark::Started {
                id,
                expires_at_unix_ms,
                subagent: false,
            }),
        );
    }
    if let Some((sender, content)) = agy_message(step) {
        match sender {
            AGY_SYSTEM if content.starts_with(AGY_ALL_STOPPED) => {
                push(&mut marks, Some(WakeMark::Boot));
            }
            AGY_SYSTEM => {}
            _ if content.starts_with(AGY_STILL_RUNNING) => {}
            // A subagent's message names a conversation no device carries.
            task => push(&mut marks, id_of(task).map(|id| WakeMark::Ended { id })),
        }
    }
    Ok((!marks.is_empty()).then_some(TurnMark::Wake(marks)))
}

/// When the task a start step names is due on its own: `Some(None)` for a
/// task that is not, the timer's due time for a timer, and `None` for a timer
/// whose time cannot be read.
pub(crate) fn agy_expiry(step: &Value, description: &str) -> Option<Option<u64>> {
    let Some(timer) = description.strip_prefix(AGY_TIMER) else {
        return Some(None);
    };
    let ms = agy_duration_ms(timer.split(',').next().unwrap_or_default())?;
    let at = crate::timestamp_ms(step.get("created_at")).ok()?;
    Some(Some(at.saturating_add(ms)))
}

/// The sender and the text of the message agy hands the agent in a system
/// step it wrote itself, from the line that opens with `[Message]`: the one
/// reading of a message, which the wait and the conversation's end line both
/// take. A step a hook injected (`SYSTEM_SDK`) that quotes one says nothing.
pub(crate) fn agy_message(step: &Value) -> Option<(&str, &str)> {
    if step.get("type").and_then(Value::as_str) != Some("SYSTEM_MESSAGE")
        || step.get("source").and_then(Value::as_str) != Some("SYSTEM")
    {
        return None;
    }
    let content = step.get("content").and_then(Value::as_str)?;
    let (at, _) = content
        .match_indices(AGY_MESSAGE)
        .find(|(at, _)| *at == 0 || content[..*at].ends_with('\n'))?;
    let message = &content[at + AGY_MESSAGE.len()..];
    let sender = after(message.lines().next()?, AGY_SENDER)?;
    let sender = &sender[..sender.find(' ').unwrap_or(sender.len())];
    Some((sender, after(message, AGY_CONTENT)?))
}

/// `6m`, `10s`, `1h30m`: a timer's whole duration, or none.
fn agy_duration_ms(text: &str) -> Option<u64> {
    let mut rest = text.trim();
    let mut total = 0u64;
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit())?;
        let value: u64 = rest[..digits].parse().ok()?;
        rest = &rest[digits..];
        let unit = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let scale = match &rest[..unit] {
            "ms" => 1,
            "s" => 1_000,
            "m" => 60_000,
            "h" => 3_600_000,
            _ => return None,
        };
        rest = &rest[unit..];
        total = total.checked_add(value.checked_mul(scale)?)?;
    }
    (total > 0).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The marks about devices, without the answer every tool result gives.
    fn marks(item: Value) -> Vec<WakeMark> {
        let marks = match claude(&item).unwrap() {
            Some(TurnMark::Wake(marks)) => marks,
            None => Vec::new(),
            other => panic!("{other:?}"),
        };
        marks
            .into_iter()
            .filter(|mark| !matches!(mark, WakeMark::Answered { .. }))
            .collect()
    }

    fn result(text: &str) -> Value {
        json!({"type": "user", "timestamp": "2026-10-07T13:15:43.912Z",
            "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t", "content": text}]}})
    }

    fn started(id: &str) -> WakeMark {
        WakeMark::Started {
            id: id.into(),
            expires_at_unix_ms: None,
            subagent: false,
        }
    }

    #[test]
    fn each_way_claude_starts_background_work_names_its_task() {
        assert_eq!(
            marks(result(
                "Command running in background with ID: bz0nfp0pu. Output is being written to: /x"
            )),
            [started("bz0nfp0pu")]
        );
        assert_eq!(
            marks(result(
                "Command did not complete within its 600s timeout and was moved to the background (ID: bjbx2pcf9). Output"
            )),
            [started("bjbx2pcf9")]
        );
        let launched = json!({"type": "user", "message": {"content": [{"type": "tool_result",
            "content": [{"type": "text", "text": "Async agent launched successfully. (internal)\nagentId: a7359e5355eca4579 (internal ID)\nThe agent is working"}]}]}});
        assert_eq!(
            marks(launched),
            [WakeMark::Started {
                id: "a7359e5355eca4579".into(),
                expires_at_unix_ms: None,
                subagent: true,
            }]
        );
    }

    /// Every way Claude Code (2.1.312, in the pinned adapter, and 2.1.357) says that a call runs on past its result:
    /// the words of its shell tool, an MCP server's and a skill's, and the
    /// fields its shell tool and a skill write beside them. Read again when
    /// the adapter's pin is raised (docs/install/first-launch.md).
    #[test]
    fn every_message_of_a_call_that_runs_on_names_its_task() {
        for words in [
            "Command running in background with ID: b1. Output is being written to: /x",
            "Command did not complete within its 600s timeout and was moved to the background (ID: b1). Output is being written to: /x",
            "Command was moved to the background (ID: b1) so that a message that arrived while it was running can reach you; it was not interrupted.",
            "Command was moved to the background (ID: b1) after running for 120s. Output is being written to: /x",
            "Command was manually backgrounded by user with ID: b1. Output is being written to: /x",
            "MCP tool \"db query\" is still running after 30s. It was moved to the background as task b1 and keeps running; you'll receive a notification",
            "MCP tool \"db query\" was moved to the background as task b1 so that a message that arrived while it was running can reach you",
            "MCP tool \"db query\" started server-side task t9, running in the background as task b1.",
        ] {
            assert_eq!(marks(result(words)), [started("b1")], "{words}");
        }
        // The fields say it where the words stand after the command's output.
        let mut behind = result("line 1\nCommand did not complete within its 5s timeout");
        behind["toolUseResult"] = json!({"stdout": "line 1", "backgroundTaskId": "b1"});
        assert_eq!(marks(behind), [started("b1")]);
        let mut skill = result("Read(1)\nSkill \"review\" launched (forked execution)");
        skill["toolUseResult"] =
            json!({"success": true, "status": "forked", "background": true, "agentId": "a1"});
        assert_eq!(
            marks(skill.clone()),
            [WakeMark::Started {
                id: "a1".into(),
                expires_at_unix_ms: None,
                subagent: true,
            }]
        );
        // A subagent says it by its state, whatever its words are.
        let mut launched = result("Launched.");
        launched["toolUseResult"] = json!({"status": "async_launched", "agentId": "a1"});
        assert_eq!(marks(launched), marks(skill.clone()));
        // A skill that ended with its call, and a call its server took back.
        skill["toolUseResult"]["background"] = json!(false);
        assert!(marks(skill).is_empty());
        assert!(
            marks(result(
                "MCP tool \"db query\" started server-side task t9, but it was not moved to the background: 3 tasks have been moved there"
            ))
            .is_empty()
        );
    }

    /// A result in a state nobody checked may have left work running.
    #[test]
    fn a_result_in_a_state_not_known_is_told_from_one_that_ended() {
        for (result, unknown) in [
            (
                json!({"status": "teammate_spawned", "teammate_id": "t1"}),
                true,
            ),
            (json!({"status": "remote_launched"}), true),
            (json!({"status": "a_new_state"}), true),
            (json!({"status": "async_launched"}), true),
            (json!({"status": "async_launched", "agentId": "a1"}), false),
            (json!({"status": "forked", "background": true}), true),
            (json!({"status": "forked", "agentId": "a1"}), false),
            (json!({"status": "completed"}), false),
            (json!({"stdout": ""}), false),
            (json!("Error: it failed"), false),
        ] {
            let record = json!({"toolUseResult": result});
            assert_eq!(start_unknown(&record), unknown, "{result}");
        }
    }

    /// A tool nobody checked is one whose work may run on.
    #[test]
    fn only_a_tool_known_to_end_or_to_say_what_runs_on_is_followed() {
        for name in ["Bash", "PowerShell", "Read", "Skill", "mcp__db__query"] {
            assert!(followed(name), "{name}");
        }
        for name in [
            "CronCreate",
            "ScheduleWakeup",
            "Workflow",
            "SendMessage",
            "ANewTool",
        ] {
            assert!(!followed(name), "{name}");
        }
    }

    #[test]
    fn a_monitor_expires_after_the_time_it_announces() {
        let at = crate::parse_rfc3339_unix_ms("2026-10-07T13:15:43.912Z").unwrap();
        assert_eq!(
            marks(result(
                "Monitor started (task bcwkc73y4, expires in 30m unless the source ends first; you get one notice"
            )),
            [WakeMark::Started {
                id: "bcwkc73y4".into(),
                expires_at_unix_ms: Some(at + 30 * 60_000),
                subagent: false,
            }]
        );
    }

    #[test]
    fn a_failed_start_and_ordinary_results_name_no_task() {
        let mut failed = result("Command running in background with ID: x");
        failed["message"]["content"][0]["is_error"] = json!(true);
        assert!(marks(failed).is_empty());
        assert!(marks(result("Compiling hide v0.1.0")).is_empty());
    }

    #[test]
    fn a_task_ends_by_notification_in_either_record() {
        let notification = |status: &str| {
            format!(
                "<task-notification>\n<task-id>bz0nfp0pu</task-id>\n<status>{status}</status>\n</task-notification>"
            )
        };
        let ended = WakeMark::Ended {
            id: "bz0nfp0pu".into(),
        };
        for status in ["completed", "failed", "killed", "stopped"] {
            assert_eq!(
                marks(
                    json!({"type": "queue-operation", "operation": "enqueue", "content": notification(status)})
                ),
                std::slice::from_ref(&ended)
            );
            assert_eq!(
                marks(
                    json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": notification(status)}})
                ),
                std::slice::from_ref(&ended)
            );
        }
        assert!(marks(json!({"type": "queue-operation", "operation": "enqueue", "content": notification("running")})).is_empty());
        assert!(marks(json!({"type": "queue-operation", "operation": "dequeue", "content": notification("completed")})).is_empty());
    }

    /// A `TaskStop`'s result, as Claude Code writes it for a command and for a
    /// subagent; a refused one is an error whose record keeps its words alone.
    #[test]
    fn a_stop_ends_the_task_its_result_names_and_a_refused_one_ends_nothing() {
        let stopped = |kind: &str, task: &str| {
            json!({"type": "user", "toolUseResult": {"message": format!("Successfully stopped task: {task} (sleep 9)"),
                "task_id": task, "task_type": kind, "command": "sleep 9"},
                "message": {"content": [{"type": "tool_result", "tool_use_id": "toolu_1", "content": "{}"}]}})
        };
        for kind in ["local_bash", "local_agent"] {
            assert_eq!(
                marks(stopped(kind, "bz0nfp0pu")),
                [WakeMark::Ended {
                    id: "bz0nfp0pu".into()
                }],
                "{kind}"
            );
        }
        // What it stopped is not known when its id cannot be kept.
        assert_eq!(
            marks(stopped(
                "local_bash",
                &"x".repeat(NATIVE_ID_LIMIT_BYTES + 1)
            )),
            [WakeMark::Lost]
        );
        // An error stops nothing, whatever fields stand beside it.
        let mut refused = stopped("local_bash", "bz0nfp0pu");
        refused["message"]["content"][0]["is_error"] = json!(true);
        assert!(marks(refused.clone()).is_empty());
        refused["toolUseResult"] = json!("Error: No task found with ID: bz0nfp0pu");
        assert!(marks(refused).is_empty());
    }

    fn call(name: &str, id: Value) -> Value {
        json!({"type": "assistant", "message": {"content": [
            {"type": "text", "text": "running it"},
            {"type": "tool_use", "id": id, "name": name, "input": {}}]}})
    }

    #[test]
    fn a_call_to_a_tool_that_can_start_or_stop_work_names_its_call() {
        for name in ["Bash", "Monitor", "Agent", "Task", "TaskStop"] {
            assert_eq!(
                marks(call(name, json!("toolu_1"))),
                [WakeMark::Call {
                    call: "toolu_1".into()
                }],
                "{name}"
            );
        }
        // Any other tool's result is read for neither, and a call whose id
        // cannot be kept cannot be paired with its result.
        assert!(marks(call("Read", json!("toolu_1"))).is_empty());
        assert!(marks(call("mcp__x__screenshot", json!("toolu_1"))).is_empty());
        assert_eq!(marks(call("Bash", json!(null))), [WakeMark::Lost]);
        assert_eq!(marks(call("Bash", json!(""))), [WakeMark::Lost]);
        assert_eq!(
            marks(call("Bash", json!("x".repeat(NATIVE_ID_LIMIT_BYTES + 1)))),
            [WakeMark::Lost]
        );
    }

    const AGY_TASK: &str = "2612d036-7219-453e-9e0b-bc2b7f4c97a8/task-308";

    fn agy_marks(step: &Value) -> Vec<WakeMark> {
        match antigravity(step).unwrap() {
            Some(TurnMark::Wake(marks)) => marks,
            None => Vec::new(),
            other => panic!("{other:?}"),
        }
    }

    /// agy 1.5.30's result step for a call it moved to the background, as
    /// written on 2026-12-15.
    fn agy_started(status: &str, description: &str) -> Value {
        json!({"step_index": 308, "source": "MODEL", "type": "GENERIC", "status": status,
            "created_at": "2026-12-15T00:51:38Z",
            "content": format!("Created At: 2026-12-15T09:51:38+09:00\nTool is running as a background task with task id: {AGY_TASK}\nTask Description: {description}\nTask logs are available at: file:///x/task-308.log\n")})
    }

    fn agy_sent(sender: &str, content: &str) -> Value {
        json!({"step_index": 311, "source": "SYSTEM", "type": "SYSTEM_MESSAGE", "status": "DONE",
            "created_at": "2026-12-15T00:57:45Z",
            "content": format!("The following is a <SYSTEM_MESSAGE> not actually sent by the user. It is provided by the system as important information to pay attention to.\n\n<SYSTEM_MESSAGE>\n[Message] timestamp=2026-12-15T00:57:44Z sender={sender} priority=MESSAGE_PRIORITY_HIGH content={content}\n</SYSTEM_MESSAGE>")})
    }

    #[test]
    fn an_agy_command_runs_from_its_running_step_until_its_message() {
        assert_eq!(
            agy_marks(&agy_started(
                "RUNNING",
                "bash scripts/verify-web.sh site test"
            )),
            [started(AGY_TASK)]
        );
        // A finished step that quotes the words (a command that printed a
        // transcript) starts nothing.
        assert!(agy_marks(&agy_started("DONE", "bash x")).is_empty());
        for content in [
            format!(
                "Task id \"{AGY_TASK}\" finished with result:\nDuration: 47s\nCommand exited with code 2."
            ),
            format!(
                "Task id \"{AGY_TASK}\" was canceled with result:\nTool execution was canceled"
            ),
        ] {
            assert_eq!(
                agy_marks(&agy_sent(AGY_TASK, &content)),
                [WakeMark::Ended {
                    id: AGY_TASK.into()
                }]
            );
        }
        // A command past its call's time goes on running.
        assert!(
            agy_marks(&agy_sent(
                AGY_TASK,
                "Background command is still running after 600s: rsync -a ./web/dist/ mini:x/"
            ))
            .is_empty()
        );
        // The same words injected by a hook are no message of a task.
        let mut injected = agy_sent(AGY_TASK, "Task id \"x\" finished with result:");
        injected["source"] = json!("SYSTEM_SDK");
        assert!(agy_marks(&injected).is_empty());
    }

    #[test]
    fn an_agy_timer_runs_until_its_prompt_or_its_due_time() {
        let at = crate::parse_rfc3339_unix_ms("2026-12-15T00:51:38Z").unwrap();
        assert_eq!(
            agy_marks(&agy_started(
                "RUNNING",
                "Timer: 6m, Prompt: Check if origin/m157 moved"
            )),
            [WakeMark::Started {
                id: AGY_TASK.into(),
                expires_at_unix_ms: Some(at + 6 * 60_000),
                subagent: false,
            }]
        );
        assert_eq!(agy_duration_ms("10s"), Some(10_000));
        assert_eq!(agy_duration_ms("1h30m"), Some(90 * 60_000));
        // A timer whose time cannot be read is not proven alive.
        assert!(agy_marks(&agy_started("RUNNING", "Timer: soon, Prompt: x")).is_empty());
        // A timer ends with its own prompt, sent as its message.
        assert_eq!(
            agy_marks(&agy_sent(AGY_TASK, "Check if origin/m157 moved")),
            [WakeMark::Ended {
                id: AGY_TASK.into()
            }]
        );
    }

    #[test]
    fn an_agy_process_begins_at_the_conversation_and_at_its_restart_notice() {
        let first = json!({"step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT",
            "status": "DONE", "content": "<USER_REQUEST>\nhi\n</USER_REQUEST>"});
        assert_eq!(agy_marks(&first), [WakeMark::Boot]);
        let mut later = first.clone();
        later["step_index"] = json!(73);
        assert!(agy_marks(&later).is_empty());
        assert_eq!(
            agy_marks(&agy_sent(
                "system",
                "[Notice] All your subagents and background tasks have been stopped due to server restart. If you want a subagent to continue working, it needs to be revived by sending it a new message."
            )),
            [WakeMark::Boot]
        );
        // agy's other notices begin nothing and end nothing.
        assert!(
            agy_marks(&agy_sent(
                "system",
                "Subagent 7956974a-cd2e-41c0-bd3b-4c12822badd5 has gone idle."
            ))
            .is_empty()
        );
    }

    #[test]
    fn only_a_session_start_hook_of_a_new_process_is_a_boundary() {
        let hook = |name: &str| json!({"type": "attachment", "attachment": {"type": "hook_success", "hookName": name}});
        assert_eq!(marks(hook("SessionStart:startup")), [WakeMark::Boot]);
        assert_eq!(marks(hook("SessionStart:resume")), [WakeMark::Boot]);
        assert!(marks(hook("SessionStart:clear")).is_empty());
        assert!(marks(hook("SessionStart:compact")).is_empty());
        assert!(marks(hook("PreToolUse:Bash")).is_empty());
    }
}
