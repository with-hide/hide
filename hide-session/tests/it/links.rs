//! What a session file says about links (PRD link-graph D-15, D-27, D-28,
//! D-43), read through the shared line parser.

use hide_session::links::{self, ReadRequest};
use hide_session::{Agent, parse_events};
use std::fs;
use std::path::{Path, PathBuf};

fn fixture(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/adapters")
        .join(relative)
}

const CLAUDE: &str = "claude-2.1.288/projects/-work-app/a1b2c3d4-0000-4000-8000-000000000001.jsonl";
const CLAUDE_SUBAGENT: &str = "claude-2.1.288/projects/-work-app/a1b2c3d4-0000-4000-8000-000000000001/subagents/agent-a1.jsonl";

#[test]
fn a_claude_session_names_its_branch_its_pull_request_and_the_request_before_it() {
    let contents = fs::read_to_string(fixture(CLAUDE)).unwrap();
    let facts = parse_events(Agent::Claude, &contents).links;

    assert_eq!(
        facts.session_id.as_deref(),
        Some("a1b2c3d4-0000-4000-8000-000000000001")
    );
    assert_eq!(facts.cwd.as_deref(), Some("/work/app"));
    assert_eq!(facts.interactive, Some(true));
    assert!(!facts.subagent);
    let branches: Vec<_> = facts.spans.iter().map(|s| s.branch.as_deref()).collect();
    assert_eq!(branches, vec![Some("main")]);
    // The tool output and the agent's own `pr-link` record name the same
    // pull request once; the address in a reply is a mention, not a link.
    assert_eq!(facts.prs.len(), 1);
    let pr = &facts.prs[0];
    assert_eq!((pr.repository.as_str(), pr.number), ("acme/app", 12));
    assert_eq!(
        pr.request.as_deref(),
        Some("요청 보기를 만들어줘\n긴 요청의 둘째 줄")
    );
    // A Hide letter and the compaction summary are not the operator's.
    let (_, last) = facts.last_request.clone().unwrap();
    assert_eq!(last, "요청 보기를 만들어줘\n긴 요청의 둘째 줄");
    assert!(facts.first_at_unix_ms.unwrap() <= facts.last_at_unix_ms.unwrap());
}

#[test]
fn a_subagent_file_folds_into_its_parent_and_makes_no_request() {
    let contents = fs::read_to_string(fixture(CLAUDE_SUBAGENT)).unwrap();
    let facts = parse_events(Agent::Claude, &contents).links;

    assert_eq!(
        facts.session_id.as_deref(),
        Some("a1b2c3d4-0000-4000-8000-000000000001")
    );
    assert!(facts.subagent);
    assert_eq!(facts.last_request, None);
    assert_eq!(facts.prs.len(), 1);
    assert_eq!(facts.prs[0].number, 13);
    assert_eq!(facts.prs[0].request, None);
}

fn claude(session: &str, entrypoint: &str, branch: &str, text: &str, at: &str) -> String {
    serde_json::json!({
        "type": "user", "isSidechain": false, "uuid": format!("u-{at}"), "parentUuid": null,
        "message": {"role": "user", "content": text}, "timestamp": at,
        "promptId": "p", "origin": {"kind": "human"}, "userType": "external",
        "entrypoint": entrypoint, "cwd": "/work/app", "sessionId": session, "gitBranch": branch,
    })
    .to_string()
        + "\n"
}

#[test]
fn a_print_run_is_not_interactive_and_a_detached_head_is_no_branch() {
    let contents = [
        claude("s1", "sdk-cli", "HEAD", "판정해 줘", "2026-10-03T01:00:00Z"),
        claude("s1", "sdk-cli", "feat/x", "다음", "2026-10-03T01:00:05Z"),
    ]
    .concat();
    let facts = parse_events(Agent::Claude, &contents).links;

    assert_eq!(facts.interactive, Some(false));
    let branches: Vec<_> = facts.spans.iter().map(|s| s.branch.clone()).collect();
    assert_eq!(branches, vec![None, Some("feat/x".to_owned())]);
    assert_eq!(facts.spans[1].last_request.as_deref(), Some("다음"));
}

#[test]
fn a_branch_change_starts_a_new_span_with_its_own_last_request() {
    let contents = [
        claude("s1", "cli", "a", "첫 요청", "2026-10-03T01:00:00Z"),
        claude("s1", "cli", "a", "둘째 요청", "2026-10-03T01:00:10Z"),
        claude("s1", "cli", "b", "다른 브랜치", "2026-10-03T01:00:20Z"),
    ]
    .concat();
    let facts = parse_events(Agent::Claude, &contents).links;

    assert_eq!(facts.spans.len(), 2);
    assert_eq!(facts.spans[0].branch.as_deref(), Some("a"));
    assert_eq!(facts.spans[0].last_request.as_deref(), Some("둘째 요청"));
    assert_eq!(facts.spans[1].branch.as_deref(), Some("b"));
    assert_eq!(facts.spans[1].last_request.as_deref(), Some("다른 브랜치"));
}

