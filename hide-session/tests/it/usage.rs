//! Source-shaped fixtures with invented identities and counts. The expected
//! disjoint totals follow PRD D-03, D-15 and the native usage field contracts.
use std::fs;
use std::io::Write;

use hide_session::{Agent, usage};

pub(crate) const CLAUDE: &str = concat!(
    r#"{"type":"assistant","sessionId":"session-a","requestId":"request-a","cwd":"/work/app","timestamp":"2026-10-01T23:00:00Z","message":{"id":"message-a","model":"claude-fixture","content":[{"text":"PRIVATE_BODY_SENTINEL"}],"usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":100,"cache_creation_input_tokens":20,"cache_creation":{"ephemeral_1h_input_tokens":4,"ephemeral_5m_input_tokens":16}}}}"#,
    "\n"
);

#[test]
fn declared_usage_sources_have_native_accounting_contracts() {
    use hide_agent_adapter::usage::{Support, TokenSource};
    for agent in Agent::ALL {
        let row = agent.adapter();
        let Support::Supported(source) = row.usage.tokens else {
            continue;
        };
        assert_eq!(source.format(), agent);
        // Hermes records no price and runs on any provider's models.
        assert_eq!(
            matches!(row.usage.cost, Support::Supported(_)),
            agent != Agent::Hermes
        );
        // An added declaration must choose an actual fixture here. These
        // assertions read each source through the public usage boundary.
        match source {
            TokenSource::ClaudeTranscript => {
                usage_native_identity_survives_file_copy_and_streaming_updates()
            }
            TokenSource::CodexRollout => usage_codex_cache_and_reasoning_are_not_added_twice(),
            TokenSource::GrokUpdates => {
                usage_grok_parent_includes_children_and_partial_cost_is_unknown()
            }
            TokenSource::PiSession | TokenSource::OmpSession => pi_or_omp_usage(agent),
            TokenSource::AntigravityTranscript => antigravity_usage(),
            TokenSource::HermesHook => hermes_calls_are_read_as_its_hook_told_them(),
            TokenSource::OpenCodeMessages => crate::opencode::usage_of_every_step(),
        }
    }
}

/// Two calls as agy 1.6.6 recorded them, prompts left out (with-hide/hide#4735).
const AGY_NAMED: &str = include_str!("../fixtures/usage/antigravity-1.6.6/transcript_full.jsonl");

/// Each planner step is one call; its input count already leaves out the
/// cache read, and it is the model's its record names, or no model's for
/// one before agy 1.5.19.
fn antigravity_usage() {
    let home = tempfile::tempdir().unwrap();
    let id = "a9c0e2f4-0000-4000-8000-000000000008";
    let file = hide_session::antigravity::transcript(
        &home.path().join(".gemini/antigravity-cli/brain"),
        id,
    );
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, concat!(
        "{\"step_index\":0,\"source\":\"USER_EXPLICIT\",\"type\":\"USER_INPUT\",\"status\":\"DONE\",\"created_at\":\"2026-10-01T12:00:00Z\",\"content\":\"PRIVATE_BODY_SENTINEL\"}\n",
        "{\"step_index\":1,\"source\":\"MODEL\",\"type\":\"PLANNER_RESPONSE\",\"status\":\"DONE\",\"created_at\":\"2026-10-01T12:00:01Z\",\"input_tokens\":2525,\"cache_read_tokens\":15528,\"output_tokens\":100,\"content\":\"PRIVATE_BODY_SENTINEL\"}\n",
    ).to_owned() + AGY_NAMED).unwrap();
    let listed = usage::list(
        &hide_session::Accounts::new(home.path()),
        Agent::Antigravity,
        0,
    )
    .unwrap();
    assert_eq!(listed.files.len(), 1);
    let (events, checkpoint) = usage_drain(home.path(), Agent::Antigravity, &file, None);
    assert_eq!(
        events
            .iter()
            .map(|event| (event.model.as_str(), event.tokens.output))
            .collect::<Vec<_>>(),
        [
            (usage::UNNAMED_MODEL, 100),
            ("gemini-4-neon-high", 517),
            ("gemini-4-carbon-medium", 1415),
        ]
    );
    let event = &events[0];
    assert_eq!(
        (
            event.tokens.input,
            event.tokens.cache_read,
            event.tokens.output
        ),
        (2525, 15528, 100)
    );
    assert_eq!(event.session, id);
    assert_eq!(event.recorded_cost_micro_usd, None);
    assert!(!format!("{event:?}").contains("PRIVATE_BODY_SENTINEL"));
    assert!(
        usage::read(
            &hide_session::Accounts::new(home.path()),
            Agent::Antigravity,
            &file,
            Some(checkpoint)
        )
        .unwrap()
        .events
        .is_empty()
    );
}

