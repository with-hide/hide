//! Pi's session files, omp's and gjc's, which keep Pi's shape: a `session` record
//! naming the checkout, then `message` records whose `message.role` is
//! `user`, `assistant` (text, thinking and `toolCall` blocks) or
//! `toolResult` (the call's id, its tool's name, its content and `details`).
//! omp keeps an image's bytes beside its sessions and records a
//! `blob:sha256:<hash>` reference instead (`~/.omp/agent/blobs`), and hands
//! the agent the end of its background jobs in an `async-result` custom
//! message. Titles and kinds follow pi-acp (D-04).

use std::path::Path;

use agent_client_protocol_schema::v1::{PlanEntryStatus, ToolKind};
use hide_agent_adapter::HookDialect;
use serde_json::Value;

use super::build::{
    BackgroundEnd, BackgroundKind, BackgroundResult, BackgroundStart, Call, FileDiff, Origin,
    Outcome, Part, Step, Thread, TurnCut,
};
use super::{Lines, Session, absolute};

pub(super) const LINES: Lines = Lines {
    header: Some(|record| record["type"] == "session"),
    record,
    may_start_page: |_| true,
};

fn record(record: &Value, session: &Session<'_>, thread: &mut Thread) {
    if record["type"] == "custom_message" {
        if record["customType"] == "async-result" {
            async_results(record, thread);
        } else {
            thread.skip("program_notice");
        }
        return;
    }
    // Where Pi or omp compacted; its summary stays out.
    if crate::pi::pi_compaction(record) {
        thread.compacted();
        return;
    }
    // A change of the model or the thinking level is written when it is
    // made, before any reply runs with it.
    match record["type"].as_str() {
        Some("custom") => thread.skip("program_notice"),
        // Pi names the provider and the model apart; omp names them as one
        // `provider/model` (omp 18.7.0, `google/gemini-3.1-pro-preview`).
        Some("model_change") => match record["model"].as_str() {
            Some(model) => thread.named_model(model),
            None => name_model(&record["provider"], &record["modelId"], thread),
        },
        Some("thinking_level_change") => match record["thinkingLevel"].as_str() {
            // gjc's word for the level of the model's own, which names none.
            Some("inherit") | None => thread.effort_unnamed(),
            Some(level) => thread.named_effort(level),
        },
        _ => {}
    }
    if record["type"] != "message" {
        return;
    }
    let message = &record["message"];
    // Each reply names the model that wrote it and its thinking level.
    if message["role"] == "assistant" {
        name_model(&message["provider"], &message["model"], thread);
        if let Some(level) = message["thinkingLevel"].as_str() {
            thread.named_effort(level);
        }
    }
    let id = record["id"].as_str();
    let cwd = session.header["cwd"].as_str().unwrap_or_default();
    match (message["role"].as_str(), &message["content"]) {
        // What gjc itself asks of the model, never the operator's words.
        (Some("user"), _) if message["attribution"] == "agent" => {}
        (Some("user"), Value::String(text)) => {
            thread.user(id, Origin::Operator, [Part::Text(text)])
        }
        (Some("user"), Value::Array(blocks)) => {
            let parts = blocks
                .iter()
                .filter_map(|block| part(block, session.path))
                .collect::<Vec<_>>();
            thread.user(id, Origin::Operator, parts);
        }
        (Some("assistant"), Value::Array(blocks)) => {
            for block in blocks {
                match block["type"].as_str() {
                    Some("text") => {
                        thread.agent(id, Part::Text(block["text"].as_str().unwrap_or_default()))
                    }
                    Some("thinking") => {
                        thread.thought(id, block["thinking"].as_str().unwrap_or_default())
                    }
                    Some("toolCall") => tool_call(block, cwd, thread),
                    _ => thread.skip("pi_block_unknown"),
                }
            }
            reply_end(message, id, thread);
        }
        (Some("toolResult"), Value::Array(blocks)) => result(message, blocks, session, thread),
        (Some("user" | "assistant" | "toolResult"), _) => thread.unreadable("pi_message_shape"),
        (Some("custom"), _) => thread.skip("program_notice"),
        // Bash runs the operator typed and compaction summaries are
        // not the conversation drawn here.
        _ => {}
    }
}

