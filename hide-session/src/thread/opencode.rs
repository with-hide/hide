//! OpenCode's messages (`crate::opencode`), drawn as its own ACP server draws
//! them (`packages/cli/src/acp/tool.ts`, 2.6.7): each tool's kind is that
//! server's, OpenCode 1's names for the same tools read as today's, as that
//! server reads them. A message holds a step whole, so each call is drawn with
//! the result it has, and a notice of background work that ended draws that
//! end.

use std::path::Path;

use agent_client_protocol_schema::v1::{PlanEntryStatus, ToolKind};
use hide_agent_adapter::HookDialect;
use serde_json::Value;

use super::build::{
    AnswerKey, BackgroundEnd, BackgroundKind, BackgroundResult, BackgroundStart, Call, FileDiff,
    Origin, Outcome, Part, Step, Thread, TurnCut,
};
use crate::opencode::{background, choice, ended, failed, files, items, kept_file, printed};

/// What the message at place `at` adds to the thread of the session `path`
/// names.
pub(super) fn record(path: &Path, at: u64, message: &Value, thread: &mut Thread) {
    let database = path.parent().unwrap_or(path);
    let id = message["id"].as_str().unwrap_or_default();
    if message["broken"] == true {
        thread.unreadable("opencode_record_malformed");
    }
    if message["over"] == true {
        thread.skip(super::LINE_CAPACITY);
    }
    match message["type"].as_str() {
        Some("user") => {
            let words = message["text"].as_str().map(Part::Text);
            let pictures = files(message).filter_map(|file| picture(database, file));
            thread.user(
                Some(id),
                Origin::Operator,
                words.into_iter().chain(pictures),
            );
        }
        Some("assistant") => assistant(database, id, message, thread),
        Some("synthetic") if background(message).is_some() => match background_end(message) {
            Some(end) => thread.background_end(end),
            None => thread.skip("opencode_background_end_unknown"),
        },
        Some("compaction") if message["status"] == "completed" => thread.compacted(),
        Some("idle") => match message["outcome"].as_str() {
            Some("interrupted") => thread.turn_cut(TurnCut::Interrupted, &at.to_string()),
            Some("failed") => thread.turn_cut(refusal(message), &at.to_string()),
            _ => {}
        },
        // OpenCode's own words: a switch of agent, model or folder, the
        // instructions and skills it gave the model, a compaction under way.
        _ => {}
    }
}

/// Why a turn failed, as OpenCode names it: an account at its end or the
/// provider's rate is a limit, and every other error is an error.
fn refusal(idle: &Value) -> TurnCut {
    match idle["error"]["type"].as_str() {
        Some("provider.quota" | "provider.rate-limit") => TurnCut::Limit,
        _ => TurnCut::Error,
    }
}

fn assistant(database: &Path, id: &str, message: &Value, thread: &mut Thread) {
    let ran = choice(&message["model"]);
    if let Some(model) = &ran.model {
        thread.named_model(model);
    }
    match &ran.effort {
        Some(effort) => thread.named_effort(effort),
        None => thread.effort_unknown(),
    }
    let cwd = message["cwd"].as_str().unwrap_or_default();
    for item in items(message) {
        match item["type"].as_str() {
            Some("text") => thread.agent(
                Some(id),
                Part::Text(item["text"].as_str().unwrap_or_default()),
            ),
            Some("reasoning") => {
                thread.thought(Some(id), item["text"].as_str().unwrap_or_default());
            }
            Some("tool") => tool(database, item, cwd, thread),
            _ => thread.skip("opencode_item_unknown"),
        }
    }
}

/// A picture: its bytes in the record, or the file OpenCode keeps them in.
fn picture<'a>(database: &Path, file: &'a Value) -> Option<Part<'a>> {
    let mime = file["mime"]
        .as_str()
        .filter(|mime| mime.starts_with("image/"))?;
    if let Some(data) = file["data"].as_str() {
        return Some(Part::Image { data, mime });
    }
    let uri = file["uri"].as_str()?;
    if let Some((_, data)) = uri
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(";base64,"))
    {
        return Some(Part::Image { data, mime });
    }
    kept_file(database, uri).map(|path| Part::ImagePath {
        path: path.to_string_lossy().into_owned(),
        mime: Some(mime.to_owned()),
    })
}

fn tool(database: &Path, item: &Value, cwd: &str, thread: &mut Thread) {
    let (Some(id), Some(name)) = (item["id"].as_str(), item["name"].as_str()) else {
        thread.unreadable("opencode_tool_shape");
        return;
    };
    let state = &item["state"];
    let input = &state["input"];
    let failed = failed(item);
    // OpenCode 1's list of steps; 2 has no such tool and says so to a model
    // that asks for it.
    if name == "todowrite" && !failed {
        if let Some(todos) = input["todos"].as_array() {
            thread.plan(todos.iter().filter_map(step));
        }
        return;
    }
    let message_at = thread.at_ms();
    thread.at(item["time"]["ran"]
        .as_u64()
        .or(item["time"]["created"].as_u64())
        .or(message_at));
    thread.call(call(id, name, input, cwd));
    if ended(item) {
        thread.at(item["time"]["completed"].as_u64().or(message_at));
        let changes = matches!(name, "write" | "edit" | "patch" | "apply_patch");
        if let Some(start) = background_start(name, item) {
            thread.background_started(BackgroundStart {
                call: Some(id.to_owned()),
                ..start
            });
        }
        let said = [
            Some(printed(item)),
            state["error"]["message"].as_str().map(str::to_owned),
        ]
        .into_iter()
        .flatten()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
        thread.result(
            id,
            Outcome {
                failed,
                // A file change shows its diff; its result text only confirms it.
                output: (!changes || failed).then_some(said),
                images: state["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|content| picture(database, content))
                    .collect(),
                answers: state["metadata"]["answers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .filter_map(|(at, answer)| {
                        let answer = crate::turns::native::answer_text(answer)?;
                        Some((AnswerKey::Index(at), answer))
                    })
                    .collect(),
                ..Outcome::default()
            },
        );
    }
    thread.at(message_at);
}

