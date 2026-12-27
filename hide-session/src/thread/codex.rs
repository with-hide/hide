//! Codex rollouts. Messages and reasoning are `response_item` records in
//! every rollout; tools are written two ways, chosen per session by
//! `session_meta.history_mode` (`codex-rs/rollout/src/policy.rs`):
//!
//! - `paginated`: each finished tool is one `item_completed` event holding
//!   the command and its output, or the file changes with their diffs. The
//!   model's own calls (`exec` scripts in code mode) are also written, and
//!   are not drawn, since the items already show what they did.
//! - `legacy`, the default when the field is absent: the model's calls and
//!   their outputs (`function_call`, `custom_tool_call` and their
//!   `*_output` records, paired by `call_id`).
//!
//! Titles and kinds follow codex-acp (D-04).

use agent_client_protocol_schema::v1::{PlanEntryStatus, ToolKind};
use hide_agent_adapter::HookDialect;
use serde_json::Value;

use super::Lines;
use super::build::{
    AnswerKey, BackgroundEnd, BackgroundKind, BackgroundResult, Call, FileDiff, Origin, Outcome,
    Part, Question, Step, Thread, TurnCut,
};

pub(super) const LINES: Lines = Lines {
    header: Some(|record| record["type"] == "session_meta"),
    record: |record_, session, thread| record(record_, session.header, thread),
    may_start_page: |_| true,
};

fn record(record: &Value, header: &Value, thread: &mut Thread) {
    // Where Codex compacted; the history it kept is not drawn again.
    if crate::codex_compacted(record) {
        thread.compacted();
        return;
    }
    if matches!(
        record["method"].as_str(),
        Some("configWarning" | "deprecationNotice")
    ) {
        thread.skip("program_notice");
        return;
    }

    let payload = &record["payload"];
    let paginated = header["payload"]["history_mode"] == "paginated";
    let cwd = header["payload"]["cwd"].as_str().unwrap_or_default();
    match (record["type"].as_str(), payload["type"].as_str()) {
        // Each turn starts by naming the model and the effort it runs with.
        (Some("turn_context"), _) => {
            match payload["model"].as_str() {
                Some(model) => thread.named_model(model),
                None => thread.model_unnamed(),
            }
            // A turn with no effort set names none: the model's own.
            match payload["effort"].as_str() {
                Some(effort) => thread.named_effort(effort),
                None => thread.effort_unknown(),
            }
        }
        (Some("response_item"), Some("message")) => message(payload, thread),
        (Some("response_item"), Some("reasoning")) => reasoning(payload, thread),
        (Some("event_msg"), Some("item_completed")) => item(payload, paginated, cwd, thread),
        (Some("event_msg"), Some("warning" | "error" | "deprecation_notice")) => {
            thread.skip("program_notice");
        }
        (Some("event_msg"), Some(end @ ("task_complete" | "turn_aborted"))) => {
            if let Some(turn) = payload["turn_id"].as_str() {
                thread.turn_ended(turn);
            }
            turn_end(end, payload, thread);
        }
        (Some("response_item"), Some(kind)) if !paginated => legacy(kind, payload, cwd, thread),
        _ => {}
    }
}

/// Where Codex says a turn ended short (0.174.0): `turn_aborted` with
/// `reason` `interrupted` for the operator's stop, and a `task_complete`
/// that carries an `error` for a refused turn, a usage limit when its
/// `codex_error_info` says `usage_limit_exceeded`.
fn turn_end(end: &str, payload: &Value, thread: &mut Thread) {
    let cut = match end {
        "turn_aborted" if payload["reason"] == "interrupted" => TurnCut::Interrupted,
        "task_complete" if payload["error"].is_object() => {
            if payload["error"]["codex_error_info"] == "usage_limit_exceeded" {
                TurnCut::Limit
            } else {
                TurnCut::Error
            }
        }
        _ => return,
    };
    let at = thread.at_ms().unwrap_or_default().to_string();
    thread.turn_cut(cut, payload["turn_id"].as_str().unwrap_or(&at));
}

fn message(payload: &Value, thread: &mut Thread) {
    let id = payload["id"].as_str();
    let Some(content) = payload["content"].as_array() else {
        thread.unreadable("codex_message_shape");
        return;
    };
    match payload["role"].as_str() {
        Some("user") => {
            // The operator's answers to an async question come as a message
            // Codex writes for the model: they belong to the call that asked.
            if let Some(replies) = content
                .iter()
                .find_map(|part| part["text"].as_str())
                .and_then(crate::turns::native::async_reply_answers)
            {
                for (call, at, answer) in replies {
                    thread.answers(&call, &[(AnswerKey::Index(at), answer)]);
                }
            }
            let parts = content.iter().filter_map(user_part).collect::<Vec<_>>();
            thread.user(id, Origin::Operator, parts);
        }
        Some("assistant") => {
            for part in content {
                if let Some(text) = part["text"].as_str() {
                    let text = crate::strip_codex_citations(text);
                    if !text.is_empty() {
                        thread.agent(id, Part::Text(&text));
                    }
                }
            }
        }
        // Instructions the harness gives the model are not conversation.
        _ => {}
    }
}

