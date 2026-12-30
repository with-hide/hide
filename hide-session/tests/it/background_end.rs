//! Where an agent's background work ended, drawn as one line of its
//! conversation (`_meta.hide.background_end`). Each agent's sample is cut
//! from real session records of that agent, its paths and words redacted
//! (`tests/fixtures/thread/background-end/README.md`); the expected values
//! are what those records say, read by eye, never the reader's output.
//! Where the work started is its own mark (`_meta.hide.background_start`),
//! which a screen joins to the end over every page it holds, so each test
//! also reads the end on a page that begins after its start.

use std::path::{Path, PathBuf};

use hide_agent_adapter::ADAPTERS;
use hide_session::thread::{ThreadCursor, read_thread, read_thread_from};
use hide_session::{Accounts, Agent, SessionReadScope};
use serde_json::{Value, json};

/// The fixtures' checkout, replaced by a real folder when a sample is laid out.
const CHECKOUT: &str = "/work/app";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/thread/background-end")
}

/// One agent's sample, laid out in a home of its own.
struct Placed {
    _home: tempfile::TempDir,
    home: PathBuf,
    path: PathBuf,
    scope: SessionReadScope,
}

impl Placed {
    /// The sample at `fixture`, put at `at` (relative to the home), for the
    /// session `id`.
    fn new(fixture: &str, at: &str, id: &str) -> Self {
        Self::files(&[(fixture, at)], id, |_| String::new())
    }

    /// The files `files` (each a fixture and where it goes relative to the
    /// home, after `{group}`, which `group` names from the checkout, is
    /// replaced), the first being the session read, for the session `id`.
    fn files(files: &[(&str, &str)], id: &str, group: impl Fn(&Path) -> String) -> Self {
        let home = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(home.path()).unwrap();
        let cwd = root.join("app");
        std::fs::create_dir(&cwd).unwrap();
        let native = serde_json::to_string(cwd.to_str().unwrap()).unwrap();
        let group = group(&cwd);
        let mut paths = files.iter().map(|(fixture, at)| {
            let text = std::fs::read_to_string(fixtures().join(fixture)).unwrap();
            let path = root.join(at.replace("{group}", &group));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text.replace(CHECKOUT, &native[1..native.len() - 1])).unwrap();
            path
        });
        let path = paths.next().unwrap();
        paths.for_each(drop);
        Self {
            _home: home,
            home: root,
            path,
            scope: SessionReadScope {
                id: id.to_owned(),
                cwd: cwd.to_str().unwrap().to_owned(),
            },
        }
    }

    /// agy's index row for conversation `id`, which proves its checkout.
    fn agy_index(self, id: &str) -> Self {
        let folder = self.home.join(".gemini/antigravity-cli");
        std::fs::create_dir_all(folder.join("conversations")).unwrap();
        std::fs::write(folder.join("conversations").join(format!("{id}.db")), b"").unwrap();
        let index = rusqlite::Connection::open(folder.join("conversation_summaries.db")).unwrap();
        index
            .execute_batch(
                &std::fs::read_to_string(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("tests/fixtures/adapters/antigravity-1.3.6/summaries.sql"),
                )
                .unwrap(),
            )
            .unwrap();
        let wire = hide_platform::path::to_wire(Path::new(&self.scope.cwd)).unwrap();
        let slash = if wire.starts_with('/') { "" } else { "/" };
        let uri = format!("file://{slash}{}", wire.replace(' ', "%20"));
        index
            .execute(
                "INSERT INTO conversation_summaries (conversation_id, title, last_modified_time, \
                 workspace_uris, parent_conversation_id, last_user_input_time, app_data_dir) \
                 VALUES (?1, 'sample', ?3, ?2, '', ?3, 'antigravity-cli')",
                rusqlite::params![id, json!([uri]).to_string(), "2026-11-28 14:28:26+00:00"],
            )
            .unwrap();
        self
    }

    /// The session's every update as JSON, read as `agent`'s.
    fn updates(&self, agent: Agent) -> Vec<Value> {
        let page = read_thread(
            &Accounts::new(&self.home),
            agent,
            Some(&self.path),
            &self.scope,
            None,
        )
        .unwrap();
        assert!(page.before.is_none(), "the sample is one page");
        page.updates
            .iter()
            .map(|update| serde_json::to_value(update).unwrap())
            .collect()
    }

    /// The updates of the page that begins at the session file's line
    /// `line` (counted from 0), as a page that starts there reads it.
    fn updates_from(&self, agent: Agent, line: usize) -> Vec<Value> {
        let accounts = Accounts::new(&self.home);
        let newest = read_thread(&accounts, agent, Some(&self.path), &self.scope, None).unwrap();
        let text = std::fs::read_to_string(&self.path).unwrap();
        let position = text
            .split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum::<usize>();
        let mut cursor = serde_json::to_value(&newest.start).unwrap();
        cursor["position"] = json!(position);
        let cursor: ThreadCursor = serde_json::from_value(cursor).unwrap();
        read_thread_from(&accounts, agent, Some(&self.path), &self.scope, &cursor)
            .unwrap()
            .updates
            .iter()
            .map(|update| serde_json::to_value(update).unwrap())
            .collect()
    }
}