/// A model call as Hermes 1.1.1's `post_api_request` told it on 2026-12-26
/// and Hide's plugin hands it on, with `more` in its place.
fn hermes_call(more: serde_json::Value) -> serde_json::Value {
    let mut call = serde_json::json!({
        "request": "local-one:local-one:fa0998b6:api:1",
        "started_at": 1798275858.6420941, "ended_at": 1798275858.938689,
        "session": "local-one", "cwd": "/work/app",
        "model": "journey-model", "provider": "custom",
        "usage": {"input_tokens": 800, "output_tokens": 50, "cache_read_tokens": 200,
            "cache_write_tokens": 0, "cache_write_by_ttl": [], "reasoning_tokens": 10,
            "prompt_reported": true},
    });
    for (key, value) in more.as_object().unwrap() {
        call[key] = value.clone();
    }
    call
}

/// Hermes's own records hold no day, so its calls are read from the file
/// Hide keeps them in, through the step every agent's files take.
#[test]
fn hermes_calls_are_read_as_its_hook_told_them() {
    let home = tempfile::tempdir().unwrap();
    let accounts = hide_session::Accounts::new(home.path());
    let listed = usage::list(&accounts, Agent::Hermes, 0).unwrap();
    assert!(listed.files.is_empty(), "nothing before the first call");
    let calls = [
        hermes_call(serde_json::json!({})),
        // One Hermes makes in no turn: its session is not said.
        hermes_call(serde_json::json!({"request": "aux", "session": "", "cwd": null})),
    ];
    let now = 1_798_275_860_000;
    for call in calls {
        let event = usage::hermes::event(call).unwrap();
        usage::kept::keep(home.path(), Agent::Hermes, &[event], now).unwrap();
    }
    let listed = usage::list(&accounts, Agent::Hermes, 0).unwrap();
    let [file] = listed.files.as_slice() else {
        panic!("{listed:?}")
    };
    let path = hide_platform::path::from_wire(&file.path).unwrap();
    let (events, checkpoint) = usage_drain(home.path(), Agent::Hermes, &path, None);
    let [turn, aux] = events.as_slice() else {
        panic!("{events:?}")
    };
    assert_eq!(turn.at_ms, 1_798_275_858_938);
    assert_eq!(
        (turn.session.as_str(), turn.cwd.as_deref()),
        ("local-one", Some("/work/app"))
    );
    assert_eq!(
        (turn.model.as_str(), turn.provider.as_deref()),
        ("journey-model", Some("custom"))
    );
    assert_eq!(
        turn.tokens,
        usage::Tokens {
            input: 800,
            output: 50,
            cache_read: 200,
            cache_write: 0,
            cache_write_1h: 0,
            reasoning: Some(10),
        }
    );
    assert!(!turn.incomplete);
    assert_eq!(turn.recorded_cost_micro_usd, None);
    assert_eq!(
        (aux.session.as_str(), &aux.cwd),
        (usage::UNNAMED_SESSION, &None)
    );
    // Nothing new is read again, and what comes later is read alone.
    let later = hermes_call(serde_json::json!({"request": "local-one:local-one:fa0998b6:api:2"}));
    let later = usage::hermes::event(later).unwrap();
    usage::kept::keep(
        home.path(),
        Agent::Hermes,
        std::slice::from_ref(&later),
        now,
    )
    .unwrap();
    let (events, _) = usage_drain(home.path(), Agent::Hermes, &path, Some(checkpoint));
    assert_eq!(events, [later]);
}

/// A call has one key however often its hook is told, and another attempt
/// under the same request, which its provider answered too, has its own.
#[test]
fn a_hermes_call_is_known_by_its_request_and_its_start() {
    let key = |more| usage::hermes::event(hermes_call(more)).unwrap().key;
    let told = key(serde_json::json!({}));
    // Two builds may be told one call, so the recipe is fixed: SHA-256 over
    // each part after its length, the start in microseconds.
    assert_eq!(
        told,
        "61db7419432d8220bc4661354f26a6fd6c93175daabc9e24668f7e21cf3d5baa"
    );
    assert_eq!(told, key(serde_json::json!({"ended_at": 1798275859.0})));
    for other in [
        serde_json::json!({"started_at": 1798275858.643}),
        serde_json::json!({"request": "local-one:local-one:fa0998b6:api:2"}),
        serde_json::json!({"session": "local-two"}),
    ] {
        assert_ne!(told, key(other.clone()), "{other}");
    }
}