#[test]
fn a_long_request_is_cut_to_five_hundred_characters() {
    let long = "가".repeat(700);
    let contents = claude("s1", "cli", "a", &long, "2026-10-03T01:00:00Z");
    let facts = parse_events(Agent::Claude, &contents).links;

    let (_, request) = facts.last_request.unwrap();
    assert_eq!(request.chars().count(), links::REQUEST_CHARS);
}

fn codex_meta(id: &str, extra: serde_json::Value) -> String {
    let mut payload = serde_json::json!({
        "id": id, "cwd": "/work/app", "originator": "codex-tui", "source": "cli",
        "git": {"branch": "feat/codex", "commit_hash": "abc"},
    });
    for (key, value) in extra.as_object().unwrap() {
        payload[key] = value.clone();
    }
    serde_json::json!({"timestamp": "2026-10-03T01:00:00Z", "type": "session_meta", "payload": payload})
        .to_string()
        + "\n"
}

fn codex_user(text: &str, at: &str) -> String {
    serde_json::json!({"timestamp": at, "type": "response_item", "payload": {
        "type": "message", "role": "user", "content": [{"type": "input_text", "text": text}]}})
    .to_string()
        + "\n"
}

fn codex_output(text: &str, at: &str) -> String {
    serde_json::json!({"timestamp": at, "type": "response_item", "payload": {
        "type": "function_call_output", "call_id": "c", "output": text}})
    .to_string()
        + "\n"
}

#[test]
fn a_codex_session_takes_its_branch_from_session_meta() {
    let contents = [
        codex_meta("cx-1", serde_json::json!({})),
        codex_user("PR 올려 줘", "2026-10-03T01:00:10Z"),
        codex_output("https://github.com/acme/app/pull/7", "2026-10-03T01:00:20Z"),
    ]
    .concat();
    let facts = parse_events(Agent::Codex, &contents).links;

    assert_eq!(facts.session_id.as_deref(), Some("cx-1"));
    assert_eq!(facts.interactive, Some(true));
    assert_eq!(facts.spans.len(), 1);
    assert_eq!(facts.spans[0].branch.as_deref(), Some("feat/codex"));
    assert_eq!(facts.prs[0].number, 7);
    assert_eq!(facts.prs[0].request.as_deref(), Some("PR 올려 줘"));
}

#[test]
fn codex_exec_is_not_interactive_and_a_fork_keeps_its_own_meta() {
    let exec = codex_meta(
        "cx-2",
        serde_json::json!({"source": "exec", "originator": "codex_exec"}),
    );
    assert_eq!(
        parse_events(Agent::Codex, &exec).links.interactive,
        Some(false)
    );

    let fork = [
        codex_meta("cx-3", serde_json::json!({"forked_from_id": "cx-1"})),
        codex_meta("cx-1", serde_json::json!({"git": {"branch": "other"}})),
    ]
    .concat();
    let facts = parse_events(Agent::Codex, &fork).links;
    assert_eq!(facts.session_id.as_deref(), Some("cx-3"));
    assert_eq!(facts.forked_from.as_deref(), Some("cx-1"));
    assert_eq!(facts.spans[0].branch.as_deref(), Some("feat/codex"));
}

#[test]
fn a_codex_subagent_thread_folds_into_its_parent() {
    let contents = [
        codex_meta(
            "cx-child",
            serde_json::json!({"thread_source": "subagent",
                "source": {"subagent": {"thread_spawn": {"parent_thread_id": "cx-parent"}}}}),
        ),
        codex_user("subagent prompt", "2026-10-03T01:00:10Z"),
    ]
    .concat();
    let facts = parse_events(Agent::Codex, &contents).links;

    assert_eq!(facts.session_id.as_deref(), Some("cx-parent"));
    assert!(facts.subagent);
    assert_eq!(facts.last_request, None);
}

fn home_with_claude() -> (tempfile::TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".claude/projects/-work-app");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("s1.jsonl");
    fs::write(
        &file,
        claude("s1", "cli", "a", "첫 요청", "2026-10-03T01:00:00Z") + "\n",
    )
    .unwrap();
    (home, file)
}

#[test]
fn a_read_resumes_from_its_checkpoint_and_reads_only_what_was_appended() {
    let (home, file) = home_with_claude();
    let listed = links::candidates(&hide_session::Accounts::new(home.path()), 0, None).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].agent, Agent::Claude);

    let request = ReadRequest {
        agent: Agent::Claude,
        path: listed[0].path.clone(),
        checkpoint: None,
    };
    let first = links::read(&hide_session::Accounts::new(home.path()), &[request]).remove(0);
    assert_eq!(first.error, None);
    assert_eq!(first.facts.last_request.unwrap().1, "첫 요청");

    let mut contents = fs::read_to_string(&file).unwrap();
    contents.push_str(&(claude("s1", "cli", "a", "둘째 요청", "2026-10-03T01:01:00Z") + "\n"));
    fs::write(&file, contents).unwrap();
    let second = links::read(
        &hide_session::Accounts::new(home.path()),
        &[ReadRequest {
            agent: Agent::Claude,
            path: listed[0].path.clone(),
            checkpoint: first.checkpoint,
        }],
    )
    .remove(0);
    assert!(!second.rescanned);
    let requests: Vec<_> = second
        .facts
        .spans
        .iter()
        .filter_map(|span| span.last_request.clone())
        .collect();
    assert_eq!(requests, vec!["둘째 요청".to_owned()]);
}

