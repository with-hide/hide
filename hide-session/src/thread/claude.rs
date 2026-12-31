//! Claude Code's transcript records: one `user` or `assistant` record per
//! message block, a tool's result in the next `user` record with the call's
//! id. Tool titles and kinds follow claude-agent-acp's reporters (D-04).

use agent_client_protocol_schema::v1::{PlanEntryStatus, ToolKind};
use hide_agent_adapter::HookDialect;
use hide_shell::{Syntax, shell_line};
use serde_json::Value;

use super::Lines;
use super::build::{
    AnswerKey, BackgroundEnd, BackgroundKind, BackgroundResult, BackgroundStart, Call, FileDiff,
    Origin, Outcome, Part, Step, Thread, TurnCut,
};
use crate::claude_attachment::Attachment;
use crate::turns::refusal::Refusal;
use crate::turns::wake::{
    TaskEnd, TaskStart, TaskStatus, followed, start_unknown, task_ends, task_start, task_stopped,
    usage_number,
};

pub(super) const LINES: Lines = Lines {
    header: None,
    record: |record_, _, thread| record(record_, thread),
    may_start_page: |_| true,
};

fn record(record: &Value, thread: &mut Thread) {
    let role = match record["type"].as_str() {
        Some(role @ ("user" | "assistant")) => role,
        Some("system") if record["subtype"] == "informational" => {
            thread.skip("program_notice");
            return;
        }
        // What Claude Code hands the agent between two calls while it works:
        // a background task's end among them. A subagent's records are its
        // own thread's.
        // It hands over what the operator typed meanwhile the same way.
        Some("attachment") if record["isSidechain"] != true => {
            match Attachment::of(record) {
                Some(Attachment::QueuedCommand { prompt: Some(text) }) => {
                    background_ends(text, thread);
                }
                Some(Attachment::QueuedWords {
                    words: Value::String(text),
                }) => thread.user(
                    record["uuid"].as_str(),
                    Origin::Operator,
                    [Part::Text(text)],
                ),
                Some(Attachment::QueuedWords {
                    words: Value::Array(blocks),
                }) => user_blocks(record, blocks, thread),
                _ => {}
            }
            return;
        }
        // Summaries, snapshots, hook attachments and the like are not
        // conversation.
        _ => return,
    };
    // A subagent's records in its parent's file belong to the subagent's
    // own thread.
    if record["isSidechain"] == true {
        thread.skip("sidechain");
        return;
    }
    // The summary Claude Code writes when it compacts is where it compacted;
    // its words are the agent's own and stay out.
    if crate::claude_compact_summary(record) {
        thread.compacted();
        return;
    }
    let message = &record["message"];
    // Each reply names the model that wrote it and the effort it ran at.
    // A synthetic assistant record was written by the program itself.
    if role == "assistant" {
        // A turn the provider refused: Claude Code writes the line it shows
        // as a synthetic reply marked `isApiErrorMessage`, with its kind in
        // `error` (`rate_limit` for a usage limit, as `StopFailure` names
        // it); the line is the turn's end, not the agent's words.
        if let Some(refusal) = Refusal::of_claude_record(record) {
            let at = thread.at_ms().unwrap_or_default().to_string();
            let record = record["uuid"].as_str().unwrap_or(&at);
            thread.turn_cut(TurnCut::from(&refusal), record);
            return;
        }
        if message["model"] == "<synthetic>" {
            thread.skip("program_notice");
            return;
        }
        match message["model"].as_str() {
            Some(model) => thread.named_model(model),
            None => thread.model_unnamed(),
        }
        match record["effort"].as_str() {
            Some(effort) => thread.named_effort(effort),
            None => thread.effort_unnamed(),
        }
    }
    let cwd = record["cwd"].as_str().unwrap_or_default();
    match (role, &message["content"]) {
        ("user", Value::String(text)) if image_note(text) => thread.skip("claude_image_note"),
        ("user", Value::String(text)) => {
            // A background task's end that woke a resting agent; the
            // notification itself is never the operator's words.
            background_ends(text, thread);
            thread.user(record["uuid"].as_str(), origin(record), [Part::Text(text)]);
        }
        ("user", Value::Array(blocks)) => user_blocks(record, blocks, thread),
        ("assistant", Value::Array(blocks)) => {
            let id = message["id"].as_str().or(record["uuid"].as_str());
            for block in blocks {
                assistant_block(id, block, cwd, thread);
            }
        }
        _ => thread.unreadable("claude_record_shape"),
    }
}