fn call(id: &str, name: &str, input: &Value, cwd: &str) -> Call {
    let text = |key: &str| input[key].as_str().filter(|text| !text.is_empty());
    let shown = text("path").or(text("filePath"));
    let path = shown.map(|shown| super::absolute(shown, cwd));
    let made = |kind| Call::new(id, name, kind);
    let titled = |kind, word: &str, what: Option<&str>| match what {
        Some(what) => made(kind).title(format!("{word} {what}")),
        None => made(kind),
    };
    let change = |call: Call, before: Option<&str>, after: Option<&str>| match (&path, after) {
        (Some(path), Some(after)) => call.diff(FileDiff {
            path: path.clone(),
            before: before.map(str::to_owned),
            after: after.to_owned(),
        }),
        _ => call,
    };
    let drawn = match name {
        "shell" | "bash" => made(ToolKind::Execute)
            .title(text("command").unwrap_or(name))
            .shell(HookDialect::OpenCode)
            .cwd(&super::absolute(text("workdir").unwrap_or(cwd), cwd)),
        "read" => titled(ToolKind::Read, "Read", shown),
        "write" => change(
            titled(ToolKind::Edit, "Write", shown),
            None,
            input["content"].as_str(),
        ),
        "edit" => change(
            titled(ToolKind::Edit, "Edit", shown),
            input["oldString"].as_str(),
            input["newString"].as_str(),
        ),
        "patch" | "apply_patch" => made(ToolKind::Edit),
        "glob" | "grep" => titled(ToolKind::Search, "Search", text("pattern")),
        "webfetch" => titled(ToolKind::Fetch, "Fetch", text("url")),
        "websearch" => titled(ToolKind::Fetch, "Search the web for", text("query")),
        "subagent" | "task" => made(ToolKind::Think).title(text("description").unwrap_or(name)),
        _ => made(ToolKind::Other),
    };
    match path {
        Some(path) => drawn.path(path),
        None => drawn,
    }
    .input(input)
}

/// The background work a result says its call left running.
fn background_start(name: &str, item: &Value) -> Option<BackgroundStart> {
    let about = &item["state"]["metadata"];
    if about["status"] != "running" {
        return None;
    }
    let (task, kind) = match name {
        "shell" => (about["shellID"].as_str()?, BackgroundKind::Command),
        "subagent" => (about["sessionID"].as_str()?, BackgroundKind::Subagent),
        _ => return None,
    };
    let mut start = BackgroundStart::new(task);
    start.kind = Some(kind);
    start.description = item["state"]["input"]["description"]
        .as_str()
        .map(str::to_owned);
    Some(start)
}

/// The end a notice says: OpenCode writes one for a command left running and
/// for each round of a subagent, with what it was called and, inside its tag,
/// what it said.
fn background_end(message: &Value) -> Option<BackgroundEnd> {
    let (kind, task) = background(message)?;
    let about = &message["metadata"];
    let exit_code = about["exit"].as_i64();
    let result = match about["state"].as_str()? {
        "completed" if exit_code.is_none_or(|code| code == 0) => BackgroundResult::Ended,
        "completed" | "error" => BackgroundResult::Failed,
        "cancelled" => BackgroundResult::Stopped,
        _ => return None,
    };
    let kind = match kind {
        "shell" => BackgroundKind::Command,
        _ => BackgroundKind::Subagent,
    };
    let mut end = BackgroundEnd::new(task, kind, result);
    end.exit_code = exit_code;
    end.description = message["description"].as_str().map(str::to_owned);
    if kind == BackgroundKind::Subagent {
        end.output = message["text"]
            .as_str()
            .map(|text| untagged(text).to_owned());
    }
    Some(end)
}

/// The words inside the one tag around them (`background-result`, `subagent`
/// before 2.5), or all of them without one.
fn untagged(text: &str) -> &str {
    let inside = || {
        let (tag, rest) = text.trim().strip_prefix('<')?.split_once('>')?;
        let name = tag.split_whitespace().next()?;
        rest.strip_suffix('>')?
            .strip_suffix(name)?
            .strip_suffix("</")
    };
    inside().unwrap_or(text).trim()
}

fn step(todo: &Value) -> Option<Step> {
    let text = todo["content"]
        .as_str()
        .filter(|text| !text.trim().is_empty())?;
    Some(Step {
        text: text.to_owned(),
        status: match todo["status"].as_str() {
            Some("in_progress") => PlanEntryStatus::InProgress,
            // ACP has no word for a step that was dropped, which is over.
            Some("completed" | "cancelled") => PlanEntryStatus::Completed,
            _ => PlanEntryStatus::Pending,
        },
    })
}