/// Each start mark as `[id, background_start, at_ms]`; no screen draws one.
fn starts(updates: &[Value]) -> Vec<Value> {
    updates
        .iter()
        .filter(|update| update["_meta"]["hide"].get("background_start").is_some())
        .map(|update| {
            assert_eq!(update["sessionUpdate"], "tool_call_update", "{update}");
            json!([
                update["toolCallId"],
                update["_meta"]["hide"]["background_start"],
                update["_meta"]["hide"]["at_ms"],
            ])
        })
        .collect()
}

/// The end lines alone, as `ends` states each.
fn lines(updates: &[Value]) -> Vec<Value> {
    ends(updates).into_iter().map(|(line, _)| line).collect()
}

/// Each end line as `[id, status, background_end, at_ms, content]`, and
/// what follows it in the thread.
fn ends(updates: &[Value]) -> Vec<(Value, Option<&Value>)> {
    updates
        .iter()
        .enumerate()
        .filter(|(_, update)| update["_meta"]["hide"].get("background_end").is_some())
        .map(|(at, update)| {
            let line = json!([
                update["toolCallId"],
                update["status"],
                update["_meta"]["hide"]["background_end"],
                update["_meta"]["hide"]["at_ms"],
                update["content"][0]["content"]["text"],
            ]);
            (line, updates.get(at + 1))
        })
        .collect()
}

fn claude() -> Placed {
    claude_of("2.1.332", "0b9d1c3e-5a2f-4c7d-9e11-2b6f8a4d7c35")
}

/// The sample of Claude Code `version`, its session `id`.
fn claude_of(version: &str, id: &str) -> Placed {
    Placed::new(
        &format!("claude-{version}/projects/-work-app/{id}.jsonl"),
        &format!(".claude/projects/-work-app/{id}.jsonl"),
        id,
    )
}