/// Where each background task `text`'s `<task-notification>`s name ended,
/// read by the same reading the wait takes (`turns::wake::task_ends`), at the
/// record that hands it to the agent: the user record that wakes a resting
/// agent, or the queued command a working one takes between two calls, each
/// right above the words that follow. The queue's own `enqueue` record, which
/// may stand between two calls of a run, draws nothing. Only a text that is
/// a notification counts, one that opens with it, as every one Claude Code
/// writes does: words that quote one draw no end.
fn background_ends(text: &str, thread: &mut Thread) {
    if !text.trim_start().starts_with("<task-notification>") {
        return;
    }
    for end in task_ends(text) {
        match background_end(&end) {
            Some(end) => thread.background_end(end),
            None => thread.skip("claude_background_end_unknown"),
        }
    }
}

/// A task's end as the thread's line states it, from its notification's
/// tags and the one line Claude Code writes about it (`summary`):
/// `Background command "<description>" completed (exit code 0)`, `…failed
/// with exit code 1`, `Agent "<description>" finished`, `Monitor
/// "<description>" stream ended`, `…script failed (exit 1)`. A summary that
/// names none of these kinds leaves the kind out, how it ended being its
/// status's, for the screen to take from where the work started; `Agent
/// "<description>" is waiting on its own background work`, which Claude Code
/// writes with a completed status while the subagent has not ended, draws
/// nothing.
fn background_end(end: &TaskEnd<'_>) -> Option<BackgroundEnd> {
    let summary = end.summary?;
    let opening = summary.split('"').next().unwrap_or(summary).trim_start();
    let kind = if opening.starts_with("Agent") {
        Some(BackgroundKind::Subagent)
    } else if opening.starts_with("Monitor") {
        Some(BackgroundKind::Monitor)
    } else if [
        "Background command",
        "Background shell command",
        "Shell command",
    ]
    .iter()
    .any(|word| opening.starts_with(word))
    {
        Some(BackgroundKind::Command)
    } else {
        // A summary that names no kind, such as `Task "<description>" was
        // stopped by the user`, which the operator's stop from `/tasks`
        // writes: the status says how it ended and the screen takes the kind
        // from where the work started, drawing nothing without it.
        None
    };
    let result = match end.status {
        TaskStatus::Completed => BackgroundResult::Ended,
        TaskStatus::Failed => BackgroundResult::Failed,
        TaskStatus::Stopped => BackgroundResult::Stopped,
    };
    // The description is what the quotes hold, quotes inside it kept; the
    // exit code is said after it.
    let (description, after) = match (summary.find('"'), summary.rfind('"')) {
        (Some(open), Some(close)) if close > open => {
            (Some(&summary[open + 1..close]), &summary[close + 1..])
        }
        _ => (None, summary),
    };
    if kind == Some(BackgroundKind::Subagent) && after.trim_start().starts_with("is waiting") {
        return None;
    }
    let mut line = BackgroundEnd::new(end.id, kind, result);
    line.description = description.map(unescape);
    line.exit_code = exit_code(after);
    line.call = end.call.filter(|call| !call.is_empty()).map(str::to_owned);
    if let Some(usage) = end.usage {
        line.duration_ms = usage_number(usage, "duration_ms");
        line.tool_uses = usage_number(usage, "tool_uses");
    }
    line.output = end.result.map(|text| unescape(text.trim()));
    Some(line)
}