#[test]
fn a_read_refuses_a_file_outside_the_agent_roots() {
    let (home, _) = home_with_claude();
    let outside = home.path().join("elsewhere.jsonl");
    fs::write(&outside, "{}\n").unwrap();
    let answer = links::read(
        &hide_session::Accounts::new(home.path()),
        &[ReadRequest {
            agent: Agent::Claude,
            path: outside.to_string_lossy().into_owned(),
            checkpoint: None,
        }],
    )
    .remove(0);
    assert_eq!(answer.error.as_deref(), Some("links_session_outside_roots"));
    assert!(answer.facts.is_empty());
}

#[test]
fn a_listing_leaves_out_files_older_than_its_start() {
    let (home, _) = home_with_claude();
    let future = u64::MAX / 2;
    assert!(
        links::candidates(&hide_session::Accounts::new(home.path()), future, None)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_later_page_takes_only_files_at_or_before_its_end() {
    let (home, _) = home_with_claude();
    let modified = links::candidates(&hide_session::Accounts::new(home.path()), 0, None).unwrap()
        [0]
    .modified_unix_ms;
    assert_eq!(
        links::candidates(&hide_session::Accounts::new(home.path()), 0, Some(modified))
            .unwrap()
            .len(),
        1
    );
    assert!(
        links::candidates(
            &hide_session::Accounts::new(home.path()),
            0,
            Some(modified - 1)
        )
        .unwrap()
        .is_empty()
    );
}

/// D-35: only a file that is not there reads as gone; a file the system
/// refuses to open is a failure that keeps its rows.
#[cfg(unix)]
#[test]
fn a_refused_file_is_unreadable_and_only_a_missing_one_is_gone() {
    use std::os::unix::fs::PermissionsExt;
    let (home, file) = home_with_claude();
    let request = |path: &std::path::Path| ReadRequest {
        agent: Agent::Claude,
        path: path.to_string_lossy().into_owned(),
        checkpoint: None,
    };
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let refused =
        links::read(&hide_session::Accounts::new(home.path()), &[request(&file)]).remove(0);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(refused.error.as_deref(), Some("session_unreadable"));

    fs::remove_file(&file).unwrap();
    let gone = links::read(&hide_session::Accounts::new(home.path()), &[request(&file)]).remove(0);
    assert_eq!(gone.error.as_deref(), Some("session_file_missing"));
}

/// The link graph reads each OpenCode session as its own row records it: the
/// root in its checkout, and a subagent's child session as a subagent line
/// of that root, never as part of the root's conversation.
#[test]
fn an_opencode_root_and_its_child_session_are_separate_link_lines() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".local/share/opencode");
    fs::create_dir_all(&folder).unwrap();
    rusqlite::Connection::open(folder.join("opencode.db"))
        .unwrap()
        .execute_batch(&fs::read_to_string(fixture("opencode-1.18.30/opencode.sql")).unwrap())
        .unwrap();
    let answers = links::read(
        &hide_session::Accounts::new(home.path()),
        &[
            ReadRequest {
                agent: Agent::OpenCode,
                path: "opencode/ses_0a1b2c3d4e5f60718293a4b5c6".into(),
                checkpoint: None,
            },
            ReadRequest {
                agent: Agent::OpenCode,
                path: "opencode/ses_0a1b2c3d4e5f60718293child".into(),
                checkpoint: None,
            },
        ],
    );
    let [root, child] = answers.as_slice() else {
        panic!("two answers");
    };
    assert_eq!(root.error, None);
    assert_eq!(child.error, None);
    assert_eq!(root.facts.cwd.as_deref(), Some("/work/app"));
    assert!(!root.facts.subagent);
    assert!(child.facts.subagent);
    assert_eq!(
        child.facts.session_id.as_deref(),
        Some("ses_0a1b2c3d4e5f60718293a4b5c6"),
        "a child line belongs to its root session"
    );
}

/// Each format's fixture records one shell call, `bash scripts/ship.sh`,
/// whose output prints pull request 12, and the folder the record says the
/// call ran in.
const CALL_FIXTURES: [(Agent, &str, Option<&str>); 6] = [
    (Agent::Claude, CLAUDE, Some("/work/app")),
    (
        Agent::Codex,
        "codex-0.160.0/sessions/2026/10/03/rollout-2026-10-03T01-00-00-0199a000-0000-7000-8000-000000000002.jsonl",
        None,
    ),
    (Agent::Grok, "grok-1.0.46/updates.jsonl", None),
    (Agent::Pi, "pi-1.0.4/session.jsonl", None),
    (Agent::Omp, "omp-18.7.0/session.jsonl", None),
    (
        Agent::Antigravity,
        "antigravity-1.3.6/transcript_full.jsonl",
        Some("/work/app"),
    ),
];