/// Claude Code 2.1.332: a command that failed while the agent worked, one
/// a new process found unfinished, a subagent, a monitor and a command that
/// ended while the agent rested. Each line stands where Claude Code handed
/// the end to the agent, right above the words it then wrote, never at the
/// queue's `enqueue` record; a stopped one says so with no exit code, and
/// the subagent carries what it handed back.
#[test]
fn claude_code_draws_each_end_where_it_hands_it_to_the_agent() {
    let updates = claude().updates(Agent::Claude);
    let ends = ends(&updates);
    let lines = ends
        .iter()
        .map(|(line, _)| line.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        lines,
        [
            json!(["bg:b0wlj5i7x", "failed", {"kind": "command", "result": "failed", "exit_code": 255,
                "description": "Wait for the mini build to finish", "call": "toolu_01Be27ihxeDNCRUsopdxvFiT"},
                1795657893390_u64 /* 2026-11-26T01:51:33.390Z */, null]),
            json!(["bg:bnuhsj785", "completed", {"kind": "command", "result": "stopped",
                "call": "toolu_01NnsUbKS584ck8diLy4PCah"}, 1796009952136_u64 /* 2026-11-30T03:39:12.136Z */, null]),
            json!(["bg:a05394b7a69580966", "completed", {"kind": "subagent", "result": "ended",
                "description": "Verify external issue states", "call": "toolu_0149wngV9v7gX7WkfG4vX5u6",
                "duration_ms": 369_651, "tool_uses": 71}, 1796047315729_u64 /* 2026-11-30T14:01:55.729Z */,
                "All 23 issues read. 4 are fixed on main and 2 need a reply; the rest are open with no change."]),
            json!(["bg:buchay083", "completed", {"kind": "monitor", "result": "ended",
                "description": "live notice check: notices, stop steps, failures",
                "call": "toolu_01Wa6ka8X2TLbA9pyYmy3V5F"}, 1796048685843_u64 /* 2026-11-30T14:24:45.843Z */, null]),
            json!(["bg:b1xhbocol", "completed", {"kind": "command", "result": "ended", "exit_code": 0,
                "description": "Run doc checks, the scripts test suite and actionlint",
                "call": "toolu_01TgxeUg9VcgdPRUt5LFPxiK"}, 1796049975366_u64 /* 2026-11-30T14:46:15.366Z */, null]),
        ]
    );
    // Every end the agent went on from is right above its next words.
    for (line, next) in &ends {
        if line[0] == "bg:bnuhsj785" {
            continue;
        }
        assert_eq!(
            next.map(|next| &next["sessionUpdate"]),
            Some(&json!("agent_message_chunk")),
            "{line}"
        );
    }
    // The notification is never drawn as the operator's words.
    assert!(
        updates
            .iter()
            .all(|update| update["sessionUpdate"] != "user_message_chunk"),
        "{updates:#?}"
    );
}

/// Only a record that is a notification draws an end: the operator's words
/// that quote one draw none, and neither does `Agent "…" is waiting on its
/// own background work`, which Claude Code writes with a completed status
/// while the subagent has not ended (its wording as Claude Code writes it,
/// in the shape of the sample's records).
#[test]
fn claude_code_draws_no_end_for_quoted_words_or_a_subagent_still_waiting() {
    let id = "0b9d1c3e-5a2f-4c7d-9e11-2b6f8a4d7c35";
    let notice = |status: &str, summary: &str| {
        format!(
            "<task-notification>\n<task-id>a1</task-id>\n<tool-use-id>toolu_1</tool-use-id>\n<status>{status}</status>\n<summary>{summary}</summary>\n</task-notification>"
        )
    };
    let placed = Placed::new(
        &format!("claude-2.1.332/projects/-work-app/{id}.jsonl"),
        &format!(".claude/projects/-work-app/{id}.jsonl"),
        id,
    );
    let cwd = placed.scope.cwd.clone();
    let record = |uuid: &str, at: &str, text: String, origin: Value| {
        json!({"type": "user", "uuid": uuid, "timestamp": at, "isSidechain": false, "sessionId": id,
            "cwd": cwd, "version": "2.1.332", "origin": origin,
            "message": {"role": "user", "content": text}})
        .to_string()
    };
    let quoted = record(
        "u1",
        "2026-11-30T03:39:12.136Z",
        format!(
            "이 알림이 왜 왔어?\n{}",
            notice(
                "failed",
                "Background command \"Build\" failed with exit code 1"
            )
        ),
        Value::Null,
    );
    let waiting = record(
        "u2",
        "2026-11-30T03:40:12.136Z",
        notice(
            "completed",
            "Agent \"Review\" is waiting on its own background work",
        ),
        json!({"kind": "task-notification"}),
    );
    std::fs::write(&placed.path, format!("{quoted}\n{waiting}\n")).unwrap();
    let updates = placed.updates(Agent::Claude);
    assert!(lines(&updates).is_empty(), "{updates:#?}");
    // The quoting words stay the operator's.
    assert!(
        updates
            .iter()
            .any(|update| update["sessionUpdate"] == "user_message_chunk"),
        "{updates:#?}"
    );
}