/// The exit code a summary names after its description: `(exit code 0)`,
/// `with exit code 255`, `(exit 1)`.
fn exit_code(text: &str) -> Option<i64> {
    let at = text
        .find("exit code ")
        .map(|at| at + "exit code ".len())
        .or_else(|| text.find("(exit ").map(|at| at + "(exit ".len()))?;
    let digits = &text[at..];
    let end = digits
        .char_indices()
        .find(|&(index, c)| !(c.is_ascii_digit() || (index == 0 && c == '-')))
        .map_or(digits.len(), |(index, _)| index);
    digits[..end].parse().ok()
}

/// Text Claude Code wrote inside a notification's tags, where it escapes
/// `&`, `<`, `>` and quotes.
fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Provider metadata that proves a message is not the operator's words.
fn origin(record: &Value) -> Origin {
    if crate::claude_record_injected(record) {
        Origin::Injected
    } else {
        Origin::Operator
    }
}

fn user_blocks(record: &Value, blocks: &[Value], thread: &mut Thread) {
    let id = record["uuid"].as_str();
    let mut parts = Vec::new();
    for block in blocks {
        match block["type"].as_str() {
            Some("text") => {
                let text = block["text"].as_str().unwrap_or_default();
                if image_note(text) {
                    thread.skip("claude_image_note");
                } else {
                    parts.push(Part::Text(text));
                }
            }
            Some("image") => parts.extend(image(block)),
            Some("tool_result") => result(record, block, thread),
            _ => thread.skip("claude_block_unknown"),
        }
    }
    if !parts.is_empty() {
        thread.user(id, origin(record), parts);
    }
}

/// The note Claude Code writes beside an image it scaled down for the model,
/// `[Image: original 2880x1800, displayed at 2000x1250. Multiply coordinates
/// by 1.44 to map to original image.]`: words for the model, not the
/// conversation, so no reader of the thread shows it (PRD desk-2-ui B12).
/// The image itself is a block of its own record, read as an image. If
/// Claude Code words the note differently, it shows again; this is the one
/// place that knows it.
fn image_note(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.next().is_some_and(note_line) && lines.all(note_line)
}

fn note_line(line: &str) -> bool {
    line.starts_with("[Image: original ") && line.ends_with(']') && line.contains(", displayed at ")
}

fn image(block: &Value) -> Option<Part<'_>> {
    let source = &block["source"];
    Some(Part::Image {
        data: source["data"].as_str()?,
        mime: source["media_type"].as_str()?,
    })
}

fn assistant_block(id: Option<&str>, block: &Value, cwd: &str, thread: &mut Thread) {
    match block["type"].as_str() {
        Some("text") => thread.agent(id, Part::Text(block["text"].as_str().unwrap_or_default())),
        Some("thinking") => thread.thought(id, block["thinking"].as_str().unwrap_or_default()),
        Some("redacted_thinking") => {}
        Some("tool_use") => tool_use(block, cwd, thread),
        _ => thread.skip("claude_block_unknown"),
    }
}

