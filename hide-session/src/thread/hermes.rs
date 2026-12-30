//! Hermes Agent's messages (`crate::hermes`), drawn as its own ACP server
//! draws them (`acp_adapter/tools.py` and `history.py`, 1.1.1): each tool's
//! kind is that server's but for one that runs no command line, which is no
//! execution here (`crate::calls::with_command`), a to-do list is a plan, and a picture the operator
//! attached is the file Hermes names. What Hermes writes as the user itself
//! is not drawn, and a notice of background work that ended draws that end.

use agent_client_protocol_schema::v1::{PlanEntryStatus, ToolKind};
use hide_agent_adapter::HookDialect;
use serde_json::Value;

use super::build::{
    AnswerKey, BackgroundEnd, BackgroundKind, BackgroundResult, BackgroundStart, Call, FileDiff,
    Origin, Outcome, Part, Step, Thread, TurnCut,
};
use crate::hermes::{QUESTION_TOOL, failed, person, result as result_object, said, unreadable};

/// Hermes's to-do list, whose result draws the plan.
const TODO_TOOL: &str = "todo_list";

/// What one message adds to the thread; `id` is its row's.
pub(super) fn record(id: u64, item: &Value, thread: &mut Thread) {
    let id = id.to_string();
    if item["broken"] == true {
        thread.unreadable("hermes_record_malformed");
    }
    if item["over"].is_array() {
        thread.skip(super::LINE_CAPACITY);
    }
    if item["summary"] == true {
        thread.compacted();
        return;
    }
    match item["role"].as_str() {
        Some("user") if unreadable(item) => {}
        Some("user") => user(&id, item, thread),
        Some("assistant") => assistant(&id, item, thread),
        Some("tool") => result(item, thread),
        _ => thread.skip("hermes_role_unknown"),
    }
}

fn user(id: &str, item: &Value, thread: &mut Thread) {
    let drawn = person(item, |words| {
        let images = words.images.into_iter().map(|path| Part::ImagePath {
            path: path.to_owned(),
            mime: None,
        });
        thread.user(
            Some(id),
            Origin::Operator,
            std::iter::once(Part::Text(words.text)).chain(images),
        );
    });
    if drawn.is_some() {
        return;
    }
    match background_end(item) {
        Some(end) => thread.background_end(end),
        None => thread.skip("program_notice"),
    }
}

fn assistant(id: &str, item: &Value, thread: &mut Thread) {
    if let Some(model) = item["model"].as_str() {
        thread.named_model(model);
    }
    match item["kind"].as_str() {
        Some("failed_turn") => return thread.turn_cut(refusal(item), id),
        // Hermes's word about the turn, or a reply it holds back.
        Some(_) => thread.skip("program_notice"),
        None => {
            thread.thought(Some(id), item["reasoning"].as_str().unwrap_or_default());
            let mut texts = Vec::new();
            crate::collect_text(item.get("content"), &mut texts);
            for text in texts {
                thread.agent(Some(id), Part::Text(text));
            }
            for asked in item["calls"].as_array().into_iter().flatten() {
                call(asked, item["cwd"].as_str().unwrap_or_default(), thread);
            }
        }
    }
    if item["finish_reason"] == "interrupted" {
        thread.turn_cut(TurnCut::Interrupted, id);
    }
}

/// Why the provider refused a turn, as Hermes names it (`agent/error_surface.py`):
/// every billing word is an account or a plan at its end, and a provider's or
/// the free plan's rate is a limit too.
fn refusal(item: &Value) -> TurnCut {
    let surface = &item["metadata"]["error_surface"];
    match (surface["layer"].as_str(), surface["code"].as_str()) {
        (Some("billing"), _) | (_, Some("rate_limit" | "free_plan_limit")) => TurnCut::Limit,
        _ => TurnCut::Error,
    }
}