/// The operator's stop from `/tasks`, as Claude Code 2.1.333 writes it: the
/// notification's summary, `Task "<description>" was stopped by the user`,
/// names no kind, so the end leaves it out and the screen takes it from the
/// start, which the call's result marks (`Command running in background with
/// ID`, read as the wait reads it). Read from a page after the start, the end
/// is the same. The records take the sample's shape with the task, call,
/// status and summary of the verifier's live run on 2.1.333.
#[test]
fn claude_code_draws_the_operators_stop_with_its_kind_from_where_it_started() {
    let id = "0b9d1c3e-5a2f-4c7d-9e11-2b6f8a4d7c35";
    let placed = Placed::new(
        &format!("claude-2.1.332/projects/-work-app/{id}.jsonl"),
        &format!(".claude/projects/-work-app/{id}.jsonl"),
        id,
    );
    let cwd = placed.scope.cwd.clone();
    let call = "toolu_01M2fSszGiWS8aBtArNoXnug";
    let base = |uuid: &str, at: &str| {
        json!({"uuid": uuid, "timestamp": at, "isSidechain": false, "sessionId": id, "cwd": cwd,
            "version": "2.1.333"})
    };
    let with = |mut record: Value, fields: Value| {
        for (key, value) in fields.as_object().unwrap() {
            record[key] = value.clone();
        }
        record.to_string()
    };
    let said = |uuid: &str, at: &str, message: &str, text: &str| {
        with(
            base(uuid, at),
            json!({"type": "assistant", "message": {"id": message, "role": "assistant",
            "type": "message", "content": [{"type": "text", "text": text}]}}),
        )
    };
    let records = [
        with(
            base("r1", "2026-12-01T02:20:00.000Z"),
            json!({"type": "assistant", "message": {"id": "msg_1",
            "role": "assistant", "type": "message", "content": [{"type": "tool_use", "id": call, "name": "Bash",
            "input": {"command": "sleep 900", "description": "Manual stop target", "run_in_background": true}}]}}),
        ),
        with(
            base("r2", "2026-12-01T02:20:01.000Z"),
            json!({"type": "user", "toolUseResult": {"backgroundTaskId": "b4m2b997t"},
            "message": {"role": "user", "content": [{"tool_use_id": call, "type": "tool_result", "is_error": false,
            "content": "Command running in background with ID: b4m2b997t. Output is being written to: /tmp/claude/tasks/b4m2b997t.output."}]}}),
        ),
        said("r3", "2026-12-01T02:20:02.000Z", "msg_2", "waiting"),
        with(
            base("r4", "2026-12-01T02:21:00.000Z"),
            json!({"type": "attachment", "attachment": {"type": "queued_command",
            "prompt": format!("<task-notification>\n<task-id>b4m2b997t</task-id>\n<tool-use-id>{call}</tool-use-id>\n<output-file>/tmp/claude/tasks/b4m2b997t.output</output-file>\n<status>killed</status>\n<summary>Task \"Manual stop target\" was stopped by the user</summary>\n</task-notification>"),
            "commandMode": "task-notification", "origin": {"kind": "task-notification", "producer": "session-task"}}}),
        ),
        said("r5", "2026-12-01T02:21:01.000Z", "msg_3", "hello"),
    ];
    std::fs::write(&placed.path, records.join("\n") + "\n").unwrap();
    let end = json!(["bg:b4m2b997t", "completed", {"result": "stopped", "description": "Manual stop target",
        "call": call}, 1796091660000_u64 /* 2026-12-01T02:21:00Z */, null]);
    let updates = placed.updates(Agent::Claude);
    let ends = ends(&updates);
    assert_eq!(
        ends.iter().map(|(line, _)| line).collect::<Vec<_>>(),
        [&end]
    );
    assert_eq!(
        ends[0].1.map(|next| &next["sessionUpdate"]),
        Some(&json!("agent_message_chunk"))
    );
    assert_eq!(
        starts(&updates),
        [json!(["bg:b4m2b997t", {"kind": "command", "call": call},
            1796091601000_u64 /* 2026-12-01T02:20:01Z */])]
    );
    let later = placed.updates_from(Agent::Claude, 2);
    assert_eq!(lines(&later), std::slice::from_ref(&end));
    assert!(starts(&later).is_empty());
}