fn tool_use(block: &Value, cwd: &str, thread: &mut Thread) {
    let (Some(id), Some(name)) = (block["id"].as_str(), block["name"].as_str()) else {
        thread.unreadable("claude_tool_shape");
        return;
    };
    let input = &block["input"];
    let text = |key: &str| input[key].as_str().unwrap_or_default();
    // What a shell command lets go of with `&` is named by no result either.
    let shell = match name {
        "Bash" => Some(Syntax::Posix),
        "PowerShell" => Some(Syntax::PowerShell),
        _ => None,
    };
    if !followed(name) || shell.is_some_and(|shell| shell_line(text("command"), shell).background) {
        thread.skip(super::BACKGROUND_START_UNKNOWN);
    }
    let call = match name {
        // The to-do list is the plan, not a call (B5).
        "TodoWrite" => {
            thread.plan(todos(input));
            return;
        }
        // The record's own folder is where its shell stood when it ran the command.
        "Bash" | "PowerShell" => Call::new(id, name, ToolKind::Execute)
            .title(text("command"))
            .shell(HookDialect::ClaudeCode)
            .cwd(cwd),
        "Read" => {
            let path = text("file_path");
            Call::new(id, name, ToolKind::Read)
                .title(format!("Read {}", shown(path, cwd)))
                .path(path)
        }
        "Write" => {
            let path = text("file_path");
            Call::new(id, name, ToolKind::Edit)
                .title(format!("Write {}", shown(path, cwd)))
                .path(path)
                .diff(FileDiff {
                    path: path.to_owned(),
                    before: None,
                    after: text("content").to_owned(),
                })
        }
        "Edit" => {
            let path = text("file_path");
            Call::new(id, name, ToolKind::Edit)
                .title(format!("Edit {}", shown(path, cwd)))
                .path(path)
                .diff(FileDiff {
                    path: path.to_owned(),
                    before: Some(text("old_string").to_owned()),
                    after: text("new_string").to_owned(),
                })
        }
        "Glob" | "Grep" => Call::new(id, name, ToolKind::Search)
            .title(format!("{name} {}", text("pattern")).trim_end().to_owned()),
        "WebFetch" => Call::new(id, name, ToolKind::Fetch).title(format!("Fetch {}", text("url"))),
        "WebSearch" => {
            Call::new(id, name, ToolKind::Fetch).title(format!("Search \"{}\"", text("query")))
        }
        "Task" | "Agent" => {
            let description = text("description");
            Call::new(id, name, ToolKind::Think).title(if description.is_empty() {
                name
            } else {
                description
            })
        }
        // Leaving plan mode waits on the operator's plan approval, which a
        // phone answers with the plan's choices, not a permission's.
        "ExitPlanMode" => Call::new(id, name, ToolKind::SwitchMode),
        _ => Call::new(id, name, ToolKind::Other),
    };
    thread.call(call.input(input));
}

fn todos(input: &Value) -> Vec<Step> {
    input["todos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|todo| {
            let status = match todo["status"].as_str() {
                Some("in_progress") => PlanEntryStatus::InProgress,
                Some("completed") => PlanEntryStatus::Completed,
                _ => PlanEntryStatus::Pending,
            };
            let active = todo["activeForm"].as_str();
            let text = match active {
                Some(active) if status == PlanEntryStatus::InProgress => active,
                _ => todo["content"].as_str().unwrap_or_default(),
            };
            Step {
                text: text.to_owned(),
                status,
            }
        })
        .collect()
}

