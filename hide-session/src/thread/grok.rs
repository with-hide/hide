//! Grok's `updates.jsonl` already holds ACP `session/update` notifications,
//! one envelope per line (`grok.rs` owns the file). Each update is read with
//! the official ACP types and drawn again through the builder, so Grok's
//! thread gets the same caps, paths and wrappers as every other agent's.
//! Grok's own extension updates (`_x.ai/session/update`: hooks, retries,
//! usage) are not conversation, save where its background work started and
//! ended.

use agent_client_protocol_schema::v1::{
    ContentBlock, PlanEntryStatus, SessionUpdate, ToolCallContent, ToolCallStatus, ToolKind,
};
use hide_agent_adapter::HookDialect;
use serde_json::Value;

use super::Lines;
use super::build::{
    AnswerKey, BackgroundEnd, BackgroundKind, BackgroundResult, BackgroundStart, Call, FileDiff,
    Origin, Outcome, Part, Step, Thread, TurnCut,
};
use crate::turns::refusal::Refusal;

pub(super) const LINES: Lines = Lines {
    header: None,
    record: |record_, _, thread| record(record_, thread),
    may_start_page: |_| true,
};

/// Where Grok says a turn ended short (`turn_completed`, Grok 1.0.104):
/// `stop_reason` `cancelled` for the operator's stop (Ctrl+C), `rate_limit`
/// for a limit, and any other end that carries an `error` for a failed turn;
/// a turn that finished (`end_turn`) is no cut. Its time is the record's own
/// milliseconds (`_meta.agentTimestampMs`) where it writes them, not the
/// whole second of its `timestamp`. The error arm is read from Grok's
/// embedded docs and history, never caused here.
fn turn_completed(update: &Value, meta: &Value, thread: &mut Thread) {
    let cut = match update["stop_reason"].as_str() {
        Some("cancelled") => TurnCut::Interrupted,
        _ => match Refusal::of_grok_end(update) {
            Some(refusal) => TurnCut::from(&refusal),
            None => return,
        },
    };
    let record = update["prompt_id"].as_str().map_or_else(
        || thread.at_ms().unwrap_or_default().to_string(),
        str::to_owned,
    );
    if let Some(at) = meta["agentTimestampMs"].as_u64() {
        thread.at(Some(at));
    }
    thread.turn_cut(cut, &record);
}