/// What the agent stopped itself ends where the stop's result says so, in
/// the version the Hide Bot adapter pins (2.1.312) and in 2.1.358: Claude Code
/// notifies of no command and no monitor its agent stopped, nor of a subagent
/// stopped while it waited on its own work (the first sample's), so the result
/// is all its records say. A subagent stopped at work is notified of as well
/// (the second's), and the refused stop at the end of each ends nothing. A page
/// that begins at the first stop's result, its call and the starts on the page
/// before, reads the same ends.
#[test]
fn claude_code_draws_what_its_agent_stopped_where_the_stops_result_says_so() {
    let stopped = |task: &str, description: &str, at: u64| json!([format!("bg:{task}"), "completed", {"result": "stopped", "description": description}, at, null]);
    let subagent = |task: &str, at: u64| {
        json!([format!("bg:{task}"), "completed",
            {"kind": "subagent", "result": "stopped", "description": "Sleep helper"}, at, null])
    };
    let watch = "while true; do sleep 60; done";
    for (version, id, first_result, expected) in [
        (
            "2.1.312",
            "c023a0d3-6c06-4c44-8a63-5f1057c13df2",
            12,
            vec![
                stopped("b0y836j3c", "sleep 301", 1_798_600_418_854), // 2026-12-30T03:13:38.854Z
                stopped("br0h3mxzl", watch, 1_798_600_419_747),
                subagent("a0350378a2f3ea1eb", 1_798_600_420_749),
            ],
        ),
        (
            "2.1.358",
            "aa860fb3-9cde-437c-94d3-18198108b11d",
            9,
            vec![
                stopped("bwzj038ci", "sleep 301", 1_798_600_418_193), // 2026-12-30T03:13:38.193Z
                stopped("be5cbppin", watch, 1_798_600_419_217),
                subagent("af83cd85d2bd14805", 1_798_600_420_225),
                json!(["bg:af83cd85d2bd14805", "completed", {"kind": "subagent", "result": "stopped",
                    "description": "Sleep helper", "call": "toolu_01UfGiA3pnqSfENYM1c5ZJBy"},
                    1_798_600_420_231_u64, null]),
            ],
        ),
    ] {
        let placed = claude_of(version, id);
        let updates = placed.updates(Agent::Claude);
        assert_eq!(lines(&updates), expected, "{version}");
        assert_eq!(starts(&updates).len(), 3, "{version}");
        let later = placed.updates_from(Agent::Claude, first_result);
        assert!(starts(&later).is_empty(), "{version}");
        assert_eq!(lines(&later), expected, "{version}");
    }
}

/// Codex CLI 0.172.0, a paginated rollout: a command started in one turn
/// that ended, failed, after the agent rested and the next turn ran, and one
/// from another turn that ended well. Each stands where its `item_completed`
/// is written, carrying its command, exit code and length; the command that
/// ended inside its own turn stays an ordinary call.
#[test]
fn codex_draws_a_command_that_ended_after_its_turn() {
    let id = "01a22c7a-efbb-7cd1-81af-b797c635b21d";
    let at = format!("sessions/2026/11/30/rollout-2026-11-30T21-43-04-{id}.jsonl");
    let updates = Placed::new(&format!("codex-0.172.0/{at}"), &format!(".codex/{at}"), id)
        .updates(Agent::Codex);
    let lines = ends(&updates)
        .into_iter()
        .map(|(line, _)| line)
        .collect::<Vec<_>>();
    assert_eq!(
        lines,
        [
            json!(["bg:exec-f5a2aa17-1b21-4bcf-b107-8b9effef557d", "failed", {"kind": "command",
                "result": "failed", "exit_code": -1, "duration_ms": 183_635,
                "description": "python3 scripts/ci-watch.py --pr 3294 > ci-watch.log 2>&1"},
                1796045412722_u64 /* 2026-11-30T13:30:12.722Z */, null]),
            json!(["bg:exec-ffefae03-20bc-40c0-97f7-42e1bf0aa84a", "completed", {"kind": "command",
                "result": "ended", "exit_code": 0, "duration_ms": 1_178_933,
                "description": "python3 scripts/ci-watch.py --pr 3301 > ci-watch.log 2>&1"},
                1796060184983_u64 /* 2026-11-30T17:36:24.983Z */, null]),
        ]
    );
    let calls = updates
        .iter()
        .filter(|update| update["sessionUpdate"] == "tool_call")
        .map(|update| &update["toolCallId"])
        .collect::<Vec<_>>();
    assert!(
        calls.contains(&&json!("exec-9f7aac7a-2b7e-4253-99bd-432d550e758b")),
        "{calls:?}"
    );
}