fn result(record: &Value, block: &Value, thread: &mut Thread) {
    let Some(id) = block["tool_use_id"].as_str() else {
        thread.unreadable("claude_tool_shape");
        return;
    };
    let structured = &record["toolUseResult"];
    // The to-do list's answer belongs to the plan, which drew no call.
    if structured.get("newTodos").is_some() {
        return;
    }
    let failed = block["is_error"] == true;
    let mut outcome = Outcome {
        failed,
        // An `AskUserQuestion` answer, each by the words of its question.
        answers: structured["answers"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(question, answer)| {
                Some((
                    AnswerKey::Text(question.clone()),
                    crate::turns::native::answer_text(answer)?,
                ))
            })
            .collect(),
        ..Outcome::default()
    };
    let mut texts = Vec::new();
    match &block["content"] {
        Value::String(text) => texts.push(text.as_str()),
        Value::Array(parts) => {
            for part in parts {
                match part["type"].as_str() {
                    Some("text") => texts.push(part["text"].as_str().unwrap_or_default()),
                    Some("image") => outcome.images.extend(image(part)),
                    _ => thread.skip("claude_block_unknown"),
                }
            }
        }
        _ => {}
    }
    // A file change shows its diff; its result text only confirms it, so
    // only a failure's text is kept. A write over an existing file gains
    // the text it replaced.
    let change = matches!(structured["type"].as_str(), Some("create" | "update"))
        || structured.get("structuredPatch").is_some();
    if !change || failed {
        outcome.output = Some(texts.join("\n"));
    }
    if structured["type"] == "update"
        && let (Some(path), Some(before), Some(after)) = (
            structured["filePath"].as_str(),
            structured["originalFile"].as_str(),
            structured["content"].as_str(),
        )
    {
        outcome.diffs.push(FileDiff {
            path: path.to_owned(),
            before: Some(before.to_owned()),
            after: after.to_owned(),
        });
    }
    thread.result(id, outcome);
    // A call that moved work to the background says so in its result, read
    // as the wait reads it: where it started, for an end that does not say
    // what it was.
    if start_unknown(record) {
        thread.skip(super::BACKGROUND_START_UNKNOWN);
    }
    if let Some(start) = task_start(record, block) {
        let (task, kind) = match start {
            TaskStart::Command(task) => (task, Some(BackgroundKind::Command)),
            TaskStart::McpCall(task) => (task, None),
            TaskStart::Monitor { id, .. } => (id, Some(BackgroundKind::Monitor)),
            TaskStart::Subagent(task) => (task, Some(BackgroundKind::Subagent)),
        };
        let mut start = BackgroundStart::new(task);
        start.kind = kind;
        start.call = Some(id.to_owned());
        thread.background_started(start);
    }
    // A call that stopped such work says so in its result, where the work
    // ended. A subagent's stop may be notified of as well, which is the same
    // end told again.
    if let Some(stopped) = task_stopped(record, block) {
        let kind = stopped.subagent.then_some(BackgroundKind::Subagent);
        let mut end = BackgroundEnd::new(stopped.id, kind, BackgroundResult::Stopped);
        end.description = stopped.command.map(str::to_owned);
        thread.background_end(end);
    }
}