fn record(record: &Value, thread: &mut Thread) {
    let update = &record["params"]["update"];
    if record["method"] == "_x.ai/session/update" {
        if update["sessionUpdate"] == "retry_state" {
            thread.skip("program_notice");
        } else if update["sessionUpdate"] == "turn_completed" {
            turn_completed(update, &record["params"]["_meta"], thread);
        } else {
            background(update, thread);
        }
        return;
    }
    if record["method"] != "session/update" {
        return;
    }
    if update["sessionUpdate"] == "notice" {
        thread.skip("program_notice");
        return;
    }
    let update = match serde_json::from_value::<SessionUpdate>(update.clone()) {
        Ok(update) => update,
        Err(_) => {
            thread.unreadable("grok_update_shape");
            return;
        }
    };
    match &update {
        SessionUpdate::UserMessageChunk(chunk) => {
            // Grok's own wake prompts are no words of the operator's.
            let meta = record["params"]["update"].get("_meta");
            let origin = if crate::grok_flag(meta, "hideFromScrollback")
                || crate::grok_flag(meta, "hostTurn")
            {
                Origin::Injected
            } else {
                Origin::Operator
            };
            // An operator's prompt names the model its turn is sent to
            // (Grok 1.0.46 and later, `_meta.modelId` on its text); the
            // reply that follows proves it. Grok's own hidden prompts may
            // name none.
            match meta.and_then(|meta| meta["modelId"].as_str()) {
                Some(model) => thread.named_model(model),
                None if origin == Origin::Operator
                    && matches!(chunk.content, ContentBlock::Text(_)) =>
                {
                    thread.model_unnamed()
                }
                None => {}
            }
            thread.user(None, origin, part(&chunk.content));
        }
        SessionUpdate::AgentMessageChunk(chunk) => {
            if let Some(part) = part(&chunk.content) {
                thread.agent(None, part);
            }
        }
        SessionUpdate::AgentThoughtChunk(chunk) => {
            if let ContentBlock::Text(text) = &chunk.content {
                thread.thought(None, &text.text);
            }
        }
        SessionUpdate::ToolCall(call) => {
            // The to-do list draws a plan of its own (B5).
            if call.title == "todo_write" || is_todo(call.raw_input.as_ref()) {
                return;
            }
            let mut drawn = Call::new(
                call.tool_call_id.0.to_string(),
                call.name.clone().unwrap_or_else(|| call.title.clone()),
                call.kind,
            )
            .title(call.title.clone());
            if call.kind == ToolKind::Execute {
                drawn = drawn.shell(HookDialect::Grok);
            }
            if let Some(input) = &call.raw_input {
                drawn = drawn.input(input);
            }
            for location in &call.locations {
                drawn = drawn.path(location.path.to_string_lossy().into_owned());
            }
            for diff in diffs(&call.content) {
                drawn = drawn.diff(diff);
            }
            thread.call(drawn);
        }
        SessionUpdate::ToolCallUpdate(update) => {
            let fields = &update.fields;
            if is_todo(fields.raw_input.as_ref())
                || fields
                    .raw_output
                    .as_ref()
                    .is_some_and(|output| output["type"] == "Todo")
            {
                return;
            }
            let content = fields.content.as_deref().unwrap_or_default();
            // Grok states a call's title, kind and file change in its first
            // update; that refines the call, and only a status ends it.
            if fields.title.is_some() || fields.kind.is_some() || fields.locations.is_some() {
                let id = update.tool_call_id.0.to_string();
                let title = fields.title.clone().unwrap_or_default();
                let mut drawn =
                    Call::new(id, title.clone(), fields.kind.unwrap_or(ToolKind::Other))
                        .title(title);
                if let Some(input) = &fields.raw_input {
                    drawn = drawn.input(input);
                }
                for location in fields.locations.iter().flatten() {
                    drawn = drawn.path(location.path.to_string_lossy().into_owned());
                }
                for diff in diffs(content) {
                    drawn = drawn.diff(diff);
                }
                thread.call(drawn);
                if fields.status.is_none() {
                    return;
                }
            }
            let texts = content
                .iter()
                .filter_map(|item| match item {
                    ToolCallContent::Content(content) => match &content.content {
                        ContentBlock::Text(text) => Some(text.text.as_str()),
                        _ => None,
                    },
                    _ => None,
                })
                .collect::<Vec<_>>();
            let images = content
                .iter()
                .filter_map(|item| match item {
                    ToolCallContent::Content(content) => match &content.content {
                        ContentBlock::Image(_) => part(&content.content),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            let status = fields.status;
            // Grok answers its `ask_user_question` with the picked words as the
            // result's text, and its result names no question: a call that asked
            // one question takes them as its one answer, here or, for a call an
            // earlier page asked, once the pages are joined. How it writes the
            // answers to several questions is not known, so a call seen asking
            // several, or none, takes nothing and they stay in the output.
            let answers = if status == Some(ToolCallStatus::Completed)
                && matches!(
                    thread.questions_asked(&update.tool_call_id.0),
                    None | Some(1)
                )
                && !texts.is_empty()
            {
                vec![(AnswerKey::Only, texts.join("\n"))]
            } else {
                Vec::new()
            };
            thread.result(
                &update.tool_call_id.0,
                Outcome {
                    failed: status == Some(ToolCallStatus::Failed),
                    running: matches!(
                        status,
                        Some(ToolCallStatus::Pending | ToolCallStatus::InProgress) | None
                    ),
                    output: (!texts.is_empty()).then(|| texts.join("\n")),
                    images,
                    diffs: diffs(content),
                    answers,
                    background: None,
                },
            );
        }
        SessionUpdate::Plan(plan) => thread.plan(plan.entries.iter().map(|entry| Step {
            text: entry.content.clone(),
            status: match entry.status {
                PlanEntryStatus::InProgress => PlanEntryStatus::InProgress,
                PlanEntryStatus::Completed => PlanEntryStatus::Completed,
                _ => PlanEntryStatus::Pending,
            },
        })),
        _ => {}
    }
}

/// Grok's own record of its background work: `task_backgrounded` names the
/// call that moved a command there, `task_completed` with `is_backgrounded`
/// says how it ended (`exit_code`, `signal`, `explicitly_killed`, its start
/// and end times), and `subagent_spawned` and `subagent_finished` bracket a
/// subagent the agent did not wait on.
fn background(update: &Value, thread: &mut Thread) {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    match update["sessionUpdate"].as_str() {
        Some("task_backgrounded") => {
            if let Some(task) = update["task_id"].as_str() {
                let mut start = BackgroundStart::new(task);
                start.kind = Some(BackgroundKind::Command);
                start.description =
                    text(&update["description"]).or_else(|| text(&update["command"]));
                start.call = text(&update["tool_call_id"]);
                thread.background_started(start);
            }
        }
        Some("task_completed") => {
            let task = &update["task_snapshot"];
            if task["is_backgrounded"] != true {
                return;
            }
            let (Some(id), Some("bash")) = (task["task_id"].as_str(), task["kind"].as_str()) else {
                thread.skip("grok_background_end_unknown");
                return;
            };
            let exit_code = task["exit_code"].as_i64();
            let result = if task["explicitly_killed"] == true {
                BackgroundResult::Stopped
            } else if exit_code.is_some_and(|code| code != 0) || !task["signal"].is_null() {
                BackgroundResult::Failed
            } else {
                BackgroundResult::Ended
            };
            let mut end = BackgroundEnd::new(id, BackgroundKind::Command, result);
            end.exit_code = exit_code;
            end.duration_ms = epoch_ms(&task["end_time"])
                .zip(epoch_ms(&task["start_time"]))
                .and_then(|(ended, started)| ended.checked_sub(started));
            end.description = text(&task["description"]).or_else(|| text(&task["command"]));
            thread.background_end(end);
        }
        Some("subagent_spawned") => {
            if let Some(id) = update["subagent_id"].as_str() {
                let mut start = BackgroundStart::new(id);
                start.kind = Some(BackgroundKind::Subagent);
                start.description = text(&update["description"]);
                thread.background_started(start);
            }
        }
        Some("subagent_finished") if update["will_wake"] == true => {
            let Some(id) = update["subagent_id"].as_str() else {
                return;
            };
            let result = match update["status"].as_str() {
                Some("completed") => BackgroundResult::Ended,
                Some("failed" | "error") => BackgroundResult::Failed,
                Some("cancelled" | "canceled" | "killed" | "stopped") => BackgroundResult::Stopped,
                _ => {
                    thread.skip("grok_background_end_unknown");
                    return;
                }
            };
            let mut end = BackgroundEnd::new(id, BackgroundKind::Subagent, result);
            end.duration_ms = update["duration_ms"].as_u64();
            end.tool_uses = update["tool_calls"].as_u64();
            end.output = text(&update["output"]);
            thread.background_end(end);
        }
        _ => {}
    }
}

/// A Rust `SystemTime` as Grok writes it, `{"secs_since_epoch",
/// "nanos_since_epoch"}`, in Unix milliseconds.
fn epoch_ms(time: &Value) -> Option<u64> {
    let secs = time["secs_since_epoch"].as_u64()?;
    let nanos = time["nanos_since_epoch"].as_u64().unwrap_or(0);
    secs.checked_mul(1_000)?.checked_add(nanos / 1_000_000)
}

fn is_todo(input: Option<&Value>) -> bool {
    input.is_some_and(|input| input["variant"] == "TodoWrite")
}

fn part(block: &ContentBlock) -> Option<Part<'_>> {
    match block {
        ContentBlock::Text(text) => Some(Part::Text(&text.text)),
        ContentBlock::Image(image) => Some(Part::Image {
            data: &image.data,
            mime: &image.mime_type,
        }),
        ContentBlock::ResourceLink(link) => {
            link.uri
                .strip_prefix("file://")
                .map(|path| Part::ImagePath {
                    path: path.to_owned(),
                    mime: link.mime_type.clone(),
                })
        }
        _ => None,
    }
}

/// A file change Grok states as an ACP diff; an empty old side is a new
/// file, as Grok writes one.
fn diffs(content: &[ToolCallContent]) -> Vec<FileDiff> {
    content
        .iter()
        .filter_map(|item| match item {
            ToolCallContent::Diff(diff) => Some(FileDiff {
                path: diff.path.to_string_lossy().into_owned(),
                before: diff.old_text.clone().filter(|text| !text.is_empty()),
                after: diff.new_text.clone(),
            }),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn update(update: Value) -> Value {
        json!({"timestamp": 1793362760, "method": "session/update", "params": {"sessionId": "s", "update": update}})
    }

    fn ask(id: &str, questions: Value) -> Value {
        update(
            json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": "ask_user_question",
            "rawInput": {"questions": questions}, "_meta": {"x.ai/tool": {"version": 1, "name": "ask_user_question", "kind": "ask_user"}}}),
        )
    }

    /// The completed result Grok's native fixture records: the picked words alone.
    fn picked(id: &str) -> Value {
        update(
            json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed",
            "content": [{"type": "content", "content": {"type": "text", "text": "미리보기"}}]}),
        )
    }

    fn hide_marks(thread: Thread) -> Vec<Value> {
        let (updates, _) = thread.into_parts();
        updates
            .iter()
            .map(|update| serde_json::to_value(update).unwrap()["_meta"]["hide"].clone())
            .collect()
    }

    /// A one-question call answered on the next page, read with a thread of
    /// its own, still carries its answer, as the call's one answer; a call
    /// this page saw ask several questions takes nothing from the words.
    #[test]
    fn a_grok_answer_on_a_later_page_than_its_question_comes_as_the_calls_one_answer() {
        let one = json!([{"question": "배포 대상을 골라주세요", "options": [{"label": "미리보기"}, {"label": "운영"}], "multi_select": false}]);
        let mut asking = Thread::default();
        record(&ask("call-ask", one), &mut asking);
        assert!(hide_marks(asking)[0]["question"].is_array());
        let mut answering = Thread::default();
        record(&picked("call-ask"), &mut answering);
        assert_eq!(
            hide_marks(answering)[0]["answered"],
            json!([{"only": true, "answer": "미리보기"}])
        );

        let two = json!([
            {"question": "배포 대상?", "options": [{"label": "미리보기"}], "multi_select": false},
            {"question": "언제?", "options": [{"label": "지금"}], "multi_select": false}]);
        let mut both = Thread::default();
        record(&ask("call-two", two), &mut both);
        record(&picked("call-two"), &mut both);
        let marks = hide_marks(both);
        assert!(marks[1]["answers"].is_null() && marks[1]["answered"].is_null());
    }
}