/// Codex's record has no background mark: a command is background work only
/// because its `item_completed` lands after its own turn's `task_complete`,
/// an order a page that begins between the two cannot see. Read from there,
/// the failed command is an ordinary call: the limit
/// `docs/ui-behavior/session-thread.md` and `docs/install/systems.md` state,
/// which a mark of the turn's end that a screen joins across pages would
/// close.
#[test]
fn codex_draws_a_command_whose_turn_ended_on_an_earlier_page_as_a_call() {
    let id = "01a22c7a-efbb-7cd1-81af-b797c635b21d";
    let at = format!("sessions/2026/11/30/rollout-2026-11-30T21-43-04-{id}.jsonl");
    let placed = Placed::new(&format!("codex-0.172.0/{at}"), &format!(".codex/{at}"), id);
    // Line 2 is the command's turn's `task_complete`, line 8 its `item_completed`.
    let updates = placed.updates_from(Agent::Codex, 3);
    let failed = "exec-f5a2aa17-1b21-4bcf-b107-8b9effef557d";
    assert!(
        lines(&updates)
            .iter()
            .all(|line| line[0] != format!("bg:{failed}")),
        "{updates:#?}"
    );
    assert!(
        updates
            .iter()
            .any(|update| update["sessionUpdate"] == "tool_call" && update["toolCallId"] == failed),
        "{updates:#?}"
    );
}

/// Antigravity CLI: a command agy moved to the background that finished,
/// and one the agent then killed. agy's end names only the task: a finished
/// command says how it exited, a canceled task not even what it was, so the
/// end leaves out its kind and the screen takes it from the start, which the
/// step that moved the call there marks, once its turn pairs it with the
/// call. Read from a page that begins after the start, the end is the same.
#[test]
fn antigravity_draws_a_background_task_that_finished_or_was_killed() {
    let agy = |fixture: &str, id: &str| {
        let transcript = format!(
            ".gemini/antigravity-cli/brain/{id}/.system_generated/logs/transcript_full.jsonl"
        );
        Placed::new(&format!("antigravity-cli/{fixture}"), &transcript, id).agy_index(id)
    };
    let finished = agy("finished.jsonl", "d9485536-8293-4391-917a-d69b566d2990");
    let canceled = agy("canceled.jsonl", "91f53cf8-50a8-4e2d-a27b-09770aa7fe7d");
    let finished_end = json!(["bg:d9485536-8293-4391-917a-d69b566d2990/task-3", "completed",
        {"kind": "command", "result": "ended", "exit_code": 0},
        1795876106000_u64 /* 2026-11-28T14:28:26Z */, null]);
    let canceled_end = json!(["bg:91f53cf8-50a8-4e2d-a27b-09770aa7fe7d/task-42", "completed",
        {"result": "stopped"}, 1792139779000_u64 /* 2026-10-16T08:36:19Z */, null]);
    for (placed, end, start, after) in [
        (
            &finished,
            &finished_end,
            json!(["bg:d9485536-8293-4391-917a-d69b566d2990/task-3",
                {"kind": "command", "description": "sleep 90", "call": "step-2-0"},
                1795876015000_u64 /* 2026-11-28T14:26:55Z, step 3 */]),
            // Line 4 is step 4, after the step that started the command.
            4,
        ),
        (
            &canceled,
            &canceled_end,
            json!(["bg:91f53cf8-50a8-4e2d-a27b-09770aa7fe7d/task-42",
                {"kind": "command", "description": "find /work -name \"notes.txt\"", "call": "step-41-0"},
                1792139770000_u64 /* 2026-10-16T08:36:10Z, step 42 */]),
            // Line 2 is step 43, the agent's kill, after the start.
            2,
        ),
    ] {
        let updates = placed.updates(Agent::Antigravity);
        let ends = ends(&updates);
        assert_eq!(ends.iter().map(|(line, _)| line).collect::<Vec<_>>(), [end]);
        assert_eq!(
            ends[0].1.map(|next| &next["sessionUpdate"]),
            Some(&json!("agent_message_chunk"))
        );
        assert_eq!(starts(&updates), [start]);
        let later = placed.updates_from(Agent::Antigravity, after);
        assert_eq!(lines(&later), std::slice::from_ref(end));
        assert!(starts(&later).is_empty());
    }
}