/// A call is a lower bound only when its provider did not say the whole
/// prompt; one that says something impossible is refused.
#[test]
fn a_hermes_call_whose_prompt_was_not_said_is_incomplete_and_never_zero() {
    let usage_with = |key: &str, value: serde_json::Value| {
        let mut call = hermes_call(serde_json::json!({}));
        call["usage"][key] = value;
        usage::hermes::event(call)
    };
    let unsaid = usage_with("prompt_reported", false.into()).unwrap();
    assert!(unsaid.incomplete);
    assert_eq!(unsaid.tokens.input, 800);
    // 0.23.4 has no such word: the plugin hands on null.
    let older = usage_with("prompt_reported", serde_json::Value::Null).unwrap();
    assert!(!older.incomplete);
    let nothing = usage::hermes::event(hermes_call(serde_json::json!({"usage": {
        "input_tokens": 0, "output_tokens": 5, "cache_read_tokens": 0, "cache_write_tokens": 0,
        "cache_write_by_ttl": [], "reasoning_tokens": 0, "prompt_reported": null}})));
    assert!(nothing.unwrap().incomplete);
    let none = usage::hermes::event(hermes_call(serde_json::json!({"usage": null}))).unwrap();
    assert!(none.incomplete);
    // The whole of what Hermes 1.1.1 told of a provider that names no
    // cache-write counter, as most do: nothing is missing.
    let told = serde_json::json!({"input_tokens": 800, "output_tokens": 50,
        "cache_read_tokens": 200, "cache_write_tokens": 0, "reasoning_tokens": 10,
        "request_count": 1, "cache_write_by_ttl": [], "cache_reported": true,
        "cache_write_reported": false, "prompt_reported": true, "prompt_tokens": 1000,
        "total_tokens": 1050});
    let event = usage::hermes::event(hermes_call(serde_json::json!({"usage": told}))).unwrap();
    assert!(!event.incomplete);
    let mut written = hermes_call(serde_json::json!({}));
    written["usage"]["cache_write_tokens"] = 300.into();
    written["usage"]["cache_write_by_ttl"] = serde_json::json!([["5m", 100], ["1h", 200]]);
    let written = usage::hermes::event(written).unwrap();
    assert_eq!(
        (written.tokens.cache_write, written.tokens.cache_write_1h),
        (300, 200)
    );
    assert_eq!(
        usage_with("reasoning_tokens", 51.into()),
        Err("tokens_inconsistent")
    );
    assert_eq!(
        usage_with("input_tokens", serde_json::Value::Null),
        Err("record_invalid")
    );
    for (more, refused) in [
        (serde_json::json!({"started_at": null}), "record_invalid"),
        (serde_json::json!({"ended_at": 0}), "timestamp_invalid"),
        (serde_json::json!({"model": ""}), "metadata_invalid"),
    ] {
        assert_eq!(usage::hermes::event(hermes_call(more)), Err(refused));
    }
}

/// agy's index in `home`, from the recorded 1.3.6 schema, with conversation
/// `id` placed by `uris` (agy's JSON list of workspace URIs).
fn agy_index(home: &std::path::Path, id: &str, uris: &str) {
    let folder = home.join(".gemini/antigravity-cli");
    fs::create_dir_all(&folder).unwrap();
    let database = rusqlite::Connection::open(folder.join("conversation_summaries.db")).unwrap();
    database
        .execute_batch(
            &fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/adapters/antigravity-1.3.6/summaries.sql"),
            )
            .unwrap(),
        )
        .unwrap();
    database
        .execute(
            "INSERT INTO conversation_summaries (conversation_id, title, last_modified_time, \
             workspace_uris, parent_conversation_id, last_user_input_time, app_data_dir) \
             VALUES (?1, 't', '2026-10-01 12:00:00+00:00', ?2, '', '2026-10-01 12:00:00+00:00', 'antigravity-cli')",
            rusqlite::params![id, uris],
        )
        .unwrap();
}

fn agy_transcript(home: &std::path::Path, id: &str) -> std::path::PathBuf {
    let file =
        hide_session::antigravity::transcript(&home.join(".gemini/antigravity-cli/brain"), id);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "{\"step_index\":1,\"source\":\"MODEL\",\"type\":\"PLANNER_RESPONSE\",\"status\":\"DONE\",\"created_at\":\"2026-10-01T12:00:01Z\",\"input_tokens\":7,\"output_tokens\":3}\n").unwrap();
    file
}

#[test]
fn an_agy_conversation_the_index_cannot_place_is_counted_under_no_project() {
    let home = tempfile::tempdir().unwrap();
    let id = "a9c0e2f4-0000-4000-8000-000000000009";
    agy_index(home.path(), id, "[]");
    let file = agy_transcript(home.path(), id);

    let (events, _) = usage_drain(home.path(), Agent::Antigravity, &file, None);

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].cwd, None);
}

