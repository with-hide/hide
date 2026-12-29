//! Gajae-Code's session files. Its records are Pi's and omp's, which
//! `thread/pi.rs` draws; what gjc 0.24.1 says otherwise is read here, so that
//! none of it is taken for theirs: who asked, its own tools' words, what the
//! operator answered, the several jobs one `task` call starts and how each ends.

use std::borrow::Cow;

use agent_client_protocol_schema::v1::ToolKind;
use hide_agent_adapter::HookDialect;
use serde_json::{Value, json};

use super::build::{
    AnswerKey, BackgroundEnd, BackgroundKind, BackgroundResult, BackgroundStart, Call, Thread,
};
use super::{Lines, Session, absolute, pi};

pub(super) const LINES: Lines = Lines {
    record,
    ..pi::LINES
};

fn record(record: &Value, session: &Session<'_>, thread: &mut Thread) {
    let message = &record["message"];
    if message["role"] == "user" && message["attribution"] == "agent" {
        // What gjc itself asks of the model, never the operator's words.
        return;
    }
    if record["type"] == "thinking_level_change" && record["thinkingLevel"] == "inherit" {
        // The level of the model's own, which this names none of.
        return thread.effort_unnamed();
    }
    if record["type"] == "custom_message" && record["customType"] == "async-result" {
        return async_results(record, thread);
    }
    pi::record(&in_pis_words(record), session, tool_call, thread);
    if message["role"] == "toolResult" {
        more_jobs(message, thread);
        answers(message, thread);
    }
}

/// What the operator answered an `ask` call, each under its question by its
/// place: its result holds the one question's answer itself, or `results` with
/// one for each. A choice gjc took by itself once its time to answer was over
/// (`timedOut`, which it says of a lone question only) is nobody's answer.
fn answers(message: &Value, thread: &mut Thread) {
    let details = &message["details"];
    let (Some(call), "ask", false) = (
        message["toolCallId"].as_str(),
        message["toolName"].as_str().unwrap_or_default(),
        details["timedOut"] == true,
    ) else {
        return;
    };
    let questions = match details["results"].as_array() {
        Some(results) => results.as_slice(),
        None => std::slice::from_ref(details),
    };
    let answered: Vec<_> = questions
        .iter()
        .enumerate()
        .filter_map(|(at, one)| {
            let picked = one["selectedOptions"].as_array().into_iter().flatten();
            // Typed words stand beside the picks of a question of several, and
            // a question back about the choices in place of any.
            let words: Vec<_> = picked
                .chain([&one["customInput"], &one["clarificationQuestion"]])
                .filter_map(Value::as_str)
                .collect();
            (!words.is_empty()).then(|| (AnswerKey::Index(at), words.join(", ")))
        })
        .collect();
    if !answered.is_empty() {
        thread.answers(call, &answered);
    }
}

/// `record` with the one tool whose result Pi's reader knows by another name.
fn in_pis_words(record: &Value) -> Cow<'_, Value> {
    if record["message"]["toolName"] != "todo_write" {
        return Cow::Borrowed(record);
    }
    let mut record = record.clone();
    record["message"]["toolName"] = json!("todo");
    Cow::Owned(record)
}

/// gjc's own tools by the kinds its ACP server gives them
/// (`modes/acp/acp-event-mapper.ts`), and the rest as Pi's.
fn tool_call(block: &Value, cwd: &str, thread: &mut Thread) {
    let (Some(id), Some(name)) = (block["id"].as_str(), block["name"].as_str()) else {
        return pi::tool_call(block, cwd, thread);
    };
    let arguments = &block["arguments"];
    let kind = match name {
        // The to-do list's result draws the plan (B5).
        "todo_write" => return,
        "bash" => {
            // A command names the folder it runs in where that is another.
            let folder = arguments["cwd"]
                .as_str()
                .filter(|folder| !folder.is_empty());
            let folder = folder.map_or_else(|| cwd.to_owned(), |folder| absolute(folder, cwd));
            return thread.call(
                Call::new(id, name, ToolKind::Execute)
                    .title(arguments["command"].as_str().unwrap_or_default())
                    .shell(HookDialect::Gjc)
                    .cwd(&folder)
                    .input(arguments),
            );
        }
        "edit" if arguments["edits"].is_array() => {
            let mut block = block.clone();
            for edit in block["arguments"]["edits"]
                .as_array_mut()
                .into_iter()
                .flatten()
            {
                for (theirs, pis) in [("old_text", "oldText"), ("new_text", "newText")] {
                    if let Some(side) = edit.get(theirs).cloned() {
                        edit[pis] = side;
                    }
                }
            }
            return pi::tool_call(&block, cwd, thread);
        }
        "eval" => ToolKind::Execute,
        "search" | "ast_grep" => ToolKind::Search,
        "web_search" => ToolKind::Fetch,
        _ => return pi::tool_call(block, cwd, thread),
    };
    let call = Call::new(id, name, kind);
    let call = match arguments["path"].as_str() {
        Some(path) => call.path(absolute(path, cwd)),
        None => call,
    };
    thread.call(call.input(arguments));
}