/// Grok 1.0.92, run for this sample: two commands it moved to the
/// background, one failing, a subagent it did not wait on, then one command
/// the agent killed and a subagent it waited on. Grok writes each end with
/// its times and exit code, and the call that started a command; a killed
/// one says it stopped, and a subagent the agent waited on is its call's
/// result, not background work.
#[test]
fn grok_draws_its_background_commands_and_the_subagent_it_did_not_wait_on() {
    let grok = |id: &str| {
        let at = format!(".grok/sessions/{{group}}/{id}");
        Placed::files(
            &[
                (
                    &format!("grok-1.0.92/{id}/updates.jsonl"),
                    &format!("{at}/updates.jsonl"),
                ),
                (
                    &format!("grok-1.0.92/{id}/summary.json"),
                    &format!("{at}/summary.json"),
                ),
            ],
            id,
            url_group,
        )
    };
    let first = grok("01a22eef-dcb4-7d90-8a86-0e5bdf69bd15");
    let first_ends = [
        json!(["bg:10131743-b7b6-4f8f-88fb-90c2c6978b64", "failed", {"kind": "command",
            "result": "failed", "exit_code": 3, "duration_ms": 4_015,
            "description": "Background sleep then exit 3"}, 1796083813000_u64, null]),
        json!(["bg:873e617b-25c6-4fb4-bbf8-50ce8bc5bce3", "completed", {"kind": "command",
            "result": "ended", "exit_code": 0, "duration_ms": 2_029,
            "description": "Background sleep then echo ok"}, 1796083813000_u64, null]),
        json!(["bg:01a22ef0-09cf-78b1-a13b-67ff895ee0e1", "completed", {"kind": "subagent",
            "result": "ended", "duration_ms": 4_110, "tool_uses": 0}, 1796083817000_u64, "ready"]),
    ];
    let updates = first.updates(Agent::Grok);
    assert_eq!(lines(&updates), first_ends);
    assert_eq!(
        starts(&updates),
        [
            json!(["bg:10131743-b7b6-4f8f-88fb-90c2c6978b64", {"kind": "command",
                "description": "Background sleep then exit 3",
                "call": "call-b8d4aa37-79c1-46e5-bf67-db438ba03234-1"}, 1796083809000_u64]),
            json!(["bg:873e617b-25c6-4fb4-bbf8-50ce8bc5bce3", {"kind": "command",
                "description": "Background sleep then echo ok",
                "call": "call-deceb339-12e4-4b98-bd3e-823fbe19d2d7-2"}, 1796083811000_u64]),
            json!(["bg:01a22ef0-09cf-78b1-a13b-67ff895ee0e1", {"kind": "subagent",
                "description": "Reply with ready"}, 1796083812000_u64]),
        ]
    );
    // Line 22 is the first `task_completed`, after every start.
    let later = first.updates_from(Agent::Grok, 22);
    assert_eq!(lines(&later), first_ends);
    assert!(starts(&later).is_empty());
    let second = grok("01a22ef0-f0a1-72f0-af8e-445d86f45c9a").updates(Agent::Grok);
    assert_eq!(
        lines(&second),
        [
            json!(["bg:93ad573a-f9d8-471f-aa8d-e78b03f52295", "completed", {"kind": "command",
            "result": "stopped", "duration_ms": 6_297,
            "description": "Start sleep 120 in the background"}, 1796083890000_u64, null])
        ]
    );
    // The subagent it waited on marks a start that no end follows.
    assert_eq!(
        starts(&second),
        [
            json!(["bg:93ad573a-f9d8-471f-aa8d-e78b03f52295", {"kind": "command",
                "description": "Start sleep 120 in the background",
                "call": "call-eeb17c37-6ce3-40ea-813a-d72664d9e06a-1"}, 1796083883000_u64]),
            json!(["bg:01a22ef1-2496-70b2-8f79-489648a604da", {"kind": "subagent",
                "description": "Reply with the word done"}, 1796083885000_u64]),
        ]
    );
}