#[test]
fn a_busy_agy_index_refuses_the_read_and_the_next_read_places_the_checkout() {
    let home = tempfile::tempdir().unwrap();
    let id = "a9c0e2f4-0000-4000-8000-00000000000a";
    let checkout = hide_platform::fs::identity::canonical(home.path())
        .unwrap()
        .join("repo");
    fs::create_dir(&checkout).unwrap();
    let wire = hide_platform::path::to_wire(&checkout).unwrap();
    let slash = if wire.starts_with('/') { "" } else { "/" };
    agy_index(
        home.path(),
        id,
        &serde_json::json!([format!("file://{slash}{wire}")]).to_string(),
    );
    let file = agy_transcript(home.path(), id);
    // agy holding its index for a write.
    let holder = rusqlite::Connection::open(
        home.path()
            .join(".gemini/antigravity-cli/conversation_summaries.db"),
    )
    .unwrap();
    holder.execute_batch("BEGIN EXCLUSIVE").unwrap();

    assert_eq!(
        usage::read(
            &hide_session::Accounts::new(home.path()),
            Agent::Antigravity,
            &file,
            None
        )
        .unwrap_err(),
        usage::Refusal::Database
    );

    drop(holder);
    let (events, _) = usage_drain(home.path(), Agent::Antigravity, &file, None);
    assert_eq!(events.len(), 1);
    // The checkout as the index names it, in this system's spelling.
    let placed = hide_platform::path::from_wire(&wire).unwrap();
    assert_eq!(events[0].cwd.as_deref(), placed.to_str());
}

fn pi_or_omp_usage(agent: Agent) {
    let home = tempfile::tempdir().unwrap();
    let root =
        hide_session::session_root(&hide_session::Accounts::new(home.path()), agent).unwrap();
    fs::create_dir_all(&root).unwrap();
    let file = root.join("session.jsonl");
    fs::write(&file, concat!(
        // A header without a time tells no copy apart: every call counts.
        "{\"type\":\"session\",\"id\":\"native-session\",\"cwd\":\"/work/app\"}\n",
        "{\"type\":\"message\",\"id\":\"native-message\",\"timestamp\":\"2026-10-01T12:00:00Z\",\"message\":{\"role\":\"assistant\",\"model\":\"native-model\",\"provider\":\"openai-codex\",\"usage\":{\"input\":10,\"output\":20,\"cacheRead\":900,\"cacheWrite\":30,\"cost\":{\"total\":0.25}}}}\n"
    )).unwrap();
    let (first, checkpoint) = usage_drain(home.path(), agent, &file, None);
    assert_eq!(first.len(), 1);
    let event = &first[0];
    assert_eq!(
        (
            event.tokens.input,
            event.tokens.output,
            event.tokens.cache_write,
            event.tokens.cache_read
        ),
        (10, 20, 30, 900)
    );
    assert_eq!(event.recorded_cost_micro_usd, Some(250_000));
    assert_eq!(event.provider.as_deref(), Some("openai-codex"));
    // The key ledgers already hold: another one counts a call again as soon
    // as its agent rewrites the file, which reads it from its start.
    assert_eq!(
        event.key,
        "d982c4312639337b64099f1d69afb757e7d0c4d5a540890f04a5efe9e943a048"
    );
    let copy = root.join("copy.jsonl");
    fs::copy(&file, &copy).unwrap();
    assert_eq!(
        usage_drain(home.path(), agent, &copy, None).0[0].key,
        event.key
    );
    assert!(
        usage::read(
            &hide_session::Accounts::new(home.path()),
            agent,
            &file,
            Some(checkpoint)
        )
        .unwrap()
        .events
        .is_empty()
    );
}

/// Pi 1.9.1 and omp 19.4.11 fork by writing the source's records, ids and
/// times kept, below a header of the fork's own, and a fork of that fork
/// copies them again (real files, 2026-12-27). Three calls were made here.
#[test]
fn a_pi_or_omp_fork_counts_only_the_calls_made_in_it() {
    let header = |id: &str, at: &str| {
        format!(
            "{{\"type\":\"session\",\"id\":\"{id}\",\"timestamp\":\"{at}\",\"cwd\":\"/work/app\"}}\n"
        )
    };
    let call = |id: &str, at: &str| {
        format!(
            "{{\"type\":\"message\",\"id\":\"{id}\",\"timestamp\":\"{at}\",\"message\":{{\"role\":\"assistant\",\"model\":\"native-model\",\"usage\":{{\"input\":10,\"output\":20}}}}}}\n"
        )
    };
    // The fork was made in the same second as the source's last call, and its
    // own first call in the very millisecond its header names: a tie is the
    // fork's, so no call is ever lost to it.
    let first = call("aaaaaaaa", "2026-10-01T12:00:01.100Z");
    let second = call("bbbbbbbb", "2026-10-01T12:00:01.900Z");
    let third = call("cccccccc", "2026-10-01T12:00:03.300Z");
    let files = [
        (
            "source",
            header("source", "2026-10-01T12:00:00.000Z") + &first,
        ),
        (
            "fork",
            header("fork", "2026-10-01T12:00:01.900Z") + &first + &second,
        ),
        (
            "fork-of-fork",
            header("fork-of-fork", "2026-10-01T12:00:03.000Z") + &first + &second + &third,
        ),
    ];
    for agent in [Agent::Pi, Agent::Omp] {
        let home = tempfile::tempdir().unwrap();
        let root =
            hide_session::session_root(&hide_session::Accounts::new(home.path()), agent).unwrap();
        fs::create_dir_all(&root).unwrap();
        let mut counted = Vec::new();
        for (name, text) in &files {
            let path = root.join(format!("{name}.jsonl"));
            fs::write(&path, text).unwrap();
            for event in usage_drain(home.path(), agent, &path, None).0 {
                counted.push((event.session, event.at_ms));
            }
        }
        assert_eq!(
            counted,
            [
                ("source".to_owned(), 1_790_856_001_000),
                ("fork".to_owned(), 1_790_856_001_000),
                ("fork-of-fork".to_owned(), 1_790_856_003_000),
            ],
            "{agent:?}"
        );
    }
}