fn named_twelve(folder: Option<&str>) -> Vec<hide_session::NamedPr> {
    vec![hide_session::NamedPr {
        repository: None,
        number: 12,
        folder: folder.map(str::to_owned),
        host: None,
    }]
}

fn named(facts: &links::LinkFacts) -> Vec<hide_session::NamedPr> {
    facts.named.iter().map(|mark| mark.pr.clone()).collect()
}

#[test]
fn a_pull_request_a_tool_printed_is_seen_and_one_its_call_named_is_named_in_every_format() {
    for (agent, path, folder) in CALL_FIXTURES {
        let contents = fs::read_to_string(fixture(path)).unwrap();
        let printed = parse_events(agent, &contents).links;
        assert!(
            printed.prs.iter().any(|pr| pr.number == 12),
            "{agent:?} sees the printed address"
        );
        assert_eq!(named(&printed), vec![], "{agent:?} names nothing");

        let viewed = contents.replace("bash scripts/ship.sh", "gh pr view 12");
        assert_ne!(viewed, contents, "{agent:?} records the call");
        let facts = parse_events(agent, &viewed).links;
        assert_eq!(named(&facts), named_twelve(folder), "{agent:?}");
        assert!(facts.named[0].at_unix_ms > 0);
    }
}

/// A recorded call is read in the syntax of the shell that ran it, as the
/// hooks read it before it runs (docs/agent-hooks.md, Which shell reads a
/// call): Claude Code's `PowerShell` tool, where `\` separates names and a
/// command's name has no case, and its `Bash` tool, Git Bash on Windows,
/// where `\` escapes the next character; Codex's shell, PowerShell on
/// Windows and POSIX elsewhere. The session file is read on the machine
/// whose agent wrote it, so the system running the test is the session's.
#[test]
fn a_recorded_call_is_read_in_the_syntax_of_the_shell_that_ran_it() {
    // The folder as the reader joins it on this system.
    let at = |name: &str| -> String {
        Path::new("/work")
            .join(name)
            .components()
            .collect::<PathBuf>()
            .to_string_lossy()
            .into_owned()
    };
    let in_app = named_five(&at("app"));
    for (tool, command, expected) in [
        ("PowerShell", r"cd .\app; gh pr view 5", in_app.clone()),
        (
            "PowerShell",
            r"Set-Location .\app; gh pr view 5",
            in_app.clone(),
        ),
        ("PowerShell", r"SL app; gh pr view 5", in_app.clone()),
        ("Bash", r"cd .\app; gh pr view 5", named_five(&at(".app"))),
        (
            "Bash",
            r"Set-Location .\app; gh pr view 5",
            named_five(&at("")),
        ),
    ] {
        let line = serde_json::json!({
            "type": "assistant", "sessionId": "s1", "cwd": "/work", "entrypoint": "cli",
            "timestamp": "2026-10-03T01:00:20.000Z", "uuid": "call-1",
            "message": {"role": "assistant", "content": [
                {"type": "tool_use", "id": "toolu_1", "name": tool, "input": {"command": command}}
            ]},
        });
        let facts = parse_events(Agent::Claude, &format!("{line}\n")).links;
        assert_eq!(named(&facts), expected, "{tool}: {command}");
    }

    let arguments = serde_json::json!({"cmd": r"cd .\app; gh pr view 5", "workdir": "/work"});
    let line = serde_json::json!({
        "timestamp": "2026-10-03T01:00:20.000Z", "type": "response_item",
        "payload": {"type": "function_call", "name": "exec_command",
            "arguments": arguments.to_string(), "call_id": "call_1"},
    });
    let facts = parse_events(Agent::Codex, &format!("{line}\n")).links;
    let expected = if cfg!(windows) {
        in_app
    } else {
        named_five(&at(".app"))
    };
    assert_eq!(named(&facts), expected, "Codex");
}

fn named_five(folder: &str) -> Vec<hide_session::NamedPr> {
    vec![hide_session::NamedPr {
        repository: None,
        number: 5,
        folder: Some(folder.to_owned()),
        host: None,
    }]
}

#[test]
fn an_opencode_call_that_names_a_pull_request_is_named_in_both_schemas() {
    for schema in ["opencode-1.18.30", "opencode-2.0.29", "opencode-2.4.2"] {
        for (command, expected) in [
            ("bash scripts/ship.sh", vec![]),
            ("gh pr view 12", named_twelve(None)),
        ] {
            let home = tempfile::tempdir().unwrap();
            let folder = home.path().join(".local/share/opencode");
            fs::create_dir_all(&folder).unwrap();
            let sql = fs::read_to_string(fixture(&format!("{schema}/opencode.sql")))
                .unwrap()
                .replace("bash scripts/ship.sh", command);
            rusqlite::Connection::open(folder.join("opencode.db"))
                .unwrap()
                .execute_batch(&sql)
                .unwrap();
            let answer = links::read(
                &hide_session::Accounts::new(home.path()),
                &[ReadRequest {
                    agent: Agent::OpenCode,
                    path: "opencode/ses_0a1b2c3d4e5f60718293a4b5c6".into(),
                    checkpoint: None,
                }],
            )
            .remove(0);
            assert_eq!(answer.error, None, "{schema}");
            assert!(
                answer.facts.prs.iter().any(|pr| pr.number == 12),
                "{schema} sees the printed address"
            );
            assert_eq!(named(&answer.facts), expected, "{schema}: {command}");
        }
    }
}