fn call(call: &Value, cwd: &str, thread: &mut Thread) {
    let (Some(id), Some(name)) = (call["id"].as_str(), call["name"].as_str()) else {
        return;
    };
    let input = &call["input"];
    let shown = input["path"].as_str().unwrap_or_default();
    let path = (!shown.is_empty()).then(|| super::absolute(shown, cwd));
    let made = |kind| Call::new(id, name, kind);
    let titled = |kind, word: &str, what: &str| {
        made(kind).title(match what {
            "" => name.to_owned(),
            what => format!("{word} {what}"),
        })
    };
    let drawn = match name {
        TODO_TOOL => return,
        "terminal" => made(ToolKind::Execute)
            .title(input["command"].as_str().unwrap_or(name))
            .shell(HookDialect::Hermes)
            .cwd(input["workdir"].as_str().unwrap_or(cwd)),
        "read_file" => titled(ToolKind::Read, "Read", shown),
        "write_file" => change(titled(ToolKind::Edit, "Write", shown), &path, input, None),
        "patch" => change(
            titled(ToolKind::Edit, "Edit", shown),
            &path,
            input,
            input["old_string"].as_str(),
        ),
        "search_files" => titled(
            ToolKind::Search,
            "Search",
            input["pattern"].as_str().unwrap_or_default(),
        ),
        "vision_analyze" => titled(
            ToolKind::Read,
            "Look at",
            input["image_url"].as_str().unwrap_or_default(),
        ),
        "web_search" => titled(
            ToolKind::Fetch,
            "Search the web for",
            input["query"].as_str().unwrap_or_default(),
        ),
        "web_extract" => made(ToolKind::Fetch),
        "skill_view" | "skills_list" => made(ToolKind::Read),
        "skill_manage" => made(ToolKind::Edit),
        "delegate_task" => titled(ToolKind::Think, "Delegate:", &goals(input)),
        _ => made(ToolKind::Other),
    };
    let drawn = match path {
        Some(path) => drawn.path(path),
        None => drawn,
    };
    thread.call(drawn.input(input));
}

/// The change a file tool's call states: the text it replaces, or a file
/// written whole, whose earlier text no record keeps.
fn change(call: Call, path: &Option<String>, input: &Value, before: Option<&str>) -> Call {
    let after = match before {
        Some(_) => input["new_string"].as_str(),
        None => input["content"].as_str(),
    };
    match (path, after) {
        (Some(path), Some(after)) => call.diff(FileDiff {
            path: path.clone(),
            before: before.map(str::to_owned),
            after: after.to_owned(),
        }),
        _ => call,
    }
}