/// The jobs a `task` call started past the one its result names, which
/// `pi::record` told: one for each task, named by its place and the task's id
/// (`0-Alpha`).
fn more_jobs(message: &Value, thread: &mut Thread) {
    let details = &message["details"];
    let (Some(call), Some(first)) = (
        message["toolCallId"].as_str(),
        details["async"]["jobId"].as_str(),
    ) else {
        return;
    };
    if details["async"]["state"] != "running" || details["async"]["type"] != "task" {
        return;
    }
    let named = |task: &Value| {
        Some(format!(
            "{}-{}",
            task["index"].as_u64()?,
            task["id"].as_str()?
        ))
    };
    let mut jobs = details["progress"].as_array().into_iter().flatten();
    if jobs.next().and_then(named).as_deref() != Some(first) {
        return;
    }
    for job in jobs.filter_map(named) {
        let mut start = BackgroundStart::new(&job);
        start.kind = Some(BackgroundKind::Subagent);
        start.call = Some(call.to_owned());
        thread.background_started(start);
    }
}

/// How the background jobs of one message ended. gjc puts each job's own words
/// between marks, with `<`, `>`, `"` and `&` written as entities, and names no
/// job over them when one ended alone.
fn async_results(record: &Value, thread: &mut Thread) {
    let content = record["content"].as_str().unwrap_or_default();
    let blocks: Vec<&str> = content
        .split("<untrusted-content>")
        .skip(1)
        .map(|block| {
            block
                .split_once("</untrusted-content>")
                .map_or(block, |(words, _)| words)
        })
        .collect();
    let jobs = record["details"]["jobs"].as_array();
    let alone = jobs.is_some_and(|jobs| jobs.len() == 1);
    for job in jobs.into_iter().flatten() {
        let end = job["jobId"].as_str().and_then(|id| {
            let named = blocks.iter().find_map(|words| pi::job_section(words, id));
            let section = named.or_else(|| blocks.first().copied().filter(|_| alone))?;
            match job["type"].as_str()? {
                "bash" => Some(pi::command_end(id, section)),
                "task" => subagent_end(id, section),
                _ => None,
            }
        });
        let Some(mut end) = end else {
            thread.skip("gjc_background_end_unknown");
            continue;
        };
        end.duration_ms = job["durationMs"].as_u64();
        end.description = job["label"].as_str().map(str::to_owned);
        thread.background_end(end);
    }
}