/// A path as a title shows it: relative to the session's checkout when it
/// lies inside it.
fn shown<'a>(path: &'a str, cwd: &str) -> &'a str {
    if cwd.is_empty() {
        return path;
    }
    path.strip_prefix(cwd)
        .and_then(|rest| rest.strip_prefix(['/', '\\']))
        .unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_client_protocol_schema::v1::SessionUpdate;
    use serde_json::json;

    fn read(records: &[Value]) -> Vec<Value> {
        let mut thread = Thread::new(true);
        for record_ in records {
            record(record_, &mut thread);
        }
        let (updates, _) = thread.into_parts();
        updates
            .iter()
            .map(|update: &SessionUpdate| serde_json::to_value(update).unwrap())
            .collect()
    }

    /// Claude Code 2.1.332's `AskUserQuestion` call and the record of its
    /// answer, as a session file holds them.
    #[test]
    fn an_ask_user_question_call_carries_its_questions_and_its_result_their_answers() {
        let updates = read(&[
            json!({"type":"assistant","uuid":"a1","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"AskUserQuestion","input":{"questions":[
                {"question":"Which folder?","header":"Folder","multiSelect":false,"options":[{"label":"New (Recommended)","description":"d"},{"label":"Old","description":"e"}]},
                {"question":"Deploy?","header":"Deploy","multiSelect":false,"options":[{"label":"Yes","description":"y"},{"label":"No","description":"n"}]}]}}]}}),
            json!({"type":"user","uuid":"u1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"The user answered: \"Which folder?\"=\"Old\"."}]},
                "toolUseResult":{"questions":[],"answers":{"Which folder?":"Old"}}}),
        ]);
        assert_eq!(
            updates[0]["_meta"]["hide"]["question"],
            json!([{"text":"Which folder?","choices":["New (Recommended)","Old"]},{"text":"Deploy?","choices":["Yes","No"]}])
        );
        assert_eq!(updates[1]["_meta"]["hide"]["answers"], json!(["Old", null]));
    }

    #[test]
    fn a_refused_question_carries_no_answers_and_another_call_no_question() {
        let updates = read(&[
            json!({"type":"assistant","uuid":"a1","message":{"id":"m1","content":[
                {"type":"tool_use","id":"t1","name":"AskUserQuestion","input":{"questions":[{"question":"Go?","options":[{"label":"Yes"}]}]}},
                {"type":"tool_use","id":"t2","name":"Bash","input":{"command":"ls"}}]}}),
            json!({"type":"user","uuid":"u1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"rejected"}]},
                "toolUseResult":"User rejected tool use"}),
        ]);
        assert!(updates[1]["_meta"]["hide"].get("question").is_none());
        assert_eq!(updates[2]["status"], json!("failed"));
        assert!(updates[2]["_meta"]["hide"].get("answers").is_none());
    }

    fn notification(status: &str, summary: &str) -> Value {
        json!({"type": "user", "origin": {"kind": "task-notification"}, "message": {"role": "user",
            "content": format!("<task-notification>\n<task-id>b1</task-id>\n<tool-use-id>toolu_1</tool-use-id>\n<status>{status}</status>\n<summary>{summary}</summary>\n</task-notification>")}})
    }

    fn end_of(record: Value) -> Option<Value> {
        read(&[record])
            .into_iter()
            .find_map(|update| update["_meta"]["hide"].get("background_end").cloned())
    }

    /// A call that may leave work no record of its own follows is counted, so
    /// a page that names no work running does not pass for proof of none; a
    /// call whose result says what it started is not.
    #[test]
    fn a_call_whose_later_work_the_records_do_not_follow_is_counted() {
        for (name, command, counted) in [
            ("ScheduleWakeup", "", 1),
            ("Agent", "", 0),
            ("Bash", "make 2>&1 && ls", 0),
            ("Bash", "nohup make > log 2>&1 &", 1),
            ("PowerShell", "& make; ls", 0),
            ("PowerShell", "make &", 1),
            ("PowerShell", "Start-Process make", 1),
        ] {
            let mut thread = Thread::new(true);
            let call = json!({"type": "assistant", "message": {"role": "assistant", "id": "m1",
                "model": "claude-opus-5-5", "content": [
                    {"type": "tool_use", "id": "toolu_1", "name": name,
                    "input": {"command": command}}]}});
            record(&call, &mut thread);
            let skipped = thread.into_parts().1;
            let count = skipped.get("background_start_unknown").copied();
            assert_eq!(count.unwrap_or(0), counted, "{name} {command}");
        }
    }

    /// A teammate the agent spawned runs on, and no record says when it ends: it
    /// is counted, never drawn as running for good.
    #[test]
    fn a_spawned_teammate_is_counted_and_never_marked_as_running() {
        let spawned = json!({"type": "user", "toolUseResult": {"status": "teammate_spawned",
            "teammate_id": "t1"}, "message": {"role": "user", "content": [{"type": "tool_result",
            "tool_use_id": "toolu_1", "content": [{"type": "text",
            "text": "Spawned successfully.\nThe agent is now running and will receive instructions via mailbox."}]}]}});
        let mut thread = Thread::new(true);
        record(&spawned, &mut thread);
        let (updates, skipped) = thread.into_parts();
        assert_eq!(skipped.get("background_start_unknown"), Some(&1));
        let drawn = serde_json::to_string(&updates).unwrap();
        assert!(!drawn.contains("background_start"), "{drawn}");
    }

    /// A command moved to the background so that a message could reach the
    /// agent runs on: its start is marked, by its call.
    #[test]
    fn a_command_moved_aside_for_a_message_is_marked_as_running() {
        let moved = json!({"type": "user", "toolUseResult": {"stdout": "", "stderr": "",
            "backgroundTaskId": "b7", "backgroundedToDeliverMessage": true},
            "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_1",
            "content": "Command was moved to the background (ID: b7) so that a message that arrived while it was running can reach you; it was not interrupted."}]}});
        let updates = read(&[moved]);
        let start = updates
            .iter()
            .find(|update| update["toolCallId"] == "bg:b7")
            .expect("its start");
        assert_eq!(
            start["_meta"]["hide"]["background_start"],
            json!({"kind": "command", "call": "toolu_1"})
        );
    }

    /// Each way Claude Code words an end, as its records on this Mac hold
    /// them: the description in its quotes, an exit code after it, an
    /// escaped `&` read back as the character.
    #[test]
    fn each_summary_claude_code_writes_names_its_kind_description_and_exit_code() {
        for (status, summary, kind, result, description, exit) in [
            (
                "completed",
                r#"Background command "a &amp;&amp; b" completed (exit code 0)"#,
                "command",
                "ended",
                Some("a && b"),
                Some(0),
            ),
            (
                "completed",
                r#"Background command "rg x" completed (exit code 1: No matches found)"#,
                "command",
                "ended",
                Some("rg x"),
                Some(1),
            ),
            (
                "failed",
                r#"Background command "Wait for the build" failed with exit code 144"#,
                "command",
                "failed",
                Some("Wait for the build"),
                Some(144),
            ),
            (
                "killed",
                r#"Background command "say "hi"" was stopped"#,
                "command",
                "stopped",
                Some(r#"say "hi""#),
                None,
            ),
            (
                "failed",
                r#"Monitor "watch CI" script failed (exit 2)"#,
                "monitor",
                "failed",
                Some("watch CI"),
                Some(2),
            ),
            (
                "stopped",
                r#"Agent "Review" was stopped by Claude"#,
                "subagent",
                "stopped",
                Some("Review"),
                None,
            ),
            (
                "stopped",
                "Background shell command didn't finish before the previous session ended",
                "command",
                "stopped",
                None,
                None,
            ),
        ] {
            let end = end_of(notification(status, summary)).unwrap_or_else(|| panic!("{summary}"));
            assert_eq!(end["kind"], json!(kind), "{summary}");
            assert_eq!(end["result"], json!(result), "{summary}");
            assert_eq!(
                end.get("description"),
                description.map(|text| json!(text)).as_ref(),
                "{summary}"
            );
            assert_eq!(
                end.get("exit_code"),
                exit.map(|code| json!(code)).as_ref(),
                "{summary}"
            );
            assert_eq!(end["call"], json!("toolu_1"));
        }
    }

    /// A monitor's event of a watch that goes on, the queue's own record and
    /// a subagent still waiting on its own work draw no line; a summary that
    /// names no kind, such as the operator's stop from `/tasks`, leaves the
    /// kind out and says how it ended by its status.
    #[test]
    fn an_event_that_ends_nothing_draws_no_line_and_one_that_names_no_kind_leaves_it_out() {
        let running = json!({"type": "user", "message": {"role": "user", "content":
            "<task-notification>\n<task-id>b1</task-id>\n<summary>Monitor \"m\" event</summary>\n<event>line</event>\n</task-notification>"}});
        assert!(end_of(running).is_none());
        let queued = json!({"type": "queue-operation", "operation": "enqueue", "content":
            "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n<summary>Background command \"x\" completed (exit code 0)</summary>\n</task-notification>"});
        assert!(end_of(queued).is_none());
        let waiting = notification(
            "completed",
            r#"Agent "Review" is waiting on its own background work"#,
        );
        assert!(end_of(waiting.clone()).is_none());
        let mut thread = Thread::new(true);
        record(&waiting, &mut thread);
        assert_eq!(
            thread.into_parts().1.get("claude_background_end_unknown"),
            Some(&1)
        );
        let stopped = end_of(notification(
            "killed",
            r#"Task "Manual stop target" was stopped by the user"#,
        ))
        .unwrap();
        assert_eq!(
            stopped,
            json!({"result": "stopped", "description": "Manual stop target", "call": "toolu_1"})
        );
    }
}