fn made(facts: &links::LinkFacts, number: u64) -> Option<bool> {
    facts
        .prs
        .iter()
        .find(|pr| pr.number == number)
        .map(|pr| pr.made)
}

/// The review of #1859: an address a call that makes a pull request gave
/// back is that making whatever the clocks say, while the same address
/// printed by any other call is judged by time alone. agy's results name no
/// call, so its prints stay judged by time.
#[test]
fn a_pull_request_its_creating_call_printed_is_made_in_every_format_that_pairs_call_and_output() {
    for (agent, path, _) in CALL_FIXTURES {
        let contents = fs::read_to_string(fixture(path)).unwrap();
        let shipped = parse_events(agent, &contents);
        assert_eq!(made(&shipped.links, 12), Some(false), "{agent:?}");
        assert!(shipped.pr_sightings.iter().all(|sighting| !sighting.made));

        let created = contents.replace("bash scripts/ship.sh", "gh pr create --fill");
        let parsed = parse_events(agent, &created);
        let pairs = agent != Agent::Antigravity;
        assert_eq!(made(&parsed.links, 12), Some(pairs), "{agent:?}");
        assert_eq!(
            parsed
                .pr_sightings
                .iter()
                .find(|sighting| sighting.number == 12)
                .map(|sighting| sighting.made),
            Some(pairs),
            "{agent:?} tells the label worker too"
        );
    }
    for schema in ["opencode-1.18.30", "opencode-2.0.29", "opencode-2.4.2"] {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".local/share/opencode");
        fs::create_dir_all(&folder).unwrap();
        let sql = fs::read_to_string(fixture(&format!("{schema}/opencode.sql")))
            .unwrap()
            .replace("bash scripts/ship.sh", "gh pr create --fill");
        rusqlite::Connection::open(folder.join("opencode.db"))
            .unwrap()
            .execute_batch(&sql)
            .unwrap();
        let answer = links::read(
            &hide_session::Accounts::new(home.path()),
            &[ReadRequest {
                agent: Agent::OpenCode,
                path: "opencode/ses_0a1b2c3d4e5f60718293a4b5c6".into(),
                checkpoint: None,
            }],
        )
        .remove(0);
        assert_eq!(answer.error, None, "{schema}");
        assert_eq!(made(&answer.facts, 12), Some(true), "{schema}");
    }
}

/// agy 1.4 and later stamp a result step with the time its tool started
/// and write the time it ended in the step's own header. A `gh pr create`
/// that ran 53 s printed its address when it ended, a second after GitHub
/// made the pull request; read at its start, the print fell 52 s before it,
/// outside the time a print is judged by.
#[test]
fn an_agy_print_is_read_at_the_time_its_tool_ended() {
    let call = serde_json::json!({
        "step_index": 3, "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE",
        "created_at": "2026-12-01T07:52:16Z",
        "tool_calls": [{"name": "run_command", "args": {"CommandLine": "gh pr create --fill"}}],
    });
    let output =
        "Command exited with code 0.\n\nCommand output:\nhttps://github.com/acme/app/pull/12\n";
    let result = |header: &str| {
        serde_json::json!({
            "step_index": 4, "source": "MODEL", "type": "GENERIC", "status": "DONE",
            "created_at": "2026-12-01T07:52:22Z", "content": format!("{header}{output}"),
        })
    };
    let read_at = |result: serde_json::Value| {
        let parsed = parse_events(Agent::Antigravity, &format!("{call}\n{result}\n"));
        let sighting = parsed.pr_sightings.iter().find(|s| s.number == 12).unwrap();
        let mark = parsed.links.prs.iter().find(|pr| pr.number == 12).unwrap();
        assert_eq!(sighting.at_unix_ms, mark.at_unix_ms);
        mark.at_unix_ms
    };

    // 2026-12-01T07:53:15Z, the header's `Completed At`.
    assert_eq!(
        read_at(result(
            "Created At: 2026-12-01T16:52:22+09:00\nCompleted At: 2026-12-01T16:53:15+09:00\n"
        )),
        1_796_111_595_000
    );
    // A step with no header is read at its own time, 2026-12-01T07:52:22Z,
    // and so is one whose tool printed a `Completed At:` of its own.
    assert_eq!(read_at(result("")), 1_796_111_542_000);
    assert_eq!(
        read_at(result(
            "build log\nCompleted At: 2026-12-01T16:59:00+09:00\n"
        )),
        1_796_111_542_000
    );
}