#[test]
fn usage_rewritten_file_rescans_and_large_batches_resume_without_loss() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".claude/projects");
    fs::create_dir_all(&root).unwrap();
    let path = root.join("rewrite.jsonl");
    fs::write(&path, CLAUDE).unwrap();
    let first = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &path,
        None,
    )
    .unwrap();
    // Rewrite the same inode and length, then grow it. A size-only resume
    // would miss the changed first event entirely.
    fs::write(&path, CLAUDE.replace("request-a", "request-b") + CLAUDE).unwrap();
    let rewritten = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &path,
        Some(first.checkpoint),
    )
    .unwrap();
    assert!(rewritten.rescanned);
    let mut rewritten_events = rewritten.events;
    if rewritten.has_more {
        rewritten_events.extend(
            usage_drain(
                home.path(),
                Agent::Claude,
                &path,
                Some(rewritten.checkpoint),
            )
            .0,
        );
    }
    assert_eq!(rewritten_events.len(), 2);
    assert_ne!(rewritten_events[0].key, first.events[0].key);

    fs::write(&path, CLAUDE.repeat(12_000)).unwrap();
    assert_eq!(
        usage_drain(home.path(), Agent::Claude, &path, None).0.len(),
        12_000
    );
    let mut saved = None;
    let mut count = 0;
    let mut steps = 0;
    loop {
        let step = usage::read(
            &hide_session::Accounts::new(home.path()),
            Agent::Claude,
            &path,
            saved,
        )
        .unwrap();
        assert!(step.events.len() <= 8192);
        assert!(step.read_bytes <= 1024 * 1024);
        count += step.events.len();
        steps += 1;
        if !step.has_more {
            break;
        }
        saved = Some(step.checkpoint);
        assert!(steps < 12_001, "each step must make progress");
    }
    assert_eq!(count, 12_000);
    assert!(steps > 1);
}

#[test]
fn usage_read_resumes_torn_records_without_persisting_their_body() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".claude/projects");
    fs::create_dir_all(&root).unwrap();
    let path = root.join("session.jsonl");
    let split = CLAUDE.len() - 20;
    fs::write(&path, &CLAUDE[..split]).unwrap();
    let first = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &path,
        None,
    )
    .unwrap();
    assert!(first.events.is_empty());
    assert!(!first.has_more);
    assert_eq!(first.checkpoint.offset, 0);
    let checkpoint = serde_json::to_string(&first.checkpoint).unwrap();
    assert!(!checkpoint.contains("PRIVATE_BODY_SENTINEL"));
    fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(&CLAUDE.as_bytes()[split..])
        .unwrap();
    let second = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &path,
        Some(serde_json::from_str(&checkpoint).unwrap()),
    )
    .unwrap();
    assert_eq!(second.events.len(), 1);
    let event = &second.events[0];
    assert_eq!(
        (
            event.tokens.input,
            event.tokens.output,
            event.tokens.cache_read,
            event.tokens.cache_write,
            event.tokens.cache_write_1h
        ),
        (10, 5, 100, 20, 4)
    );
    assert!(
        !serde_json::to_string(&second)
            .unwrap()
            .contains("PRIVATE_BODY_SENTINEL")
    );
    let third = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &path,
        Some(second.checkpoint),
    )
    .unwrap();
    assert!(third.events.is_empty());
}

#[test]
fn usage_native_identity_survives_file_copy_and_streaming_updates() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".claude/projects");
    fs::create_dir_all(&root).unwrap();
    let a = root.join("a.jsonl");
    let b = root.join("b.jsonl");
    fs::write(&a, CLAUDE).unwrap();
    fs::write(
        &b,
        CLAUDE.replace("\"output_tokens\":5", "\"output_tokens\":8"),
    )
    .unwrap();
    let a = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &a,
        None,
    )
    .unwrap();
    let b = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &b,
        None,
    )
    .unwrap();
    assert_eq!(a.events[0].key, b.events[0].key);
    assert_eq!(b.events[0].tokens.output, 8);
}