/// Where a reply says its turn was cut short. Pi marks a turn the operator
/// stopped with `stopReason` `aborted`, and one the provider failed with
/// `error`, its text in `errorMessage`; Pi records no usage limit as its own
/// kind, so its limit reads as the error it is written as, and Pi 1.0.4
/// writes a stop during a call as `error` too ("This operation was
/// aborted"), read as it wrote it. omp 18.7.0 also writes `errorId`, whose
/// flags say why, and a reply that has one is read by them alone: the
/// operator's interrupt is the stop, a usage limit the limit, its own silent
/// abort (a step it ended itself, `__omp.silent_abort__`) and any other abort
/// no turn's end, and any other error the error. A reply Pi retried has more
/// of the agent's after it, which a screen reads as a turn that went on.
fn reply_end(message: &Value, id: Option<&str>, thread: &mut Thread) {
    // omp's `errorId` flags, as its 18.7.0 error classes number them.
    const OMP_USAGE_LIMIT: u64 = 1 << 19;
    const OMP_SILENT_ABORT: u64 = 1 << 25;
    const OMP_USER_INTERRUPT: u64 = 1 << 26;
    let stop = message["stopReason"].as_str();
    let cut = match message["errorId"].as_u64() {
        Some(flags) if flags & OMP_SILENT_ABORT != 0 => return,
        Some(flags) if flags & OMP_USER_INTERRUPT != 0 => TurnCut::Interrupted,
        Some(flags) if flags & OMP_USAGE_LIMIT != 0 => TurnCut::Limit,
        Some(_) if stop == Some("error") => TurnCut::Error,
        Some(_) => return,
        None => match stop {
            Some("aborted") => TurnCut::Interrupted,
            Some("error") => TurnCut::Error,
            _ => return,
        },
    };
    let record = id.map_or_else(|| message["timestamp"].to_string(), str::to_owned);
    thread.turn_cut(cut, &record);
}

/// The section mark omp writes before each job's result:
/// `── Job <id> (<label>) ──`.
const JOB_MARK: &str = "\u{2500}\u{2500} Job ";

/// The model Pi names as `provider/model`, the name its `/model` takes and
/// its model list gives; a model with no provider is named alone.
fn name_model(provider: &Value, model: &Value, thread: &mut Thread) {
    let Some(model) = model.as_str() else {
        thread.model_unnamed();
        return;
    };
    match provider.as_str().filter(|provider| !provider.is_empty()) {
        Some(provider) => thread.named_model(&format!("{provider}/{model}")),
        None => thread.named_model(model),
    }
}

/// omp's delivery of background jobs that ended: `details.jobs` names each
/// one (`jobId`, `type` `bash` or `task`, `label`, `durationMs`) and the
/// content holds each one's result under its mark. A command says how it
/// failed on its section's last line, after its output (`Command exited with
/// code N`, `Command timed out`, `Command aborted`), and says nothing when it
/// succeeded; a subagent's
/// `<task-result status="…">` holds its `<output>`.
fn async_results(record: &Value, thread: &mut Thread) {
    let content = record["content"].as_str().unwrap_or_default();
    let jobs = record["details"]["jobs"].as_array();
    let alone = jobs.is_some_and(|jobs| jobs.len() == 1);
    for job in jobs.into_iter().flatten() {
        let Some(id) = job["jobId"].as_str() else {
            thread.skip("omp_background_end_unknown");
            continue;
        };
        let section = job_section(content, id)
            // gjc marks no section when one job ended alone.
            .or_else(|| alone.then(|| untrusted(content)).flatten());
        let mut end = match (job["type"].as_str(), section) {
            (Some("bash"), Some(section)) => command_end(id, section),
            (Some("task"), Some(section)) => match subagent_end(id, section) {
                Some(end) => end,
                None => {
                    thread.skip("omp_background_end_unknown");
                    continue;
                }
            },
            _ => {
                thread.skip("omp_background_end_unknown");
                continue;
            }
        };
        end.duration_ms = job["durationMs"].as_u64();
        end.description = job["label"].as_str().map(str::to_owned);
        thread.background_end(end);
    }
}

/// The text under job `id`'s mark, up to the next mark.
fn job_section<'a>(content: &'a str, id: &str) -> Option<&'a str> {
    content.split(JOB_MARK).skip(1).find_map(|section| {
        let rest = section.strip_prefix(id)?;
        rest.starts_with([' ', '\n']).then_some(rest)
    })
}

/// What gjc 0.24.1 puts between its marks around a job's own words, with
/// `<`, `>`, `"` and `&` written as entities.
fn untrusted(content: &str) -> Option<&str> {
    let (_, rest) = content.split_once("<untrusted-content>")?;
    Some(rest.split_once("</untrusted-content>")?.0)
}

fn command_end(id: &str, section: &str) -> BackgroundEnd {
    let last = section
        .lines()
        .map(str::trim)
        .rfind(|line| {
            !line.is_empty()
                && !matches!(
                    *line,
                    "</system-notice>" | "</untrusted-content>" | "<untrusted-content>"
                )
        })
        .unwrap_or_default();
    let exit_code = last
        .strip_prefix("Command exited with code ")
        .and_then(|code| code.trim_end_matches('.').parse::<i64>().ok());
    let result = if last.starts_with("Command aborted") {
        BackgroundResult::Stopped
    } else if exit_code.is_some() || last.starts_with("Command timed out") {
        BackgroundResult::Failed
    } else {
        BackgroundResult::Ended
    };
    let mut end = BackgroundEnd::new(id, BackgroundKind::Command, result);
    end.exit_code = exit_code;
    end
}

