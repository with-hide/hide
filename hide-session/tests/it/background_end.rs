//! Where an agent's background work ended, drawn as one line of its
//! conversation (`_meta.hide.background_end`). Each agent's sample is cut
//! from real session records of that agent, its paths and words redacted
//! (`tests/fixtures/thread/background-end/README.md`); the expected values
//! are what those records say, read by eye, never the reader's output.

use std::path::{Path, PathBuf};

use hide_agent_adapter::ADAPTERS;
use hide_session::thread::read_thread;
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
        let root = home.path().canonicalize().unwrap();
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
    let id = "0b9d1c3e-5a2f-4c7d-9e11-2b6f8a4d7c35";
    Placed::new(
        &format!("claude-2.1.332/projects/-work-app/{id}.jsonl"),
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

/// Antigravity CLI: a command agy moved to the background that finished,
/// and one the agent then killed. agy's end names only the task, so the
/// line takes its command and length from the step that started it, and a
/// killed one says it stopped.
#[test]
fn antigravity_draws_a_background_task_that_finished_or_was_killed() {
    let agy = |fixture: &str, id: &str| {
        let transcript = format!(
            ".gemini/antigravity-cli/brain/{id}/.system_generated/logs/transcript_full.jsonl"
        );
        Placed::new(&format!("antigravity-cli/{fixture}"), &transcript, id)
            .agy_index(id)
            .updates(Agent::Antigravity)
    };
    let finished = agy("finished.jsonl", "d9485536-8293-4391-917a-d69b566d2990");
    let canceled = agy("canceled.jsonl", "91f53cf8-50a8-4e2d-a27b-09770aa7fe7d");
    for (updates, line) in [
        (
            &finished,
            json!(["bg:d9485536-8293-4391-917a-d69b566d2990/task-3", "completed",
            {"kind": "command", "result": "ended", "exit_code": 0, "duration_ms": 91_000,
             "description": "sleep 90"}, 1795876106000_u64 /* 2026-11-28T14:28:26Z */, null]),
        ),
        (
            &canceled,
            json!(["bg:91f53cf8-50a8-4e2d-a27b-09770aa7fe7d/task-42", "completed",
            {"kind": "command", "result": "stopped", "duration_ms": 9_000,
             "description": "find /work -name \"notes.txt\""}, 1792139779000_u64 /* 2026-10-16T08:36:19Z */, null]),
        ),
    ] {
        let ends = ends(updates);
        assert_eq!(
            ends.iter().map(|(line, _)| line).collect::<Vec<_>>(),
            [&line]
        );
        assert_eq!(
            ends[0].1.map(|next| &next["sessionUpdate"]),
            Some(&json!("agent_message_chunk"))
        );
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
        .updates(Agent::Grok)
    };
    let lines = |updates: &[Value]| {
        ends(updates)
            .into_iter()
            .map(|(line, _)| line)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        lines(&grok("01a22eef-dcb4-7d90-8a86-0e5bdf69bd15")),
        [
            json!(["bg:10131743-b7b6-4f8f-88fb-90c2c6978b64", "failed", {"kind": "command",
                "result": "failed", "exit_code": 3, "duration_ms": 4_015,
                "description": "Background sleep then exit 3",
                "call": "call-b8d4aa37-79c1-46e5-bf67-db438ba03234-1"}, 1796083813000_u64, null]),
            json!(["bg:873e617b-25c6-4fb4-bbf8-50ce8bc5bce3", "completed", {"kind": "command",
                "result": "ended", "exit_code": 0, "duration_ms": 2_029,
                "description": "Background sleep then echo ok",
                "call": "call-deceb339-12e4-4b98-bd3e-823fbe19d2d7-2"}, 1796083813000_u64, null]),
            json!(["bg:01a22ef0-09cf-78b1-a13b-67ff895ee0e1", "completed", {"kind": "subagent",
                "result": "ended", "duration_ms": 4_110, "tool_uses": 0,
                "description": "Reply with ready"}, 1796083817000_u64, "ready"]),
        ]
    );
    assert_eq!(
        lines(&grok("01a22ef0-f0a1-72f0-af8e-445d86f45c9a")),
        [
            json!(["bg:93ad573a-f9d8-471f-aa8d-e78b03f52295", "completed", {"kind": "command",
            "result": "stopped", "duration_ms": 6_297,
            "description": "Start sleep 120 in the background",
            "call": "call-eeb17c37-6ce3-40ea-813a-d72664d9e06a-1"}, 1796083890000_u64, null])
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

/// OpenCode 2.0.29, run for this sample: two shell commands it ran in the
/// background, one failing, and a subagent it did not wait on. OpenCode
/// hands each end to the agent as a `synthetic` message whose metadata says
/// the job, its state and a command's exit code; it writes no length and no
/// starting call, so the lines carry none.
#[test]
fn opencode_draws_each_background_job_where_it_handed_the_end_over() {
    let id = "ses_dd10d283bffe9fM4AyWyapa3SC";
    let mut placed = Placed::new("opencode-2.0.29/opencode.sql", "opencode.sql", id);
    let folder = placed.home.join(".local/share/opencode");
    std::fs::create_dir_all(&folder).unwrap();
    let database = folder.join("opencode.db");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch(&std::fs::read_to_string(&placed.path).unwrap())
        .unwrap();
    placed.path = database;
    let lines = ends(&placed.updates(Agent::OpenCode))
        .into_iter()
        .map(|(line, _)| line)
        .collect::<Vec<_>>();
    assert_eq!(
        lines,
        [
            json!(["bg:ses_dd10d1decffeoHJP1JGrUZLpU5", "completed", {"kind": "subagent",
                "result": "ended", "description": "Reply ready"}, 1796084025904_u64, "ready"]),
            json!(["bg:sh_22ef2e228002b6q3hfu68y0zVd", "completed", {"kind": "command",
                "result": "ended", "exit_code": 0, "description": "sleep 2; echo ok"},
                1796084025905_u64, null]),
            json!(["bg:sh_22ef2e2280011ls7rUGDThI6HO", "failed", {"kind": "command",
                "result": "failed", "exit_code": 3, "description": "sleep 4; echo built; exit 3"},
                1796084025905_u64, null]),
        ]
    );
}

/// omp 18.7.0, run for this sample: two commands it ran as background
/// jobs, one failing, and a subagent job. omp hands the ends over together
/// in one `async-result` message whose details name each job, its label and
/// its length; a command says only how it failed, so the one that succeeded
/// carries no exit code, and each line takes the call that started it from
/// the job id that call's result names.
#[test]
fn omp_draws_each_job_of_its_async_result() {
    let id = "01a22ef3-18da-72a9-b70f-9e1980351a44";
    let at = format!(".omp/agent/sessions/{{group}}/2026-12-01T00-13-33-274Z_{id}.jsonl");
    let updates = Placed::files(&[("omp-18.7.0/session.jsonl", &at)], id, |cwd| {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let relative = cwd.strip_prefix(temp).unwrap().to_str().unwrap().to_owned();
        format!("-tmp-{}", relative.replace(['/', '\\', ':'], "-"))
    })
    .updates(Agent::Omp);
    let lines = ends(&updates)
        .into_iter()
        .map(|(line, _)| line)
        .collect::<Vec<_>>();
    let at = 1796084049142_u64; // 2026-12-01T00:14:09.142Z
    assert_eq!(
        lines,
        [
            json!(["bg:ReadyCheck", "completed", {"kind": "subagent", "result": "ended",
                "duration_ms": 1_527, "description": "ReadyCheck",
                "call": "toolu_016PJS8CWVv3skfTZNKQJtEV"}, at,
                "{\n  \"reply\": \"ready\"\n}"]),
            json!(["bg:bg_2", "completed", {"kind": "command", "result": "ended",
                "duration_ms": 2_027, "description": "sleep 2; echo ok",
                "call": "toolu_01EtPRjbHgXngjjiM7VNULPh"}, at, null]),
            json!(["bg:bg_1", "failed", {"kind": "command", "result": "failed", "exit_code": 3,
                "duration_ms": 4_027, "description": "sleep 4; echo built; exit 3",
                "call": "toolu_01RwfU5unCYs4eUx4PC8tsWP"}, at, null]),
        ]
    );
}

/// The definition files say which agents draw the line, and every agent
/// that proves its devices (the wait on them) proves their ends too.
#[test]
fn the_definition_files_say_which_agents_draw_the_line() {
    // Exactly the agents whose sample above draws a line: an agent declared
    // here has its records' end read, and no other draws one.
    let declared = ADAPTERS
        .iter()
        .filter_map(|adapter| adapter.session)
        .filter(|format| format.reports_background_ends())
        .map(|format| format!("{format:?}"))
        .collect::<std::collections::BTreeSet<_>>();
    let sampled = ["Claude", "Codex", "Grok", "OpenCode", "Omp", "Antigravity"];
    assert_eq!(declared, sampled.map(str::to_owned).into_iter().collect());
    // Every agent that proves its devices proves their ends.
    for adapter in ADAPTERS {
        if let Some(format) = adapter.session
            && format.reports_wake_devices()
        {
            assert!(format.reports_background_ends(), "{}", adapter.id);
        }
    }
}