#[test]
fn usage_oversized_record_advances_in_bounded_steps_and_reports_its_loss() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".claude/projects");
    fs::create_dir_all(&root).unwrap();
    let path = root.join("large.jsonl");
    let mut bytes = vec![b'x'; 2 * 1024 * 1024 + 3];
    bytes.push(b'\n');
    bytes.extend_from_slice(CLAUDE.as_bytes());
    fs::write(&path, bytes).unwrap();
    let first = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &path,
        None,
    )
    .unwrap();
    assert!(first.read_bytes <= 1024 * 1024);
    assert_eq!(first.skipped.get("record_capacity"), Some(&1));
    assert_eq!(first.skipped.len(), 1);
    assert!(first.events.is_empty());
    assert!(first.has_more);
    let second = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &path,
        Some(first.checkpoint),
    )
    .unwrap();
    assert!(second.read_bytes <= 1024 * 1024);
    assert!(second.events.is_empty());
    assert!(second.skipped.is_empty());
    assert!(second.has_more);
    // Accounting follows the checkpoint to EOF: the 10ms page may yield
    // after the discarded suffix, before it consumes the valid event.
    let (events, checkpoint) =
        usage_drain(home.path(), Agent::Claude, &path, Some(second.checkpoint));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].session, "session-a");
    assert_eq!(events[0].model, "claude-fixture");
    assert_eq!(
        (
            events[0].tokens.input,
            events[0].tokens.output,
            events[0].tokens.cache_read,
            events[0].tokens.cache_write,
            events[0].tokens.cache_write_1h,
        ),
        (10, 5, 100, 20, 4)
    );
    assert_eq!(serde_json::to_value(&checkpoint).unwrap()["finished"], true);
    let eof = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Claude,
        &path,
        Some(checkpoint),
    )
    .unwrap();
    assert!(eof.events.is_empty());
    assert!(eof.skipped.is_empty());
    assert!(!eof.has_more);
}

#[test]
fn usage_discovery_includes_subagents_and_archived_sessions_and_refuses_escape() {
    let home = tempfile::tempdir().unwrap();
    let child = home
        .path()
        .join(".claude/projects")
        .join("project/session/subagents/agent-a.jsonl");
    fs::create_dir_all(child.parent().unwrap()).unwrap();
    fs::write(&child, CLAUDE).unwrap();
    assert_eq!(
        usage::list(&hide_session::Accounts::new(home.path()), Agent::Claude, 0)
            .unwrap()
            .files
            .len(),
        1
    );
    let archive = home.path().join(".codex/archived_sessions/archive.jsonl");
    fs::create_dir_all(archive.parent().unwrap()).unwrap();
    fs::write(&archive, "").unwrap();
    assert_eq!(
        usage::list(&hide_session::Accounts::new(home.path()), Agent::Codex, 0)
            .unwrap()
            .files
            .len(),
        1
    );
    assert_eq!(
        usage::read(
            &hide_session::Accounts::new(home.path()),
            Agent::Claude,
            &archive,
            None
        )
        .unwrap_err(),
        usage::Refusal::OutsideRoot
    );
}

#[test]
fn usage_codex_cache_and_reasoning_are_not_added_twice() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(".codex/sessions").join("rollout.jsonl");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, concat!(
        "{\"type\":\"session_meta\",\"payload\":{\"id\":\"session-a\",\"cwd\":\"/work/app\"}}\n",
        "{\"type\":\"turn_context\",\"payload\":{\"model\":\"model-a\"}}\n",
        "{\"type\":\"event_msg\",\"timestamp\":\"2026-10-01T12:00:00Z\",\"payload\":{\"type\":\"token_count\",\"info\":{\"last_token_usage\":{\"input_tokens\":100,\"cached_input_tokens\":80,\"output_tokens\":10,\"reasoning_output_tokens\":3},\"total_token_usage\":{\"input_tokens\":100,\"cached_input_tokens\":80,\"output_tokens\":10,\"reasoning_output_tokens\":3}}}}\n"
    )).unwrap();
    let (events, _) = usage_drain(home.path(), Agent::Codex, &path, None);
    assert_eq!(events.len(), 1);
    let t = &events[0].tokens;
    assert_eq!(
        (t.input, t.output, t.cache_read, t.reasoning),
        (20, 10, 80, Some(3))
    );
}