fn subagent_end(id: &str, section: &str) -> Option<BackgroundEnd> {
    // gjc 0.24.1 names the status in a tag of its own, written as entities,
    // and the subagent's words in a file beside the session.
    let gjc = || {
        let (_, rest) = section.split_once("&lt;status&gt;")?;
        Some(rest.split_once("&lt;/status&gt;")?.0)
    };
    let (tag, status) = match section.split_once("<task-result ") {
        Some((_, tag)) => (tag, tag.split_once("status=\"")?.1.split_once('"')?.0),
        None => ("", gjc()?),
    };
    let result = match status {
        "completed" => BackgroundResult::Ended,
        "failed" | "error" => BackgroundResult::Failed,
        "aborted" | "cancelled" | "canceled" => BackgroundResult::Stopped,
        _ => return None,
    };
    let mut end = BackgroundEnd::new(id, BackgroundKind::Subagent, result);
    end.output = tag
        .split_once("<output>")
        .and_then(|(_, rest)| rest.split_once("</output>"))
        .map(|(output, _)| output.trim().to_owned());
    Some(end)
}

/// A message block as a thread part. Pi names an attached file in an empty
/// `<file name="…"></file>` wrapper before the operator's words; the image
/// block itself shows the file.
fn part<'a>(block: &'a Value, session_path: &Path) -> Option<Part<'a>> {
    match block["type"].as_str()? {
        "text" => {
            let text = block["text"].as_str()?;
            Some(Part::Text(strip_file_wrappers(text)))
        }
        "image" => image(block, session_path),
        _ => None,
    }
}

fn strip_file_wrappers(mut text: &str) -> &str {
    while let Some(rest) = text.strip_prefix("<file name=\"") {
        let Some(end) = rest.find("\"></file>") else {
            break;
        };
        text = rest[end + "\"></file>".len()..].trim_start_matches('\n');
    }
    text
}

fn image<'a>(block: &'a Value, session_path: &Path) -> Option<Part<'a>> {
    let data = block["data"].as_str()?;
    let mime = block["mimeType"].as_str()?;
    match data.strip_prefix("blob:sha256:") {
        Some(hash) => blob(session_path, hash).map(|path| Part::ImagePath {
            path,
            mime: Some(mime.to_owned()),
        }),
        None => Some(Part::Image { data, mime }),
    }
}

/// omp's blob file for `hash`: `<agent folder>/blobs/<hash>`, the agent
/// folder holding `sessions/<checkout>/<session file>`.
fn blob(session_path: &Path, hash: &str) -> Option<String> {
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let agent = session_path.ancestors().nth(3)?;
    Some(agent.join("blobs").join(hash).to_str()?.to_owned())
}

fn tool_call(block: &Value, cwd: &str, thread: &mut Thread) {
    let (Some(id), Some(name)) = (block["id"].as_str(), block["name"].as_str()) else {
        thread.unreadable("pi_tool_shape");
        return;
    };
    let arguments = &block["arguments"];
    let path = arguments["path"].as_str().map(|path| absolute(path, cwd));
    let shown = arguments["path"].as_str().unwrap_or_default();
    let call = match name {
        // The to-do list's result draws the plan (B5).
        "todo" | "todo_write" => return,
        "bash" => Call::new(id, name, ToolKind::Execute)
            .title(arguments["command"].as_str().unwrap_or_default())
            .shell(HookDialect::Pi)
            .cwd(cwd),
        "read" => Call::new(id, name, ToolKind::Read).title(format!("Read {shown}")),
        "write" => {
            let mut call = Call::new(id, name, ToolKind::Edit).title(format!("Write {shown}"));
            if let (Some(path), Some(content)) = (&path, arguments["content"].as_str()) {
                call = call.diff(FileDiff {
                    path: path.clone(),
                    before: None,
                    after: content.to_owned(),
                });
            }
            call
        }
        "edit" => {
            let mut call = Call::new(id, name, ToolKind::Edit).title(match shown {
                "" => "Edit".to_owned(),
                shown => format!("Edit {shown}"),
            });
            // Pi states each replacement; omp's patch is drawn from the
            // file sides its result reports.
            for edit in arguments["edits"].as_array().into_iter().flatten() {
                // gjc's words for the two sides are `old_text` and `new_text`.
                let side = |pi: &str, gjc: &str| edit[pi].as_str().or(edit[gjc].as_str());
                if let (Some(path), Some(before), Some(after)) = (
                    &path,
                    side("oldText", "old_text"),
                    side("newText", "new_text"),
                ) {
                    call = call.diff(FileDiff {
                        path: path.clone(),
                        before: Some(before.to_owned()),
                        after: after.to_owned(),
                    });
                }
            }
            call
        }
        "grep" | "search" | "find" | "glob" | "ls" => Call::new(id, name, ToolKind::Search),
        _ => Call::new(id, name, ToolKind::Other),
    };
    let call = match path {
        Some(path) => call.path(path),
        None => call,
    };
    thread.call(call.input(arguments));
}

