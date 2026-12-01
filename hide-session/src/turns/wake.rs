//! Background work a Claude Code session started and that will wake the agent
//! again when it ends (PRD agent-blocked-state B18, D-26).
//!
//! Only a record the agent's own process wrote proves a device: the start
//! text its tool returned, the `task-notification` that ends it, a `TaskStop`
//! call whose result says it stopped the task, and the `SessionStart` hook
//! record that marks a new process (a device never outlives the process that
//! started it). Anything the records do not show is not a device.
//!
//! A record too large to keep is read by structure, never by its words: which
//! record kind it is, which tool a call names and which call a result answers
//! (`conversation_cursor::LargeRecord`). The calls to tools that can start
//! work are marked here, so the result of one that cannot be read is known to
//! be one that may have started a device.

use serde_json::Value;

use super::{NATIVE_ID_LIMIT_BYTES, StopOutcome, TurnMark, WakeMark, native::TOOL_MARK_LIMIT};
use crate::SkipReason;
use crate::claude_attachment::Attachment;

const BACKGROUND_STARTED: &str = "Command running in background with ID: ";
const TIMED_OUT: &str = "Command did not complete within its ";
const MOVED_TO_BACKGROUND: &str = "was moved to the background (ID: ";
const MONITOR_STARTED: &str = "Monitor started (task ";
const AGENT_LAUNCHED: &str = "Async agent launched successfully";
const NOTIFICATION: &str = "<task-notification>";
const TASK_STOP: &str = "TaskStop";

/// Whether a call to the tool `name` may return the start of background work:
/// a shell command that runs on or moves to the background, a monitor, a
/// launched agent (`Task` is the name an older Claude Code gave `Agent`). The
/// result of any other tool is not read for a start by a record too large to
/// keep; a record that is kept is read for a start whatever tool wrote it.
pub(crate) fn starts_work(name: &str) -> bool {
    matches!(name, "Bash" | "Monitor" | "Agent" | "Task")
}