fn claude_call(id: &str, command: &str, at: &str) -> String {
    serde_json::json!({
        "type": "assistant", "sessionId": "s1", "cwd": "/work/app", "entrypoint": "cli",
        "gitBranch": "a", "timestamp": at, "uuid": format!("call-{id}"),
        "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}
        ]},
    })
    .to_string()
}

fn claude_result(id: &str, output: &str, at: &str) -> String {
    serde_json::json!({
        "type": "user", "sessionId": "s1", "cwd": "/work/app", "entrypoint": "cli",
        "gitBranch": "a", "timestamp": at, "uuid": format!("result-{id}"),
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": id, "content": output}
        ]},
    })
    .to_string()
}

fn claude_failed_result(id: &str, output: &str, at: &str) -> String {
    let mut line: serde_json::Value = serde_json::from_str(&claude_result(id, output, at)).unwrap();
    line["message"]["content"][0]["is_error"] = true.into();
    line.to_string()
}

/// The review of #1859: one call that makes a pull request and also prints
/// another one claims nothing when the other runs after `||`, and a create
/// that failed claims nothing, though it prints the pull request already on
/// its branch alone on a line; in every format that pairs call and output.
#[test]
fn a_create_that_failed_or_fell_back_claims_no_making() {
    for (agent, path, _) in CALL_FIXTURES {
        let contents = fs::read_to_string(fixture(path)).unwrap();
        let fallback = contents.replace(
            "bash scripts/ship.sh",
            "gh pr create --fill || gh pr view 12 --json url --jq .url",
        );
        let parsed = parse_events(agent, &fallback);
        assert_eq!(made(&parsed.links, 12), Some(false), "{agent:?}");
    }
    let lines = [
        claude_call(
            "toolu_failed",
            "gh pr create --fill",
            "2026-10-03T01:00:01Z",
        ),
        claude_failed_result(
            "toolu_failed",
            "a pull request for branch \"fix/x\" into branch \"main\" already exists:\nhttps://github.com/acme/app/pull/42\n",
            "2026-10-03T01:00:03Z",
        ),
        claude_call(
            "toolu_made",
            "gh pr create --fill && gh pr view 43 --json url --jq .url",
            "2026-10-03T01:00:04Z",
        ),
        claude_result(
            "toolu_made",
            "https://github.com/acme/app/pull/44\nhttps://github.com/acme/app/pull/43\n",
            "2026-10-03T01:00:06Z",
        ),
    ];
    let facts = parse_events(Agent::Claude, &(lines.join("\n") + "\n")).links;
    assert_eq!(made(&facts, 42), Some(false), "a failed create");
    // `&&` claims both lines; GitHub's creation time decides (the store).
    assert_eq!(made(&facts, 44), Some(true));
    assert_eq!(made(&facts, 43), Some(true));
}

/// A live session writes the call and, seconds later, its output: a read
/// that falls between them still knows, at the next read, that the output
/// answers a call that makes a pull request.
#[test]
fn a_creating_calls_output_read_in_a_later_poll_is_still_its_making() {
    let (home, file) = home_with_claude();
    let append = |line: String| {
        let mut contents = fs::read_to_string(&file).unwrap();
        contents.push_str(&(line + "\n"));
        fs::write(&file, contents).unwrap();
    };
    let read = |checkpoint| {
        links::read(
            &hide_session::Accounts::new(home.path()),
            &[ReadRequest {
                agent: Agent::Claude,
                path: file.to_string_lossy().into_owned(),
                checkpoint,
            }],
        )
        .remove(0)
    };
    append(claude_call(
        "toolu_create",
        "cat > /tmp/body.md <<'EOF'\nStacked on https://github.com/acme/app/pull/40\nEOF\ngh pr create --repo acme/app --body-file /tmp/body.md",
        "2026-10-03T01:00:01Z",
    ));
    let first = read(None);
    assert_eq!(first.error, None);
    assert!(first.facts.prs.is_empty());

    append(claude_result(
        "toolu_create",
        "Creating pull request for a into main in acme/app\n\nhttps://github.com/acme/app/pull/41\n",
        "2026-10-03T01:00:04Z",
    ));
    append(claude_call(
        "toolu_list",
        "gh pr list",
        "2026-10-03T01:00:05Z",
    ));
    append(claude_result(
        "toolu_list",
        "#42 other work https://github.com/acme/app/pull/42\nhttps://github.com/acme/app/pull/43\n",
        "2026-10-03T01:00:06Z",
    ));
    let second = read(first.checkpoint);
    assert_eq!(second.error, None);
    assert_eq!(made(&second.facts, 41), Some(true));
    assert_eq!(made(&second.facts, 42), Some(false));
    assert_eq!(
        made(&second.facts, 43),
        Some(false),
        "a listing's lone address is not made"
    );
}