#[test]
fn usage_grok_parent_includes_children_and_partial_cost_is_unknown() {
    let home = tempfile::tempdir().unwrap();
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/usage/grok-parent-child");
    let mut events = Vec::new();
    for name in ["parent", "child"] {
        let dir = home.path().join(".grok/sessions").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::copy(
            fixture.join(format!("{name}-summary.json")),
            dir.join("summary.json"),
        )
        .unwrap();
        fs::copy(
            fixture.join(format!("{name}-updates.jsonl")),
            dir.join("updates.jsonl"),
        )
        .unwrap();
        let step = usage::read(
            &hide_session::Accounts::new(home.path()),
            Agent::Grok,
            &dir.join("updates.jsonl"),
            None,
        )
        .unwrap();
        events.extend(step.events);
    }
    // The parent's own PromptUsage is the oracle, not parent + child usage.
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.at_ms, 1_790_856_000_000);
    assert_eq!(
        (
            event.tokens.input,
            event.tokens.output,
            event.tokens.cache_read,
            event.tokens.reasoning,
            event.recorded_cost_micro_usd
        ),
        (14_544, 819, 90_752, Some(658), Some(79_378))
    );
    let dir = home.path().join(".grok/sessions").join("parent");
    let original = fs::read_to_string(dir.join("updates.jsonl")).unwrap();
    for flag in ["usageIsIncomplete", "costIsPartial"] {
        let mut record: serde_json::Value = serde_json::from_str(&original).unwrap();
        record["params"]["update"]["usage"][flag] = true.into();
        fs::write(dir.join("updates.jsonl"), format!("{record}\n")).unwrap();
        let partial = usage::read(
            &hide_session::Accounts::new(home.path()),
            Agent::Grok,
            &dir.join("updates.jsonl"),
            None,
        )
        .unwrap();
        assert_eq!(partial.events[0].tokens, event.tokens);
        assert!(partial.events[0].incomplete);
        assert_eq!(partial.events[0].recorded_cost_micro_usd, None);
    }
}

#[test]
fn usage_codex_native_responses_exclude_inherited_records_and_repeated_notifications() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(".codex/sessions").join("rollout.jsonl");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut records = vec![
        serde_json::json!({"type":"session_meta","payload":{"id":"child","forked_from_id":"parent"}}),
        serde_json::json!({"type":"turn_context","payload":{"model":"model-a"}}),
    ];
    for thread in ["parent", "child"] {
        records.push(serde_json::json!({"type":"token_usage_record","timestamp":"2026-10-01T12:00:00Z",
            "payload":{"thread_id":thread,"response_id":"response-a","usage":
                {"input_tokens":100,"cached_input_tokens":80,"output_tokens":10,"reasoning_output_tokens":3}}}));
    }
    records.push(
        serde_json::json!({"type":"event_msg","payload":{"type":"token_count","info":{
        "last_token_usage":{"input_tokens":100,"output_tokens":10},
        "total_token_usage":{"input_tokens":100,"output_tokens":10}}}}),
    );
    fs::write(
        &path,
        records.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    let (events, _) = usage_drain(home.path(), Agent::Codex, &path, None);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].session, "child");
    assert_eq!(events[0].tokens.input, 20);
}

#[test]
fn usage_codex_legacy_fork_is_reported_and_synthetic_totals_never_count() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(".codex/sessions").join("rollout.jsonl");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let count = serde_json::json!({"type":"event_msg","ordinal":43,"timestamp":"2026-10-01T12:00:00Z",
        "payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"output_tokens":10},
        "total_token_usage":{"input_tokens":100,"output_tokens":10}}}});
    let model = serde_json::json!({"type":"turn_context","payload":{"model":"model-a"}});
    let mut meta = serde_json::json!({"type":"session_meta","payload":{"id":"child","forked_from_id":"parent"}});
    fs::write(&path, format!("{meta}\n{model}\n{count}\n")).unwrap();
    // This fixture expects a reported loss, so inspect every bounded page
    // rather than using usage_drain, which requires no skipped records.
    let mut saved = None;
    let mut missing_boundary = 0;
    for page in 0..100 {
        let step = usage::read(
            &hide_session::Accounts::new(home.path()),
            Agent::Codex,
            &path,
            saved,
        )
        .unwrap();
        assert!(step.read_bytes <= 1024 * 1024);
        assert!(step.events.is_empty());
        assert!(
            step.skipped
                .keys()
                .all(|key| key == "fork_boundary_missing")
        );
        missing_boundary += step
            .skipped
            .get("fork_boundary_missing")
            .copied()
            .unwrap_or(0);
        if !step.has_more {
            break;
        }
        saved = Some(step.checkpoint);
        assert!(page < 99, "bounded fixture did not finish");
    }
    assert_eq!(missing_boundary, 1);
    meta["payload"]["forked_from_ordinal_exclusive"] = 42.into();
    let mut inherited = count.clone();
    inherited["ordinal"] = 41.into();
    let synthetic = serde_json::json!({"type":"event_msg","ordinal":44,"payload":{"type":"token_count","info":{
        "last_token_usage":{"total_tokens":10000},"total_token_usage":{"total_tokens":20000}}}});
    fs::write(
        &path,
        format!("{meta}\n{model}\n{inherited}\n{count}\n{synthetic}\n"),
    )
    .unwrap();
    let (events, _) = usage_drain(home.path(), Agent::Codex, &path, None);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].tokens.input, 100);
}