fn result(message: &Value, blocks: &[Value], session: &Session<'_>, thread: &mut Thread) {
    let Some(id) = message["toolCallId"].as_str() else {
        thread.unreadable("pi_tool_shape");
        return;
    };
    let tool = message["toolName"].as_str().unwrap_or_default();
    let details = &message["details"];
    if matches!(tool, "todo" | "todo_write") {
        thread.plan(todos(details));
        return;
    }
    // omp's call that started a background job names it and its type
    // (`bash`, `task`).
    if details["async"]["state"] == "running"
        && let Some(job) = details["async"]["jobId"].as_str()
    {
        let kind = match details["async"]["type"].as_str() {
            Some("bash") => Some(BackgroundKind::Command),
            Some("task") => Some(BackgroundKind::Subagent),
            _ => None,
        };
        for job in jobs_of(details, job) {
            let mut start = BackgroundStart::new(&job);
            start.kind = kind;
            start.call = Some(id.to_owned());
            thread.background_started(start);
        }
    }
    let failed = message["isError"] == true;
    let mut outcome = Outcome {
        failed,
        ..Outcome::default()
    };
    let mut texts = Vec::new();
    for block in blocks {
        match block["type"].as_str() {
            Some("text") => texts.push(block["text"].as_str().unwrap_or_default()),
            Some("image") => outcome.images.extend(image(block, session.path)),
            _ => {}
        }
    }
    // A file change shows its diff; its result text only confirms it.
    if !matches!(tool, "edit" | "write") || failed {
        outcome.output = Some(texts.join("\n"));
    }
    if let (Some(path), Some(before), Some(after)) = (
        details["path"].as_str(),
        details["oldText"].as_str(),
        details["newText"].as_str(),
    ) {
        outcome.diffs.push(FileDiff {
            path: path.to_owned(),
            before: Some(before.to_owned()),
            after: after.to_owned(),
        });
    }
    thread.result(id, outcome);
}

/// The jobs one call started, `first` the one its result names. gjc 0.24.1
/// starts one for each task of a `task` call and names the first alone; each
/// is named by its place and its task's id (`0-Alpha`).
fn jobs_of(details: &Value, first: &str) -> Vec<String> {
    let named: Vec<String> = details["progress"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|task| {
            Some(format!(
                "{}-{}",
                task["index"].as_u64()?,
                task["id"].as_str()?
            ))
        })
        .collect();
    if named.first().is_some_and(|job| job == first) {
        named
    } else {
        vec![first.to_owned()]
    }
}

/// omp's to-do list as its result reports it: phases of tasks.
fn todos(details: &Value) -> Vec<Step> {
    details["phases"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|phase| phase["tasks"].as_array().into_iter().flatten())
        .map(|task| Step {
            text: task["content"].as_str().unwrap_or_default().to_owned(),
            status: match task["status"].as_str() {
                Some("in_progress") => PlanEntryStatus::InProgress,
                Some("completed" | "done") => PlanEntryStatus::Completed,
                _ => PlanEntryStatus::Pending,
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attachment_wrapper_is_not_the_operators_words() {
        assert_eq!(
            strip_file_wrappers("<file name=\"/work/app/mock.png\"></file>\n이거 봐"),
            "이거 봐"
        );
        assert_eq!(
            strip_file_wrappers("<file name=\"x\">kept</file>"),
            "<file name=\"x\">kept</file>"
        );
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "the fixture spells paths with the system's separator, and Hide takes and answers `/`"
    )]
    fn an_omp_blob_is_named_beside_its_sessions() {
        let session = Path::new("/work/home/.omp/agent/sessions/-work-app/1_abc.jsonl");
        let hash = "3203ebae6246af7400f28a78c7ae071feb6735f393367ce13a1c6bceb3c5822c";
        let expected = Path::new("/work/home/.omp/agent/blobs").join(hash);
        assert_eq!(blob(session, hash).as_deref(), expected.to_str());
        assert_eq!(blob(session, "../../etc/passwd"), None);
    }
}