/// What a delegation asks of each of its subagents, in one line.
fn goals(input: &Value) -> String {
    input["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|task| task["goal"].as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn result(item: &Value, thread: &mut Thread) {
    let Some(id) = item["call"].as_str() else {
        thread.unreadable("hermes_result_unnamed");
        return;
    };
    let tool = item["tool"].as_str().unwrap_or_default();
    let object = result_object(item).unwrap_or_default();
    let failed = failed(item);
    if tool == TODO_TOOL {
        if let Some(todos) = object["todos"].as_array() {
            thread.plan(todos.iter().filter_map(step));
        }
        return;
    }
    if let Some(start) = background_start(tool, &object) {
        thread.background_started(BackgroundStart {
            call: Some(id.to_owned()),
            ..start
        });
    }
    let mut outcome = Outcome {
        failed,
        ..Outcome::default()
    };
    // A file change shows its diff; its result text only confirms it.
    if !matches!(tool, "write_file" | "patch") || failed {
        outcome.output = Some(output(item, &object));
    }
    if tool == QUESTION_TOOL {
        outcome.answers = object["responses"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|response| {
                Some((
                    AnswerKey::Text(response["question"].as_str()?.to_owned()),
                    response["user_response"].as_str()?.to_owned(),
                ))
            })
            .collect();
    }
    thread.result(id, outcome);
}

/// What a result shows: the output or the content its object holds, with the
/// error beside it, else the text as it is.
fn output(item: &Value, object: &Value) -> String {
    let said = said(object).filter(|text| !text.is_empty());
    let error = object["error"].as_str().filter(|error| !error.is_empty());
    match (said, error) {
        (Some(said), Some(error)) => format!("{said}\n{error}"),
        (Some(one), None) | (None, Some(one)) => one.to_owned(),
        // A command that printed nothing says so by its empty output.
        (None, None) if object["output"].is_string() => String::new(),
        (None, None) => item["content"].as_str().unwrap_or_default().to_owned(),
    }
}

fn step(todo: &Value) -> Option<Step> {
    let text = todo["content"]
        .as_str()
        .filter(|text| !text.trim().is_empty())?;
    Some(Step {
        text: text.to_owned(),
        status: match todo["status"].as_str() {
            Some("in_progress") => PlanEntryStatus::InProgress,
            // ACP has no word for a step that was dropped; Hermes's own
            // server ends it as done.
            Some("completed" | "cancelled") => PlanEntryStatus::Completed,
            _ => PlanEntryStatus::Pending,
        },
    })
}

/// The background work a result says its call started: a delegation, whose
/// subagents always run beside the turn, or a command left running.
fn background_start(tool: &str, object: &Value) -> Option<BackgroundStart> {
    let (task, kind) = match tool {
        "delegate_task" if object["status"] == "dispatched" => {
            (object["delegation_id"].as_str()?, BackgroundKind::Subagent)
        }
        "terminal" if object["pid"].is_u64() => {
            (object["session_id"].as_str()?, BackgroundKind::Command)
        }
        _ => return None,
    };
    let mut start = BackgroundStart::new(task);
    start.kind = Some(kind);
    Some(start)
}

/// The end a notice Hermes wrote reports: its `submission_id` names what
/// ended, and its text how. A notice of a command still running, or of one
/// subagent that failed while the rest go on, ends nothing.
fn background_end(item: &Value) -> Option<BackgroundEnd> {
    let named: Value = serde_json::from_str(item["metadata"]["submission_id"].as_str()?).ok()?;
    let task = named[1].as_str()?;
    let text = item["content"].as_str()?;
    let first = text.lines().next().unwrap_or_default();
    match named[0].as_str()? {
        "completion" => {
            let (_, code) = first.split_once("(exit code ")?;
            let code = code
                .split([')', ','])
                .next()
                .and_then(|code| code.parse::<i64>().ok());
            let result = if first.contains(" terminated by ") {
                BackgroundResult::Stopped
            } else if code == Some(0) {
                BackgroundResult::Ended
            } else {
                BackgroundResult::Failed
            };
            let mut end = BackgroundEnd::new(task, BackgroundKind::Command, result);
            end.exit_code = code;
            end.description = text
                .lines()
                .find_map(|line| line.strip_prefix("Command: "))
                .map(str::to_owned);
            Some(end)
        }
        "async_delegation" if first.contains(" COMPLETE ") => {
            let states: Vec<&str> = text
                .split("(status=")
                .skip(1)
                .filter_map(|rest| rest.split([',', ')']).next())
                .chain(
                    text.lines()
                        .find_map(|line| line.strip_prefix("Status: ")?.split_whitespace().next()),
                )
                .collect();
            let is = |words: &[&str]| states.iter().any(|state| words.contains(state));
            let result = if states
                .iter()
                .all(|state| matches!(*state, "completed" | "success"))
            {
                BackgroundResult::Ended
            } else if is(&["interrupted", "cancelled"]) && !is(&["failed", "error", "timeout"]) {
                BackgroundResult::Stopped
            } else {
                BackgroundResult::Failed
            };
            let mut end = BackgroundEnd::new(task, BackgroundKind::Subagent, result);
            end.description = item["metadata"]["display_text"].as_str().map(|shown| {
                shown
                    .split_once(": ")
                    .map_or(shown, |(_, goal)| goal)
                    .to_owned()
            });
            end.output = reports(text);
            Some(end)
        }
        _ => None,
    }
}

/// What the subagents of a delegation handed back: the text under each task's
/// line, up to where Hermes names the transcript it keeps of it.
fn reports(text: &str) -> Option<String> {
    let mut reports = Vec::new();
    let mut within = false;
    let mut report = Vec::new();
    for line in text.lines() {
        let heading = line.starts_with("--- ") && line.ends_with(" ---");
        if heading || line.starts_with("Full live transcript") || line.starts_with("[INTERNAL ") {
            if !report.is_empty() {
                reports.push(report.join("\n").trim().to_owned());
                report.clear();
            }
            within = heading;
        } else if within {
            report.push(line);
        }
    }
    if !report.is_empty() {
        reports.push(report.join("\n").trim().to_owned());
    }
    reports.retain(|report| !report.is_empty());
    (!reports.is_empty()).then(|| reports.join("\n\n"))
}