/// gitlab.com's merge request address, with a subgroup, in place of the
/// fixtures' GitHub pull request 12.
const MERGE_REQUEST: &str = "https://gitlab.com/acme/platform/app/-/merge_requests/12";
const GITLAB_PROJECT: &str = "gitlab.com/acme/platform/app";

fn gitlab_named(repository: Option<&str>, folder: Option<&str>) -> Vec<hide_session::NamedPr> {
    vec![hide_session::NamedPr {
        repository: repository.map(str::to_owned),
        number: 12,
        folder: folder.filter(|_| repository.is_none()).map(str::to_owned),
        host: Some("gitlab".into()),
    }]
}

/// Every format's recorded session with `contents`' call and output
/// replaced, read as its reader reads it: the shell formats from their
/// fixture, OpenCode from its database in both schemas.
fn every_format(
    call: &str,
    address: &str,
) -> Vec<(String, Option<&'static str>, links::LinkFacts)> {
    let mut read = Vec::new();
    for (agent, path, folder) in CALL_FIXTURES {
        let contents = fs::read_to_string(fixture(path))
            .unwrap()
            .replace("bash scripts/ship.sh", call)
            .replace("https://github.com/acme/app/pull/12", address);
        read.push((
            format!("{agent:?}"),
            folder,
            parse_events(agent, &contents).links,
        ));
    }
    for schema in ["opencode-1.18.30", "opencode-2.0.29", "opencode-2.4.2"] {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".local/share/opencode");
        fs::create_dir_all(&folder).unwrap();
        let sql = fs::read_to_string(fixture(&format!("{schema}/opencode.sql")))
            .unwrap()
            // The SQL string quotes a quote by doubling it.
            .replace("bash scripts/ship.sh", &call.replace('\'', "''"))
            .replace("https://github.com/acme/app/pull/12", address);
        rusqlite::Connection::open(folder.join("opencode.db"))
            .unwrap()
            .execute_batch(&sql)
            .unwrap();
        let answer = links::read(
            &hide_session::Accounts::new(home.path()),
            &[ReadRequest {
                agent: Agent::OpenCode,
                path: "opencode/ses_0a1b2c3d4e5f60718293a4b5c6".into(),
                checkpoint: None,
            }],
        )
        .remove(0);
        assert_eq!(answer.error, None, "{schema}");
        read.push((schema.to_owned(), None, answer.facts));
    }
    read
}

/// The reader contract for gitlab.com in every format: a merge request
/// address with a subgroup that a tool printed is seen under the project's
/// stored name, and a `glab` call names its merge request by `!12`, by
/// number with `-R`, or by its address; a number alone belongs to the
/// folder's project of gitlab.com, never to another host's.
#[test]
fn a_merge_request_a_tool_printed_or_a_glab_call_named_is_read_in_every_format() {
    for (format, _, facts) in every_format("bash scripts/ship.sh", MERGE_REQUEST) {
        assert!(
            facts
                .prs
                .iter()
                .any(|pr| pr.repository == GITLAB_PROJECT && pr.number == 12),
            "{format} sees the printed merge request"
        );
        assert_eq!(named(&facts), vec![], "{format} names nothing");
    }
    for (call, repository) in [
        ("glab mr view !12", None),
        ("glab mr view 12 --comments", None),
        (
            "glab mr note 12 -R acme/platform/app -m done",
            Some(GITLAB_PROJECT),
        ),
        (
            "glab mr merge --repo=https://gitlab.com/acme/platform/app.git 12",
            Some(GITLAB_PROJECT),
        ),
        (
            "glab mr checkout https://gitlab.com/acme/platform/app/-/merge_requests/12",
            Some(GITLAB_PROJECT),
        ),
        (
            "glab api projects/acme%2Fplatform%2Fapp/merge_requests/12/notes",
            Some(GITLAB_PROJECT),
        ),
        ("glab api projects/:id/merge_requests/12", None),
        (
            "open https://gitlab.com/acme/platform/app/-/merge_requests/12/diffs",
            Some(GITLAB_PROJECT),
        ),
    ] {
        for (format, folder, facts) in every_format(call, MERGE_REQUEST) {
            assert_eq!(
                named(&facts),
                gitlab_named(repository, folder),
                "{format}: {call}"
            );
        }
    }
}

/// What a reader cannot place on a repository of gitlab.com names nothing
/// rather than the folder's project: an issue's `#12`, a project by its
/// numeric id, another server, a listing.
#[test]
fn a_glab_reference_that_names_no_gitlab_com_project_names_nothing_in_every_format() {
    for call in [
        "glab mr view '#12'",
        "glab issue view 12",
        "glab api projects/12345/merge_requests/12",
        "GITLAB_HOST=gitlab.example.com glab mr view 12",
        "glab mr view 12 -R https://gitlab.example.com/acme/app",
        "glab api --hostname gitlab.example.com projects/:id/merge_requests/12",
        "glab mr list",
    ] {
        for (format, _, facts) in every_format(call, MERGE_REQUEST) {
            assert_eq!(named(&facts), vec![], "{format}: {call}");
        }
    }
}