fn user_part(part: &Value) -> Option<Part<'_>> {
    match part["type"].as_str()? {
        "input_text" => {
            let text = part["text"].as_str()?;
            // Codex wraps an attached image in tags of its own; the image
            // block itself says what was attached.
            let wrapper =
                text == "</image>" || (text.starts_with("<image ") && text.ends_with('>'));
            (!wrapper).then_some(Part::Text(text))
        }
        "input_image" => data_url(part["image_url"].as_str()?),
        _ => None,
    }
}

/// A `data:<mime>;base64,<data>` URL as an image part.
fn data_url(url: &str) -> Option<Part<'_>> {
    let (head, data) = url.strip_prefix("data:")?.split_once(',')?;
    let mime = head.strip_suffix(";base64")?;
    Some(Part::Image { data, mime })
}

fn reasoning(payload: &Value, thread: &mut Thread) {
    let id = payload["id"].as_str();
    for key in ["summary", "content"] {
        for part in payload[key].as_array().into_iter().flatten() {
            if let Some(text) = part["text"].as_str() {
                thread.thought(id, text);
            }
        }
    }
}

fn item(payload: &Value, paginated: bool, cwd: &str, thread: &mut Thread) {
    let item = &payload["item"];
    let Some(id) = item["id"].as_str() else {
        thread.unreadable("codex_item_shape");
        return;
    };
    match item["type"].as_str() {
        // A proposed plan, written in both modes, reads as the agent's text.
        Some("Plan") => {
            let text = crate::strip_codex_citations(item["text"].as_str().unwrap_or_default());
            if !text.is_empty() {
                thread.agent(Some(id), Part::Text(&text));
            }
        }
        // A legacy rollout writes only these few items, and its tools as
        // calls; the rest of its items repeat what a call already says.
        _ if !paginated => {}
        // A command written after its own turn ended ran on in the background
        // past it: its record is where it ended.
        Some("CommandExecution")
            if payload["turn_id"]
                .as_str()
                .is_some_and(|turn| thread.has_turn_ended(turn)) =>
        {
            thread.background_end(background_end(id, item));
        }
        Some("CommandExecution") => {
            let command = command_line(&item["command"]);
            thread.call(
                Call::new(id, "exec_command", ToolKind::Execute)
                    .title(command.clone())
                    .shell(HookDialect::Codex)
                    .cwd(&ran_in(item["cwd"].as_str(), cwd))
                    .input(&serde_json::json!({ "command": command })),
            );
            let failed = item["exit_code"].as_i64().is_some_and(|code| code != 0)
                || matches!(item["status"].as_str(), Some("failed" | "declined"));
            thread.result(
                id,
                Outcome {
                    failed,
                    output: item["aggregated_output"].as_str().map(str::to_owned),
                    ..Outcome::default()
                },
            );
        }
        Some("FileChange") => {
            let mut call = Call::new(id, "apply_patch", ToolKind::Edit);
            let mut names = Vec::new();
            for (path, change) in item["changes"].as_object().into_iter().flatten() {
                names.push(shown(path, cwd).to_owned());
                call = call.path(path.as_str());
                if let Some(diff) = file_change(path, change) {
                    call = call.diff(diff);
                }
            }
            thread.call(call.title(format!("Edit {}", names.join(", "))));
            let failed = matches!(item["status"].as_str(), Some("failed" | "declined"));
            let output = failed
                .then(|| item["stderr"].as_str().map(str::to_owned))
                .flatten();
            thread.result(
                id,
                Outcome {
                    failed,
                    output,
                    ..Outcome::default()
                },
            );
        }
        Some("McpToolCall") => {
            let server = item["server"].as_str().unwrap_or_default();
            let tool = item["tool"].as_str().unwrap_or_default();
            thread.call(
                Call::new(id, tool, ToolKind::Other)
                    .title(format!("{server}: {tool}"))
                    .input(&item["arguments"]),
            );
            let texts = item["result"]["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|part| part["text"].as_str())
                .chain(item["error"]["message"].as_str())
                .collect::<Vec<_>>();
            thread.result(
                id,
                Outcome {
                    failed: item["status"] == "failed",
                    output: Some(texts.join("\n")),
                    ..Outcome::default()
                },
            );
        }
        Some("Extension") if item["kind"] == "web.search" => {
            let action = &item["action"];
            let title = match action["type"].as_str() {
                Some("openPage") => format!("Open {}", action["url"].as_str().unwrap_or_default()),
                Some("findInPage") => {
                    format!(
                        "Find \"{}\"",
                        action["pattern"].as_str().unwrap_or_default()
                    )
                }
                _ => format!("Search \"{}\"", item["query"].as_str().unwrap_or_default()),
            };
            thread.call(Call::new(id, "web_search", ToolKind::Fetch).title(title));
            thread.result(id, Outcome::default());
        }
        // What the agent tells the operator while its turn goes on
        // (`send_message_to_user_async`), which no `message` record repeats;
        // a persistent turn, open for hours, answers this way.
        Some("AgentMessage") if item["delivery"] == "async" && item["questions"].is_null() => {
            for part in item["content"].as_array().into_iter().flatten() {
                if let Some(text) = part["text"].as_str() {
                    let text = crate::strip_codex_citations(text);
                    if !text.is_empty() {
                        thread.agent(Some(id), Part::Text(&text));
                    }
                }
            }
        }
        // The operator's and the agent's other messages and the reasoning are
        // read from their `response_item` records, and a compaction from its
        // `compacted` record; the rest (sleep, subagent activity) is not
        // conversation.
        Some(
            "UserMessage" | "AgentMessage" | "Reasoning" | "ContextCompaction" | "Extension"
            | "SubAgentActivity" | "FunctionCallOutput",
        ) => {}
        _ => thread.skip("codex_item_unknown"),
    }
}

/// A command that ended after its turn, as its `CommandExecution` item says
/// it: failed by its status or a non-zero exit code, its exit code and how
/// long it ran, and its command as what it is called, since Codex keeps no
/// description of it. The item is all a rollout keeps of the command (its
/// start is not written), so it names no starting call.
fn background_end(id: &str, item: &Value) -> BackgroundEnd {
    let exit_code = item["exit_code"].as_i64();
    let failed = exit_code.is_some_and(|code| code != 0)
        || matches!(item["status"].as_str(), Some("failed" | "declined"));
    let result = if failed {
        BackgroundResult::Failed
    } else {
        BackgroundResult::Ended
    };
    let mut end = BackgroundEnd::new(id, BackgroundKind::Command, result);
    end.exit_code = exit_code;
    end.duration_ms = duration_ms(&item["duration"]);
    end.description = Some(command_line(&item["command"]));
    end
}

/// A Rust `Duration` as Codex writes it, `{"secs": 183, "nanos": 635368834}`,
/// in milliseconds.
fn duration_ms(duration: &Value) -> Option<u64> {
    let secs = duration["secs"].as_u64()?;
    let nanos = duration["nanos"].as_u64().unwrap_or(0);
    secs.checked_mul(1_000)?.checked_add(nanos / 1_000_000)
}

/// The shell script of `[shell, -lc, script]`, or the words joined.
fn command_line(command: &Value) -> String {
    let words = command
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    match words.as_slice() {
        [_, flag, script] if matches!(*flag, "-lc" | "-c") => (*script).to_owned(),
        _ => command
            .as_str()
            .map_or_else(|| words.join(" "), str::to_owned),
    }
}

fn file_change(path: &str, change: &Value) -> Option<FileDiff> {
    let target = change["move_path"].as_str().unwrap_or(path).to_owned();
    match change["type"].as_str()? {
        "add" => Some(FileDiff {
            path: target,
            before: None,
            after: change["content"].as_str()?.to_owned(),
        }),
        "delete" => Some(FileDiff {
            path: target,
            before: change["content"].as_str().map(str::to_owned),
            after: String::new(),
        }),
        "update" => {
            let (before, after) = hunks(change["unified_diff"].as_str()?);
            Some(FileDiff {
                path: target,
                before: Some(before),
                after,
            })
        }
        _ => None,
    }
}

/// The old and new sides of diff hunks, context on both.
fn hunks(diff: &str) -> (String, String) {
    let (mut before, mut after) = (String::new(), String::new());
    for line in diff.lines() {
        if line.starts_with("@@") || line.starts_with("\\ ") || line.starts_with("*** ") {
            continue;
        }
        let (sign, text) = line.split_at(line.len().min(1));
        match sign {
            "-" => push_line(&mut before, text),
            "+" => push_line(&mut after, text),
            " " | "" => {
                push_line(&mut before, text);
                push_line(&mut after, text);
            }
            _ => {}
        }
    }
    (before, after)
}

fn push_line(side: &mut String, line: &str) {
    side.push_str(line);
    side.push('\n');
}

fn legacy(kind: &str, payload: &Value, cwd: &str, thread: &mut Thread) {
    let id = payload["call_id"].as_str().unwrap_or_default();
    match kind {
        "function_call" | "custom_tool_call" | "local_shell_call" if id.is_empty() => {
            thread.unreadable("codex_tool_shape");
        }
        "function_call" => {
            let name = payload["name"].as_str().unwrap_or_default();
            let mut arguments = payload["arguments"]
                .as_str()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .unwrap_or(Value::Null);
            let call = match name {
                "update_plan" => {
                    thread.plan(plan(&arguments));
                    return;
                }
                "exec_command" | "shell" => {
                    let command = match &arguments["cmd"] {
                        Value::String(command) => command.clone(),
                        _ => command_line(&arguments["command"]),
                    };
                    // The input keeps the command line as this reader reads
                    // it, as every agent's reader keeps it: a word list
                    // (`bash -lc <script>`) becomes the script it ran.
                    if let Some(fields) = arguments.as_object_mut()
                        && !fields.get("cmd").is_some_and(Value::is_string)
                    {
                        fields.insert("command".into(), Value::String(command.clone()));
                    }
                    Call::new(id, name, ToolKind::Execute)
                        .title(command)
                        .shell(HookDialect::Codex)
                        .cwd(&ran_in(arguments["workdir"].as_str(), cwd))
                }
                // Asked with a `title` and plain choices: a shape the
                // builder does not read from the input itself.
                "request_user_input_async" => {
                    Call::new(id, name, ToolKind::Other).question(async_questions(&arguments))
                }
                "view_image" => {
                    let path = arguments["path"].as_str().unwrap_or_default();
                    Call::new(id, name, ToolKind::Read)
                        .title(format!("View {}", shown(path, cwd)))
                        .path(path)
                }
                _ => Call::new(id, name, ToolKind::Other),
            };
            thread.call(call.input(&arguments));
        }
        "local_shell_call" => {
            let action = &payload["action"];
            let command = command_line(&action["command"]);
            thread.call(
                Call::new(id, "shell", ToolKind::Execute)
                    .title(command.clone())
                    .shell(HookDialect::Codex)
                    .cwd(&ran_in(action["working_directory"].as_str(), cwd))
                    .input(&serde_json::json!({ "command": command })),
            );
        }
        "custom_tool_call" if payload["name"] == "apply_patch" => {
            let patch = payload["input"].as_str().unwrap_or_default();
            let mut call = Call::new(id, "apply_patch", ToolKind::Edit);
            let mut names = Vec::new();
            for diff in patch_files(patch) {
                names.push(shown(&diff.path, cwd).to_owned());
                call = call.path(diff.path.clone()).diff(diff);
            }
            thread.call(call.title(format!("Edit {}", names.join(", "))));
        }
        "custom_tool_call" => {
            let name = payload["name"].as_str().unwrap_or_default();
            thread.call(Call::new(id, name, ToolKind::Other));
        }
        "function_call_output" | "custom_tool_call_output" => {
            output(id, &payload["output"], thread)
        }
        "web_search_call" => {
            let query = payload["action"]["query"].as_str().unwrap_or_default();
            let id = payload["id"].as_str().unwrap_or_default();
            thread.call(
                Call::new(id, "web_search", ToolKind::Fetch).title(format!("Search \"{query}\"")),
            );
            thread.result(id, Outcome::default());
        }
        _ => {}
    }
}

/// The questions of a `request_user_input_async` call.
fn async_questions(arguments: &Value) -> Vec<Question> {
    arguments["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|question| {
            Some(Question {
                text: question["title"].as_str()?.to_owned(),
                choices: question["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                id: None,
            })
        })
        .collect()
}

fn plan(arguments: &Value) -> Vec<Step> {
    arguments["plan"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|step| Step {
            text: step["step"].as_str().unwrap_or_default().to_owned(),
            status: match step["status"].as_str() {
                Some("in_progress") => PlanEntryStatus::InProgress,
                Some("completed") => PlanEntryStatus::Completed,
                _ => PlanEntryStatus::Pending,
            },
        })
        .collect()
}

/// A legacy call's output: a command's text says how it exited, and a
/// structured output carries its exit code beside the text.
fn output(id: &str, output: &Value, thread: &mut Thread) {
    let mut outcome = Outcome::default();
    let text = match output {
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            // A `request_user_input` answer: each question's picks by its id.
            Ok(structured) if structured["answers"].is_object() => {
                outcome.answers = structured["answers"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(id, picked)| {
                        Some((
                            AnswerKey::Id(id.clone()),
                            crate::turns::native::answer_text(&picked["answers"])?,
                        ))
                    })
                    .collect();
                text.clone()
            }
            Ok(structured) if structured["output"].is_string() => {
                outcome.failed = structured["metadata"]["exit_code"]
                    .as_i64()
                    .is_some_and(|code| code != 0);
                structured["output"].as_str().unwrap_or_default().to_owned()
            }
            _ => text.clone(),
        },
        Value::Array(parts) => {
            let mut texts = Vec::new();
            for part in parts {
                match part["type"].as_str() {
                    Some("input_text" | "output_text") => {
                        texts.push(part["text"].as_str().unwrap_or_default());
                    }
                    Some("input_image") => {
                        outcome
                            .images
                            .extend(part["image_url"].as_str().and_then(data_url));
                    }
                    _ => {}
                }
            }
            texts.join("\n")
        }
        _ => String::new(),
    };
    let (exit, body) = exit_and_output(&text);
    if let Some(code) = exit {
        outcome.failed = code != 0;
    }
    outcome.output = Some(body.to_owned());
    thread.result(id, outcome);
}