/// A subagent's end by its status; its words are in a file beside the session.
fn subagent_end(id: &str, section: &str) -> Option<BackgroundEnd> {
    let (_, rest) = section.split_once("&lt;status&gt;")?;
    let (status, _) = rest.split_once("&lt;/status&gt;")?;
    let result = match status {
        "completed" => BackgroundResult::Ended,
        "failed" | "error" => BackgroundResult::Failed,
        "aborted" | "cancelled" | "canceled" => BackgroundResult::Stopped,
        _ => return None,
    };
    Some(BackgroundEnd::new(id, BackgroundKind::Subagent, result))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// What `lines` makes of `records` in a session of the folder `/r`.
    fn drawn(lines: &Lines, records: &[Value]) -> Vec<String> {
        let mut thread = Thread::new(true);
        let session = Session {
            header: &json!({"type": "session", "cwd": "/r"}),
            path: Path::new("/h/.x/agent/sessions/r/s.jsonl"),
        };
        for record in records {
            (lines.record)(record, &session, &mut thread);
        }
        let updates = thread.into_parts().0;
        updates
            .iter()
            .map(|update| serde_json::to_string(update).unwrap())
            .collect()
    }

    /// gjc's own words are read in gjc's records alone. The same words in a Pi or
    /// an omp record, where an extension may use them, stay what they were: a
    /// message is the operator's, a tool is drawn as one, and one job is started.
    #[test]
    fn gjcs_words_change_nothing_in_a_pi_or_an_omp_session() {
        let at = "2026-10-03T01:03:00.000Z";
        let records = [
            json!({"type":"message","id":"m1","timestamp":at,
                "message":{"role":"user","attribution":"agent","content":[{"type":"text","text":"go on"}]}}),
            json!({"type":"message","id":"m2","timestamp":at,
                "message":{"role":"assistant","stopReason":"toolUse","content":[
                    {"type":"toolCall","name":"todo_write","id":"c1","arguments":{"ops":[]}},
                    {"type":"toolCall","name":"eval","id":"c2","arguments":{"cells":[]}},
                    {"type":"toolCall","name":"web_search","id":"c3","arguments":{"query":"x"}},
                    {"type":"toolCall","name":"task","id":"c4","arguments":{}},
                    {"type":"toolCall","name":"bash","id":"c5","arguments":{"command":"ls","cwd":"sub"}}]}}),
            json!({"type":"message","id":"m3","timestamp":at,
                "message":{"role":"toolResult","toolCallId":"c4","toolName":"task","content":[],
                    "details":{"async":{"state":"running","jobId":"0-A","type":"task"},
                        "progress":[{"index":0,"id":"A"},{"index":1,"id":"B"}]}}}),
        ];
        let count = |updates: &[String], word: &str| {
            updates
                .iter()
                .filter(|update| update.contains(word))
                .count()
        };
        let pis = drawn(&pi::LINES, &records);
        assert_eq!(count(&pis, "go on"), 1, "{pis:#?}");
        assert_eq!(count(&pis, "todo_write"), 1, "{pis:#?}");
        assert_eq!(count(&pis, "1-B"), 0, "{pis:#?}");
        assert_eq!(count(&pis, r#""kind":"fetch""#), 0, "{pis:#?}");
        assert_eq!(count(&pis, r#""kind":"execute""#), 1, "{pis:#?}");
        assert_eq!(count(&pis, "/r/sub"), 0, "{pis:#?}");
        let gjcs = drawn(&LINES, &records);
        assert_eq!(count(&gjcs, "go on"), 0, "{gjcs:#?}");
        assert_eq!(count(&gjcs, "todo_write"), 0, "{gjcs:#?}");
        assert_eq!(count(&gjcs, "1-B"), 1, "{gjcs:#?}");
        assert_eq!(count(&gjcs, r#""kind":"fetch""#), 1, "{gjcs:#?}");
        // `eval` and the command, which says the folder it ran in.
        assert_eq!(count(&gjcs, r#""kind":"execute""#), 2, "{gjcs:#?}");
        assert_eq!(count(&gjcs, "/r/sub"), 1, "{gjcs:#?}");
    }

    /// The answers `records` leave under the questions of an `ask` call, or
    /// `None` when no update names any.
    fn answered(lines: &Lines, records: &[Value]) -> Option<Value> {
        let hide = |update: &String| {
            let update: Value = serde_json::from_str(update).unwrap();
            let hide = &update["_meta"]["hide"];
            [&hide["answers"], &hide["answered"]]
                .into_iter()
                .find(|marks| !marks.is_null())
                .cloned()
        };
        drawn(lines, records).iter().find_map(hide)
    }

    fn asks(questions: &[&str]) -> Value {
        let questions: Vec<_> = questions
            .iter()
            .map(|text| json!({"id":text,"question":text,"options":[{"label":"Iris"},{"label":"Rose"}]}))
            .collect();
        json!({"type":"message","id":"m1","timestamp":"2026-10-03T01:03:00.000Z",
            "message":{"role":"assistant","stopReason":"toolUse","content":[
                {"type":"toolCall","name":"ask","id":"q","arguments":{"questions":questions}}]}})
    }

    fn said(details: &Value) -> Value {
        json!({"type":"message","id":"m2","timestamp":"2026-10-03T01:03:00.000Z",
            "message":{"role":"toolResult","toolCallId":"q","toolName":"ask","isError":false,
                "content":[{"type":"text","text":"User selected: Iris"}],"details":details}})
    }

    #[test]
    fn a_question_keeps_the_answer_the_operator_gave() {
        let one = |details: Value| answered(&LINES, &[asks(&["Which?"]), said(&details)]);
        let of = |words: &str| Some(json!([words]));
        assert_eq!(one(json!({"selectedOptions":["Iris"]})), of("Iris"));
        assert_eq!(
            one(json!({"multi":true,"selectedOptions":["Iris","Rose"],"customInput":"a fern"})),
            of("Iris, Rose, a fern")
        );
        assert_eq!(
            one(json!({"selectedOptions":[],"customInput":"a fern"})),
            of("a fern")
        );
        assert_eq!(
            one(json!({"selectedOptions":[],"clarificationQuestion":"which smells?"})),
            of("which smells?")
        );
        // Nobody chose what gjc took when the time was over, nor in a question left.
        assert_eq!(
            one(json!({"selectedOptions":["Iris"],"timedOut":true})),
            None
        );
        assert_eq!(one(json!({"selectedOptions":[]})), None);

        let several = json!({"results":[{"id":"a","selectedOptions":["Rose"]},
            {"id":"b","selectedOptions":[]},{"id":"c","selectedOptions":[],"customInput":"later"}]});
        assert_eq!(
            answered(&LINES, &[asks(&["A?", "B?", "C?"]), said(&several)]),
            Some(json!(["Rose", null, "later"]))
        );
        // The question is on an earlier page.
        assert_eq!(
            answered(&LINES, &[said(&json!({"selectedOptions":["Iris"]}))]),
            Some(json!([{"index":0,"answer":"Iris"}]))
        );
        // omp's conversation stays as it was.
        let details = json!({"selectedOptions":["Iris"]});
        assert_eq!(
            answered(&pi::LINES, &[asks(&["Which?"]), said(&details)]),
            None
        );
    }

    /// The session gjc 0.24.1 wrote when a choice was made in its dialog.
    #[test]
    fn the_captured_answer_stands_under_its_question() {
        let text = include_str!("../../tests/fixtures/adapters/gjc-0.24.1/question.jsonl");
        let records: Vec<Value> = text
            .lines()
            .skip(1)
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(answered(&LINES, &records), Some(json!(["Red"])));
    }
}