// A read is one bounded page, even for a two-line Pi/omp session: the
// metadata can exhaust its time slice before the message is consumed.
// Complete accounting follows its checkpoint, not a retry of the read.
fn usage_drain(
    home: &std::path::Path,
    agent: Agent,
    path: &std::path::Path,
    checkpoint: Option<usage::Checkpoint>,
) -> (Vec<usage::Event>, usage::Checkpoint) {
    let mut saved = checkpoint;
    let mut events = Vec::new();
    for _ in 0..100 {
        let step = usage::read(&hide_session::Accounts::new(home), agent, path, saved).unwrap();
        assert!(step.read_bytes <= 1024 * 1024);
        assert!(step.skipped.is_empty(), "{:?}", step.skipped);
        assert!(
            !serde_json::to_string(&step)
                .unwrap()
                .contains("PRIVATE_BODY_SENTINEL")
        );
        events.extend(step.events);
        if !step.has_more {
            return (events, step.checkpoint);
        }
        saved = Some(step.checkpoint);
    }
    panic!("bounded fixture did not finish");
}

/// The core keeps each file's checkpoint in its usage ledger, and a build
/// that still read OpenCode wrote every checkpoint with OpenCode's database
/// cursor beside it. Such a checkpoint still loads as the same checkpoint,
/// and the read resumes from it with nothing counted twice.
#[test]
fn a_checkpoint_saved_with_the_retired_database_cursor_still_resumes() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".claude/projects");
    fs::create_dir_all(&root).unwrap();
    let file = root.join("a.jsonl");
    fs::write(&file, CLAUDE).unwrap();
    let (events, checkpoint) = usage_drain(home.path(), Agent::Claude, &file, None);
    assert_eq!(events.len(), 1);
    let mut saved = serde_json::to_value(&checkpoint).unwrap();
    saved["database"] =
        serde_json::json!({"after_time": 0, "after_id": "", "horizon": null, "active": null});
    let saved: usage::Checkpoint = serde_json::from_value(saved).unwrap();
    assert_eq!(saved, checkpoint);
    let (again, _) = usage_drain(home.path(), Agent::Claude, &file, Some(saved));
    assert!(again.is_empty());
}

/// A Grok step reads `summary.json` beside its records within the same one
/// MiB, which also holds both witness checks; what is left must reach one
/// whole record at the line cap, or the step would end where it began.
#[test]
fn a_grok_summary_leaves_every_step_room_for_a_whole_record_or_is_refused() {
    const MIB: u64 = hide_session::SESSION_INCREMENT_READ_LIMIT_BYTES;
    let line = hide_session::SESSION_LINE_LIMIT_BYTES as u64;
    // Two 256-byte witness windows, checked before and after the records.
    let largest = MIB - 4 * 256 - (line + 1);
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".grok/sessions").join("session");
    fs::create_dir_all(&dir).unwrap();
    let updates = dir.join("updates.jsonl");
    // A 200 KiB record: under the line cap, so it must be read whole.
    let record = format!("{}\n", serde_json::json!({"pad": "x".repeat(200 * 1024)}));
    fs::write(&updates, &record).unwrap();
    let summary = |bytes: u64| {
        let empty = serde_json::json!({"info": {"id": "session", "cwd": "/work"}, "pad": ""});
        let pad = bytes - empty.to_string().len() as u64;
        let value = serde_json::json!({"info": {"id": "session", "cwd": "/work"}, "pad": "x".repeat(pad as usize)});
        assert_eq!(value.to_string().len() as u64, bytes);
        fs::write(dir.join("summary.json"), value.to_string()).unwrap();
    };

    summary(largest);
    let step = usage::read(
        &hide_session::Accounts::new(home.path()),
        Agent::Grok,
        &updates,
        None,
    )
    .unwrap();
    assert_eq!(step.checkpoint.offset, record.len() as u64);
    assert!(!step.has_more);
    assert!(step.read_bytes <= MIB, "{} bytes read", step.read_bytes);

    // Past it (900 KiB, a whole MiB less one KiB, a whole MiB) the step
    // refuses before reading a record, rather than spinning in place.
    for bytes in [largest + 1, 900 * 1024, MIB - 1024, MIB] {
        summary(bytes);
        assert_eq!(
            usage::read(
                &hide_session::Accounts::new(home.path()),
                Agent::Grok,
                &updates,
                None
            )
            .unwrap_err(),
            usage::Refusal::Capacity,
            "a {bytes}-byte summary"
        );
    }
}