/// An address with a user part is no reference on either host, in every
/// format and every path: printed by a tool, given to `-R` or `GH_REPO`, or
/// given back by a call that makes one. Nothing of it is kept, so the
/// credential it carries never leaves the reader.
#[test]
fn an_address_with_a_user_part_is_no_reference_in_every_format() {
    for address in [
        "https://user:example-secret@gitlab.com/acme/platform/app/-/merge_requests/12",
        "https://user:example-secret@github.com/acme/app/pull/12",
        "https://example-secret@www.github.com/acme/app/pull/12",
        "ssh://user:example-secret@gitlab.com/acme/platform/app/-/merge_requests/12",
    ] {
        for call in [
            "bash scripts/ship.sh",
            "glab mr create --fill --yes",
            "gh pr create --fill",
            "git push -o merge_request.create origin fix/x",
        ] {
            for (format, _, facts) in every_format(call, address) {
                // Some fixtures print another pull request beside it.
                assert!(
                    facts.prs.iter().all(|pr| pr.number != 12),
                    "{format}: {call}: {address}"
                );
                assert_eq!(named(&facts), vec![], "{format}: {call}: {address}");
                let kept = format!("{facts:?}");
                assert!(!kept.contains("example-secret"), "{format}: {call}: {kept}");
            }
        }
    }
    for call in [
        "glab mr view 12 -R https://oauth2:example-secret@gitlab.com/acme/platform/app",
        "glab mr checkout https://user:example-secret@gitlab.com/acme/platform/app/-/merge_requests/12",
        "gh pr view 12 -R https://user:example-secret@github.com/acme/app",
        "GH_REPO=https://user:example-secret@github.com/acme/app gh pr view 12",
        "gh pr checkout https://user:example-secret@github.com/acme/app/pull/12",
    ] {
        for (format, _, facts) in every_format(call, MERGE_REQUEST) {
            assert_eq!(named(&facts), vec![], "{format}: {call}");
            let kept = format!("{facts:?}");
            assert!(!kept.contains("example-secret"), "{format}: {call}: {kept}");
        }
    }
}

/// A merge request made by a push option is that push's making in every
/// format that pairs a call with its output, as `glab mr create` is.
#[test]
fn a_merge_request_a_push_option_or_glab_made_is_made_in_every_format() {
    for call in [
        "git push -o merge_request.create origin fix/x",
        "git push --push-option=mr.create -u origin fix/x",
        "glab mr create --fill --yes",
    ] {
        for (format, _, facts) in every_format(call, MERGE_REQUEST) {
            let pairs = format != "Antigravity";
            assert_eq!(made(&facts, 12), Some(pairs), "{format}: {call}");
        }
    }
    for (format, _, facts) in every_format("git push origin fix/x", MERGE_REQUEST) {
        assert_eq!(made(&facts, 12), Some(false), "{format}: a plain push");
    }
}

/// The output gitlab.com gave a push on the test project: the made merge
/// request's address after git's `remote:`, padded with spaces. The same
/// lines follow a plain push to a branch whose merge request exists, which
/// makes nothing.
#[test]
fn a_push_options_recorded_output_gives_back_the_merge_request_it_made() {
    let output = "remote: \nremote: View merge request for fix/x:        \nremote:   https://gitlab.com/example-user/hide-code-host-check/-/merge_requests/18        \nremote: \nTo https://gitlab.com/example-user/hide-code-host-check.git\n * [new branch]      fix/x -> fix/x\n";
    let lines = [
        claude_call(
            "toolu_push",
            "git push -o merge_request.create -o merge_request.title=x origin fix/x",
            "2026-10-03T01:00:01Z",
        ),
        claude_result("toolu_push", output, "2026-10-03T01:00:03Z"),
        claude_call(
            "toolu_again",
            "git push origin fix/x",
            "2026-10-03T01:00:04Z",
        ),
        claude_result(
            "toolu_again",
            &output.replace("/18", "/21"),
            "2026-10-03T01:00:05Z",
        ),
    ];
    let facts = parse_events(Agent::Claude, &(lines.join("\n") + "\n")).links;
    let mark = |number| {
        facts
            .prs
            .iter()
            .find(|pr| pr.number == number)
            .map(|pr| (pr.repository.clone(), pr.made))
    };
    assert_eq!(
        mark(18),
        Some((
            "gitlab.com/example-user/hide-code-host-check".to_owned(),
            true
        ))
    );
    assert_eq!(
        mark(21),
        Some((
            "gitlab.com/example-user/hide-code-host-check".to_owned(),
            false
        ))
    );
}

/// A record or an older node's payload from before hosts were named
/// carries no host: it reads as the host every such record belongs to.
#[test]
fn a_named_pull_request_from_before_hosts_reads_with_no_host() {
    let older: hide_session::NamedPr =
        serde_json::from_str(r#"{"repository":null,"number":12,"folder":"/work/app"}"#).unwrap();
    assert_eq!(older.host, None);
    let github = &named_twelve(None)[0];
    assert!(!serde_json::to_string(github).unwrap().contains("host"));
}