/// Grok's session folder for a checkout: its path, percent-encoded.
fn url_group(cwd: &Path) -> String {
    cwd.to_str()
        .unwrap()
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// omp 18.7.0, run for this sample: two commands it ran as background
/// jobs, one failing, and a subagent job. omp hands the ends over together
/// in one `async-result` message whose details name each job, its label and
/// its length; a command says only how it failed, so the one that succeeded
/// carries no exit code. The result of each call that started a job names
/// the job and its type, which marks the start with that call; read from a
/// page that begins after them, the ends are the same.
#[test]
fn omp_draws_each_job_of_its_async_result() {
    let id = "01a22ef3-18da-72a9-b70f-9e1980351a44";
    let at = format!(".omp/agent/sessions/{{group}}/2026-12-01T00-13-33-274Z_{id}.jsonl");
    let placed = Placed::files(&[("omp-18.7.0/session.jsonl", &at)], id, |cwd| {
        let temp = hide_platform::fs::identity::canonical(std::env::temp_dir()).unwrap();
        let relative = cwd.strip_prefix(temp).unwrap().to_str().unwrap().to_owned();
        format!("-tmp-{}", relative.replace(['/', '\\', ':'], "-"))
    });
    let at = 1796084049142_u64; // 2026-12-01T00:14:09.142Z
    let ends = [
        json!(["bg:ReadyCheck", "completed", {"kind": "subagent", "result": "ended",
            "duration_ms": 1_527, "description": "ReadyCheck"}, at,
            "{\n  \"reply\": \"ready\"\n}"]),
        json!(["bg:bg_2", "completed", {"kind": "command", "result": "ended",
            "duration_ms": 2_027, "description": "sleep 2; echo ok"}, at, null]),
        json!(["bg:bg_1", "failed", {"kind": "command", "result": "failed", "exit_code": 3,
            "duration_ms": 4_027, "description": "sleep 4; echo built; exit 3"}, at, null]),
    ];
    let updates = placed.updates(Agent::Omp);
    assert_eq!(lines(&updates), ends);
    assert_eq!(
        starts(&updates),
        [
            json!(["bg:bg_1", {"kind": "command", "call": "toolu_01RwfU5unCYs4eUx4PC8tsWP"},
                1796084022402_u64 /* 2026-12-01T00:13:42.402Z */]),
            json!(["bg:bg_2", {"kind": "command", "call": "toolu_01EtPRjbHgXngjjiM7VNULPh"},
                1796084022402_u64]),
            json!(["bg:ReadyCheck", {"kind": "subagent", "call": "toolu_016PJS8CWVv3skfTZNKQJtEV"},
                1796084022408_u64 /* 2026-12-01T00:13:42.408Z */]),
        ]
    );
    // Line 12 follows the three calls' results.
    let later = placed.updates_from(Agent::Omp, 12);
    assert_eq!(lines(&later), ends);
    assert!(starts(&later).is_empty());
}

/// The definition files say which agents draw the line, and every agent
/// that proves its devices (the wait on them) proves their ends too.
#[test]
fn the_definition_files_say_which_agents_draw_the_line() {
    // Exactly the agents whose sample above draws a line (Hermes's is in
    // `hermes.rs`, OpenCode's in `opencode.rs`, gjc's in `gjc.rs`): an agent declared here has its records' end read, and no
    // other draws one.
    let declared = ADAPTERS
        .iter()
        .filter_map(|adapter| adapter.session)
        .filter(|format| format.reports_background_ends())
        .map(|format| format!("{format:?}"))
        .collect::<std::collections::BTreeSet<_>>();
    let sampled = [
        "Claude",
        "Codex",
        "Grok",
        "Omp",
        "Antigravity",
        "Hermes",
        "OpenCode",
        "Gjc",
    ];
    assert_eq!(declared, sampled.map(str::to_owned).into_iter().collect());
    // Only an agent whose every tool was checked for what it leaves running
    // proves by its records that nothing runs.
    let known = ADAPTERS
        .iter()
        .filter_map(|adapter| adapter.session)
        .filter(|format| format.knows_background())
        .map(|format| format!("{format:?}"))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(known, ["Claude".to_owned()].into_iter().collect());
    // Every agent that proves its devices proves their ends.
    for adapter in ADAPTERS {
        if let Some(format) = adapter.session
            && format.reports_wake_devices()
        {
            assert!(format.reports_background_ends(), "{}", adapter.id);
        }
    }
}