/// Whether a call to the tool `name` asks to stop a task.
pub(crate) fn stops_work(name: &str) -> bool {
    name == TASK_STOP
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
    /// A tool's result, whose text may start a task.
    User,
    /// A call to a tool that may start a task, or a `TaskStop`.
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
    /// A shell command, run there at once or moved there after it timed out.
    Command(&'a str),
    /// A monitor, with the text after its id, which may say when it expires.
    Monitor {
        id: &'a str,
        rest: &'a str,
    },
    Subagent(&'a str),
}

/// What `text`, a tool result's text, says its call started in the
/// background: the one reading of a start, which the wait and the thread's
/// start mark both take.
pub(crate) fn task_start(text: &str) -> Option<TaskStart<'_>> {
    let timed_out = opening(text, TIMED_OUT).and_then(|rest| after(rest, MOVED_TO_BACKGROUND));
    if let Some(id) = opening(text, BACKGROUND_STARTED)
        .or(timed_out)
        .and_then(token)
    {
        return Some(TaskStart::Command(id));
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
        let failed = block.get("is_error").and_then(Value::as_bool) == Some(true);
        // A call id too long to keep names no stop this tracker holds.
        if let Some(call) = block
            .get("tool_use_id")
            .and_then(Value::as_str)
            .and_then(id_of)
        {
            let outcome = if failed {
                StopOutcome::Failed
            } else {
                StopOutcome::Succeeded
            };
            push(marks, Some(WakeMark::Answered { call, outcome }));
        }
        if failed {
            continue;
        }
        let texts: Vec<&str> = match block.get("content") {
            Some(Value::String(text)) => vec![text],
            Some(Value::Array(parts)) => parts
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect(),
            _ => continue,
        };
        for text in texts {
            let Some(start) = task_start(text) else {
                continue;
            };
            let (id, subagent, rest) = match start {
                TaskStart::Command(id) => (id, false, None),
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

/// A call to a tool that can start work, and a `TaskStop` call. A `TaskStop`
/// stops nothing by itself: the result of the call says whether the task
/// stopped (a refusal, or no result yet, leaves it running). A call whose id
/// cannot be kept cannot be paired with its result, so what it says is lost.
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
        let call = || block.get("id").and_then(Value::as_str).and_then(id_of);
        if starts_work(name) {
            push(marks, call().map(|call| WakeMark::Call { call }));
        } else if stops_work(name)
            && let Some(task) = block.pointer("/input/task_id").and_then(Value::as_str)
        {
            push(
                marks,
                call()
                    .zip(id_of(task))
                    .map(|(call, id)| WakeMark::Stop { call, id }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Every mark the record carries.
    fn all_marks(item: &Value) -> Vec<WakeMark> {
        match claude(item).unwrap() {
            Some(TurnMark::Wake(marks)) => marks,
            None => Vec::new(),
            other => panic!("{other:?}"),
        }
    }

    /// The marks about devices, without the answer every tool result gives.
    fn marks(item: Value) -> Vec<WakeMark> {
        all_marks(&item)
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

    fn stop(call: Value, task: Value) -> Value {
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": call,
            "name": "TaskStop", "input": {"task_id": task}}]}})
    }

    #[test]
    fn a_task_stop_names_its_call_and_ends_nothing_until_answered() {
        assert_eq!(
            marks(stop(json!("toolu_1"), json!("bz0nfp0pu"))),
            [WakeMark::Stop {
                call: "toolu_1".into(),
                id: "bz0nfp0pu".into()
            }]
        );
        // A call that names no task stops nothing, and one whose ids cannot be
        // kept cannot be paired with its result, so what it says is lost.
        assert!(
            marks(
                json!({"type": "assistant", "message": {"content": [{"type": "tool_use",
            "id": "toolu_1", "name": "TaskStop", "input": {}}]}})
            )
            .is_empty()
        );
        assert_eq!(
            marks(stop(json!(null), json!("bz0nfp0pu"))),
            [WakeMark::Lost]
        );
        assert_eq!(
            marks(stop(
                json!("toolu_1"),
                json!("x".repeat(NATIVE_ID_LIMIT_BYTES + 1))
            )),
            [WakeMark::Lost]
        );
    }

    fn call(name: &str, id: Value) -> Value {
        json!({"type": "assistant", "message": {"content": [
            {"type": "text", "text": "running it"},
            {"type": "tool_use", "id": id, "name": name, "input": {}}]}})
    }

    #[test]
    fn a_call_to_a_tool_that_can_start_work_names_its_call() {
        for name in ["Bash", "Monitor", "Agent", "Task"] {
            assert_eq!(
                marks(call(name, json!("toolu_1"))),
                [WakeMark::Call {
                    call: "toolu_1".into()
                }],
                "{name}"
            );
        }
        // Any other tool's result is not read for a start, a stop that names
        // no task stops nothing, and a call whose id cannot be kept cannot be
        // paired with its result.
        assert!(marks(call("Read", json!("toolu_1"))).is_empty());
        assert!(marks(call("mcp__x__screenshot", json!("toolu_1"))).is_empty());
        assert_eq!(marks(call("Bash", json!(null))), [WakeMark::Lost]);
        assert_eq!(marks(call("Bash", json!(""))), [WakeMark::Lost]);
        assert_eq!(
            marks(call("Bash", json!("x".repeat(NATIVE_ID_LIMIT_BYTES + 1)))),
            [WakeMark::Lost]
        );
    }

    #[test]
    fn a_tool_result_answers_its_call_as_stopped_or_refused() {
        let answer = |is_error: bool| {
            let mut block =
                json!({"type": "tool_result", "tool_use_id": "toolu_1", "content": "x"});
            if is_error {
                block["is_error"] = json!(true);
            }
            json!({"type": "user", "message": {"content": [block]}})
        };
        assert_eq!(
            all_marks(&answer(false)),
            [WakeMark::Answered {
                call: "toolu_1".into(),
                outcome: StopOutcome::Succeeded
            }]
        );
        assert_eq!(
            all_marks(&answer(true)),
            [WakeMark::Answered {
                call: "toolu_1".into(),
                outcome: StopOutcome::Failed
            }]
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