/// `exec_command`'s text: a header naming the exit code, then `Output:`.
fn exit_and_output(text: &str) -> (Option<i64>, &str) {
    let code = text
        .lines()
        .find_map(|line| line.strip_prefix("Process exited with code "))
        .and_then(|code| code.trim().parse().ok());
    let body = match (code, text.split_once("\nOutput:\n")) {
        (Some(_), Some((_, body))) => body,
        _ => text,
    };
    (code, body)
}

/// The files of an `apply_patch` input, each with the sides its hunks show.
fn patch_files(patch: &str) -> Vec<FileDiff> {
    let mut files = Vec::new();
    let mut current: Option<(FileDiff, String)> = None;
    let finish = |current: Option<(FileDiff, String)>, files: &mut Vec<FileDiff>| {
        if let Some((mut diff, body)) = current {
            let (before, after) = hunks(&body);
            diff.after = after;
            if diff.before.is_some() {
                diff.before = Some(before);
            }
            files.push(diff);
        }
    };
    for line in patch.lines() {
        let header = [
            ("*** Add File: ", None),
            ("*** Update File: ", Some(String::new())),
            ("*** Delete File: ", Some(String::new())),
        ]
        .into_iter()
        .find_map(|(prefix, before)| line.strip_prefix(prefix).map(|path| (path, before)));
        if let Some((path, before)) = header {
            finish(current.take(), &mut files);
            current = Some((
                FileDiff {
                    path: path.trim().to_owned(),
                    before,
                    after: String::new(),
                },
                String::new(),
            ));
        } else if let Some(path) = line.strip_prefix("*** Move to: ") {
            if let Some((diff, _)) = current.as_mut() {
                diff.path = path.trim().to_owned();
            }
        } else if let Some((_, body)) = current.as_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    finish(current, &mut files);
    files
}

/// The folder a command ran in: the one its record names, a path or the
/// `file://` URL a paginated rollout's item writes (0.166.0), joined to the
/// session's when it is a relative path, else the session's
/// (`session_meta`). A URL that names no folder on this machine says none.
fn ran_in(named: Option<&str>, cwd: &str) -> String {
    let named = match named.filter(|folder| !folder.trim().is_empty()) {
        Some(url) if hide_platform::path::is_file_url(url) => {
            match hide_platform::path::from_file_url(url) {
                Some((folder, _)) => Some(folder),
                None => return String::new(),
            }
        }
        named => named.map(str::to_owned),
    };
    match named {
        Some(folder) if cwd.is_empty() || std::path::Path::new(&folder).is_absolute() => folder,
        Some(folder) => std::path::Path::new(cwd)
            .join(folder)
            .to_string_lossy()
            .into_owned(),
        None => cwd.to_owned(),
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
        let header = json!({"type":"session_meta","payload":{"cwd":"/work/app"}});
        let mut thread = Thread::default();
        for record in records {
            super::record(record, &header, &mut thread);
        }
        let (updates, _) = thread.into_parts();
        updates
            .iter()
            .map(|update: &SessionUpdate| serde_json::to_value(update).unwrap())
            .collect()
    }

    fn item(kind: &str, mut payload: Value) -> Value {
        payload["type"] = json!(kind);
        json!({"type": "response_item", "payload": payload})
    }

    /// `request_user_input` answers by each question's id; the async form
    /// asks with a `title` and is answered by a later reply message.
    #[test]
    fn a_question_call_carries_its_questions_and_its_answers_by_either_form() {
        let reply = format!(
            "<send_user_message_question_reply>\n{}\n</send_user_message_question_reply>",
            json!([{"answer":"운영","question":"q","questionItemId":json!(["request_user_input_async","c2",0]).to_string()}])
        );
        let updates = read(&[
            item(
                "function_call",
                json!({"call_id":"c1","name":"request_user_input","arguments":json!({"questions":[
                {"id":"color","header":"색","question":"버튼 색은?","options":[{"label":"Red","description":"r"},{"label":"Green","description":"g"}]}]}).to_string()}),
            ),
            item(
                "function_call_output",
                json!({"call_id":"c1","output":"{\"answers\":{\"color\":{\"answers\":[\"Green\"]}}}"}),
            ),
            item(
                "function_call",
                json!({"call_id":"c2","name":"request_user_input_async","arguments":json!({"questions":[
                {"title":"배포 대상을 골라주세요","options":["미리보기","운영"]}]}).to_string()}),
            ),
            item(
                "function_call_output",
                json!({"call_id":"c2","output":"{\"accepted\":true}"}),
            ),
            item(
                "message",
                json!({"role":"user","content":[{"type":"input_text","text":reply}]}),
            ),
        ]);
        assert_eq!(
            updates[0]["_meta"]["hide"]["question"],
            json!([{"text":"버튼 색은?","choices":["Red","Green"],"id":"color"}])
        );
        assert_eq!(updates[1]["_meta"]["hide"]["answers"], json!(["Green"]));
        assert_eq!(
            updates[2]["_meta"]["hide"]["question"],
            json!([{"text":"배포 대상을 골라주세요","choices":["미리보기","운영"]}])
        );
        assert!(updates[3]["_meta"]["hide"].get("answers").is_none());
        assert_eq!(updates[4]["toolCallId"], json!("c2"));
        assert_eq!(updates[4]["_meta"]["hide"]["answers"], json!(["운영"]));
        // The reply is the model's, not a message of the operator's.
        assert_eq!(updates.len(), 5);
    }

    /// A legacy rollout's command and patch, in the shapes of
    /// `codex-rs/protocol` at `rust-v0.155.1`.
    #[test]
    fn a_legacy_rollout_draws_its_calls_and_their_outputs() {
        let updates = read(&[
            item(
                "function_call",
                json!({"call_id":"c1","name":"exec_command","arguments":"{\"cmd\":\"ls docs\"}"}),
            ),
            item(
                "function_call_output",
                json!({"call_id":"c1","output":"Chunk ID: 1\nProcess exited with code 2\nOutput:\nls: docs: No such file"}),
            ),
            item(
                "custom_tool_call",
                json!({"call_id":"c2","name":"apply_patch","input":"*** Begin Patch\n*** Add File: login.html\n+<html>\n*** Update File: /work/app/app.js\n@@\n export function greet(name) {\n-  return \"Hi\";\n+  return `Hello, ${name}!`;\n }\n*** End Patch\n"}),
            ),
            item(
                "custom_tool_call_output",
                json!({"call_id":"c2","output":"{\"output\":\"Success.\",\"metadata\":{\"exit_code\":0}}"}),
            ),
            item(
                "function_call",
                json!({"call_id":"c3","name":"update_plan","arguments":"{\"plan\":[{\"step\":\"copy the image\",\"status\":\"in_progress\"}]}"}),
            ),
        ]);
        assert_eq!(updates[0]["title"], "ls docs");
        assert_eq!(updates[0]["kind"], "execute");
        assert_eq!(updates[1]["status"], "failed");
        assert_eq!(
            updates[1]["content"][0]["content"]["text"],
            "ls: docs: No such file"
        );
        assert_eq!(updates[2]["title"], "Edit login.html, app.js");
        let diffs = updates[2]["content"].as_array().unwrap();
        assert_eq!(diffs[0]["path"], "login.html");
        assert_eq!(diffs[0]["oldText"], Value::Null);
        assert_eq!(diffs[0]["newText"], "<html>\n");
        assert_eq!(
            diffs[1]["oldText"],
            "export function greet(name) {\n  return \"Hi\";\n}\n"
        );
        assert_eq!(
            diffs[1]["newText"],
            "export function greet(name) {\n  return `Hello, ${name}!`;\n}\n"
        );
        assert_eq!(updates[3]["status"], "completed");
        // An update replaces the call's content, so the diffs stay ahead of
        // the output.
        let content = updates[3]["content"].as_array().unwrap();
        assert_eq!(content[..2], diffs[..]);
        assert_eq!(content[2]["content"]["text"], "Success.");
        assert_eq!(updates[4]["sessionUpdate"], "plan");
        assert_eq!(updates[4]["entries"][0]["status"], "in_progress");
        assert_eq!(updates.len(), 5);
    }

    /// Every record shape Codex writes a command in keeps the command line
    /// in the call's input as its title reads it, as every agent's reader
    /// does: a legacy `shell` call's and a `local_shell_call`'s word list
    /// becomes the script it ran, and the rest of the arguments stay.
    #[test]
    fn every_command_shape_keeps_its_command_line_in_its_input() {
        let header = json!({"type":"session_meta","payload":{"cwd":"/work/app"}});
        let paginated =
            json!({"type":"session_meta","payload":{"cwd":"/work/app","history_mode":"paginated"}});
        let call = |id: &str, name: &str, arguments: Value| {
            item(
                "function_call",
                json!({"call_id": id, "name": name, "arguments": arguments.to_string()}),
            )
        };
        let mut thread = Thread::default();
        for record in [
            call(
                "c1",
                "exec_command",
                json!({"cmd": "ls docs", "workdir": "docs"}),
            ),
            call(
                "c2",
                "shell",
                json!({"command": ["bash", "-lc", "git status"], "timeout_ms": 1000}),
            ),
            item(
                "local_shell_call",
                json!({"call_id":"c3","action":{"command":["bash","-lc","cat README.md"]}}),
            ),
        ] {
            super::record(&record, &header, &mut thread);
        }
        super::record(
            &json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"e1","command":["/bin/zsh","-lc","pwd"],"exit_code":0}}}),
            &paginated,
            &mut thread,
        );
        let (updates, _) = thread.into_parts();
        let calls = updates
            .iter()
            .map(|update| serde_json::to_value(update).unwrap())
            .filter(|update| update["sessionUpdate"] == "tool_call")
            .collect::<Vec<_>>();
        let lines = calls
            .iter()
            .map(|call| {
                let input = &call["rawInput"];
                (call["title"].as_str().unwrap(), input["command"].as_str())
            })
            .collect::<Vec<_>>();
        assert_eq!(
            lines,
            [
                ("ls docs", Some("ls docs")),
                ("git status", Some("git status")),
                ("cat README.md", Some("cat README.md")),
                ("pwd", Some("pwd")),
            ]
        );
        assert_eq!(calls[0]["rawInput"]["workdir"], "docs");
        assert_eq!(calls[1]["rawInput"]["timeout_ms"], 1000);
    }

    /// Where each command ran, as the screen reads it under a failed
    /// command (#3915): the folder its record names, a relative one under the
    /// session's and a paginated item's `file://` URL decoded, else the
    /// session's, spelled under the home as `~`.
    #[test]
    fn a_command_marks_the_folder_it_ran_in_under_the_home_as_a_tilde() {
        let mut thread = Thread::default().at_home(std::path::Path::new("/home/me"));
        let header = json!({"type":"session_meta","payload":{"cwd":"/home/me/app"}});
        let paginated = json!({"type":"session_meta","payload":{"cwd":"/home/me/app","history_mode":"paginated"}});
        let call = |id: &str, arguments: Value| {
            item(
                "function_call",
                json!({"call_id": id, "name": "exec_command", "arguments": arguments.to_string()}),
            )
        };
        for record in [
            call("c1", json!({"cmd": "git branch --show-current"})),
            call("c2", json!({"cmd": "ls", "workdir": "docs"})),
            call("c3", json!({"cmd": "ls", "workdir": "/srv/other"})),
            item(
                "local_shell_call",
                json!({"call_id":"c4","action":{"command":["ls"],"working_directory":"/home/me"}}),
            ),
        ] {
            super::record(&record, &header, &mut thread);
        }
        super::record(
            &json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"e1","command":["pwsh","-c","Get-Content x"],"cwd":"file:///home/me/my%20work","status":"failed","aggregated_output":"Access denied.\n","exit_code":1}}}),
            &paginated,
            &mut thread,
        );
        let (updates, _) = thread.into_parts();
        let folders = updates
            .iter()
            .map(|update| serde_json::to_value(update).unwrap())
            .filter(|update| update["sessionUpdate"] == "tool_call")
            .map(|update| update["_meta"]["hide"]["cwd"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            folders,
            [
                json!("~/app"),
                json!("~/app/docs"),
                json!("/srv/other"),
                json!("~"),
                json!("~/my work"),
            ]
        );
    }

    #[test]
    fn a_paginated_rollout_draws_its_items_and_not_the_calls_behind_them() {
        let header =
            json!({"type":"session_meta","payload":{"cwd":"/work/app","history_mode":"paginated"}});
        let mut thread = Thread::default();
        for record in [
            item(
                "custom_tool_call",
                json!({"call_id":"c1","name":"exec","input":"tools.exec_command({cmd:'ls'})"}),
            ),
            item(
                "custom_tool_call_output",
                json!({"call_id":"c1","output":[{"type":"input_text","text":"Script completed"}]}),
            ),
            json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"e1","command":["/bin/zsh","-lc","ls"],"status":"completed","aggregated_output":"app.js\n","exit_code":0}}}),
        ] {
            super::record(&record, &header, &mut thread);
        }
        let (updates, _) = thread.into_parts();
        let updates = updates
            .iter()
            .map(|update| serde_json::to_value(update).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0]["title"], "ls");
        assert_eq!(updates[1]["content"][0]["content"]["text"], "app.js\n");
    }

    /// What Codex tells the operator while its turn goes on is an item no
    /// `message` record repeats (`send_message_to_user_async.rs`, 2026-12-25);
    /// an ordinary reply is both, and an async question is its call's.
    #[test]
    fn a_paginated_rollout_draws_an_answer_given_while_the_turn_goes_on_once() {
        let header =
            json!({"type":"session_meta","payload":{"cwd":"/work/app","history_mode":"paginated"}});
        let said = |id: &str, text: &str, more: Value| {
            let mut item = json!({"type":"AgentMessage","id":id,"content":[{"type":"text","text":text}],"phase":"final_answer"});
            item.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            json!({"type":"event_msg","payload":{"type":"item_completed","turn_id":"t1","item":item}})
        };
        let mut thread = Thread::default();
        for record in [
            item(
                "function_call",
                json!({"call_id":"c1","name":"send_message_to_user_async","arguments":"{\"message\":\"The build is green.\"}"}),
            ),
            said("c1", "The build is green.", json!({"delivery":"async"})),
            item(
                "function_call_output",
                json!({"call_id":"c1","output":"{\"accepted\":true}"}),
            ),
            said(
                "c2",
                "Deploy?\n- Yes",
                json!({"delivery":"async","questions":[{"title":"Deploy?","options":["Yes"]}]}),
            ),
            item(
                "message",
                json!({"id":"m1","role":"assistant","content":[{"type":"output_text","text":"Done."}]}),
            ),
            said("m1", "Done.", json!({})),
        ] {
            super::record(&record, &header, &mut thread);
        }
        let (updates, _) = thread.into_parts();
        let texts = updates
            .iter()
            .map(|update| serde_json::to_value(update).unwrap()["content"]["text"].clone())
            .collect::<Vec<_>>();
        assert_eq!(texts, [json!("The build is green."), json!("Done.")]);
    }

    #[test]
    fn codex_assistant_messages_strip_memory_citation_tags() {
        let updates = read(&[
            item(
                "message",
                json!({
                    "role": "assistant",
                    "content": [{
                        "type": "output_text",
                        "text": "이 구성 그대로 시작할까?\n<oai-mem-citation>\n<citation_entries>\nMEMORY.md:6-14|note=[baseline]\n</citation_entries>\n<rollout_ids>\n01a279e7-4102-76b2-be0d-413e6251219e\n</rollout_ids>\n</oai-mem-citation>"
                    }]
                }),
            ),
            item(
                "message",
                json!({
                    "role": "assistant",
                    "content": [{
                        "type": "output_text",
                        "text": "스트리밍 중\n<oai-mem-citation>\n<citation_entries>"
                    }]
                }),
            ),
            item(
                "message",
                json!({
                    "role": "assistant",
                    "content": [{
                        "type": "output_text",
                        "text": "태그 이름 `<oai-mem-citation>`은 그대로 남는다."
                    }]
                }),
            ),
            item(
                "message",
                json!({
                    "role": "assistant",
                    "content": [{
                        "type": "output_text",
                        "text": "<oai-mem-citation>\n<rollout_ids>only-citation</rollout_ids>\n</oai-mem-citation>"
                    }]
                }),
            ),
        ]);
        assert_eq!(updates.len(), 3);
        assert_eq!(updates[0]["content"]["text"], "이 구성 그대로 시작할까?");
        assert_eq!(updates[1]["content"]["text"], "스트리밍 중");
        assert_eq!(
            updates[2]["content"]["text"],
            "태그 이름 `<oai-mem-citation>`은 그대로 남는다."
        );
    }
}
