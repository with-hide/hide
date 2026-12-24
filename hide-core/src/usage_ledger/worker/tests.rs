use super::*;
use hide_ai::{AiUsageSink, ModelTokens};
use hide_node_link::{LinkAnswer, LinkError, sessions::ReaderFeatures};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

struct OwnNode {
    env: hide_host::serve::Env,
    features: ReaderFeatures,
    calls: AtomicUsize,
    fail_read: AtomicBool,
}

impl OwnNode {
    fn new(home: &std::path::Path) -> Self {
        Self {
            env: hide_host::serve::Env::standalone(Some(home.to_owned())),
            features: ReaderFeatures::implemented(),
            calls: AtomicUsize::new(0),
            fail_read: AtomicBool::new(false),
        }
    }
}

impl NodeLink for OwnNode {
    fn reader_features(&self) -> Option<&ReaderFeatures> {
        Some(&self.features)
    }
    fn call(&self, call: Call, _: Duration) -> Result<LinkAnswer, LinkError> {
        assert!(matches!(
            call,
            Call::UsageFiles { .. } | Call::UsageRead { .. }
        ));
        self.calls.fetch_add(1, Ordering::SeqCst);
        if matches!(call, Call::UsageRead { .. }) && self.fail_read.load(Ordering::SeqCst) {
            return Err(LinkError::Unknown(
                "private path and body never reach diagnostics".into(),
            ));
        }
        hide_host::serve::handle_in(call, &self.env)
            .map(LinkAnswer::Parsed)
            .map_err(LinkError::Refused)
    }
}

fn fixture(home: &std::path::Path, id: &str) -> PathBuf {
    fixture_at(home, id, jiff::Timestamp::now())
}

fn fixture_at(home: &std::path::Path, id: &str, at: jiff::Timestamp) -> PathBuf {
    let folder = home.join(".claude/projects");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{id}.jsonl"));
    let line = serde_json::json!({"type":"assistant", "sessionId":"fixture", "requestId":id, "timestamp":at.to_string(), "message":{"id":id,"model":"fixture-model","content":[{"text":"PRIVATE_BODY_SENTINEL"}],"usage":{"input_tokens":10,"output_tokens":20,"cache_read_input_tokens":900,"cache_creation_input_tokens":30}}});
    std::fs::write(&path, format!("{line}\n")).unwrap();
    path
}

fn finish(engine: &mut Engine, node: &OwnNode) -> Report {
    for _ in 0..300 {
        engine.step(
            node,
            Activity {
                visible: true,
                open: true,
            },
        );
        if engine.readers[0]
            .agents
            .iter()
            .all(|work| !work.progress.reading)
        {
            return engine.report(true, &Default::default());
        }
    }
    panic!("fixture backfill did not complete");
}

#[test]
fn usage_worker_resumes_a_partly_read_unchanged_file_after_restart() {
    let home = tempfile::tempdir().unwrap();
    let source = fixture(home.path(), "first");
    let template: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&source).unwrap()).unwrap();
    let mut body = String::new();
    for i in 0..5000 {
        let mut line = template.clone();
        line["requestId"] = format!("request-{i}").into();
        line["message"]["id"] = format!("message-{i}").into();
        body.push_str(&line.to_string());
        body.push('\n');
    }
    std::fs::write(&source, body).unwrap();
    let path = home.path().join("ledger.sqlite3");
    let node = OwnNode::new(home.path());
    let mut first = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    for _ in 0..100 {
        first.step(
            &node,
            Activity {
                visible: true,
                open: true,
            },
        );
        if first.readers[0].agents.iter().any(|work| {
            work.active
                .as_ref()
                .is_some_and(|(_, saved)| saved.is_some())
        }) {
            break;
        }
    }
    let partial = first
        .store
        .daily()
        .unwrap()
        .iter()
        .map(|row| row.totals.calls)
        .sum::<u64>();
    assert!(partial > 0 && partial < 5000);
    drop(first);
    let mut restarted = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    // A transient refusal after that persisted partial read must not turn
    // its unchanged stamp into an EOF proof either.
    node.fail_read.store(true, Ordering::SeqCst);
    for _ in 0..100 {
        restarted.step(
            &node,
            Activity {
                visible: true,
                open: true,
            },
        );
        if restarted.readers[0]
            .agents
            .iter()
            .any(|work| work.progress.failure.is_some())
        {
            break;
        }
    }
    assert!(restarted.readers[0].agents.iter().any(|work| work.progress.reading && work.progress.failure == Some("usage_read_failed")));
    drop(restarted);
    node.fail_read.store(false, Ordering::SeqCst);
    let mut restarted = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    assert_eq!(
        finish(&mut restarted, &node)
            .projection
            .unwrap()
            .year
            .all
            .amount
            .calls,
        5000
    );
}

#[test]
fn usage_worker_keeps_totals_after_restart_copy_and_source_deletion() {
    let home = tempfile::tempdir().unwrap();
    let source = fixture(home.path(), "first");
    let path = home.path().join("ledger.sqlite3");
    let node = OwnNode::new(home.path());
    let mut first = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    let report = finish(&mut first, &node);
    let amount = &report.projection.as_ref().unwrap().year.all.amount;
    assert_eq!(amount.calls, 1);
    assert_eq!(amount.new_tokens, 60);
    assert_eq!(amount.tokens.cache_read, 900);
    assert!(
        !serde_json::to_string(report.projection.as_ref().unwrap().as_ref())
            .unwrap()
            .contains("PRIVATE_BODY_SENTINEL")
    );
    drop(first);

    let copy = source.with_file_name("copied.jsonl");
    std::fs::copy(&source, &copy).unwrap();
    std::fs::remove_file(&source).unwrap();
    let mut restarted = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    for _ in 0..100 {
        restarted.step(
            &node,
            Activity {
                visible: true,
                open: true,
            },
        );
    }
    assert_eq!(
        &restarted
            .report(true, &Default::default())
            .projection
            .unwrap()
            .year
            .all
            .amount,
        amount
    );
    assert!(
        restarted
            .store
            .checkpoint("physical-device", Agent::Claude, source.to_str().unwrap())
            .unwrap()
            .is_none(),
        "gone files release cursor capacity while their totals remain"
    );
    std::fs::remove_file(copy).unwrap();
    drop(restarted);
    assert_eq!(
        Engine::open(&path, "physical-device".into(), AiUsageQueue::new())
            .unwrap()
            .report(true, &Default::default())
            .projection
            .unwrap()
            .year
            .all
            .amount,
        *amount
    );
}

#[test]
fn usage_worker_refusal_keeps_backfill_open_and_recovers_from_durable_progress() {
    let home = tempfile::tempdir().unwrap();
    fixture(home.path(), "first");
    let path = home.path().join("ledger.sqlite3");
    let node = OwnNode::new(home.path());
    node.fail_read.store(true, Ordering::SeqCst);
    let mut first = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    for _ in 0..100 {
        first.step(
            &node,
            Activity {
                visible: true,
                open: false,
            },
        );
    }
    let failed = first.report(true, &Default::default());
    let claude = failed
        .progress
        .iter()
        .find(|row| row.agent == Agent::Claude)
        .unwrap();
    assert!(claude.reading);
    assert_eq!(claude.failure, Some("usage_read_failed"));
    assert_eq!(failed.projection.unwrap().year.all.amount.calls, 0);
    drop(first);
    node.fail_read.store(false, Ordering::SeqCst);
    let mut restarted = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    assert_eq!(
        finish(&mut restarted, &node)
            .projection
            .unwrap()
            .year
            .all
            .amount
            .calls,
        1
    );
}

#[test]
fn usage_worker_sleeps_without_windows_and_joins_when_its_owner_ends() {
    let home = tempfile::tempdir().unwrap();
    fixture(home.path(), "first");
    let node = Arc::new(OwnNode::new(home.path()));
    let (sent, received) = std::sync::mpsc::channel();
    let worker = Worker::spawn(
        home.path().join("ledger.sqlite3"),
        "physical-device".into(),
        node.clone(),
        AiUsageQueue::new(),
        move |report| {
            sent.send(report).unwrap();
        },
    )
    .unwrap();
    received.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(node.calls.load(Ordering::SeqCst), 0);
    drop(worker);
    assert!(matches!(
        received.recv_timeout(Duration::from_secs(2)),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
    ));
    assert_eq!(node.calls.load(Ordering::SeqCst), 0);
}

/// PRD lane-two-columns B31, B33: a usage store that cannot open reports the
/// projects' costs as failed, so the tile says so instead of waiting.
#[test]
fn a_usage_store_that_cannot_open_reports_the_costs_failed() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("not-a-folder");
    std::fs::write(&file, "").unwrap();
    let node = Arc::new(OwnNode::new(home.path()));
    let (sent, received) = std::sync::mpsc::channel();
    let worker = Worker::spawn(
        file.join("ledger.sqlite3"),
        "physical-device".into(),
        node,
        AiUsageQueue::new(),
        move |report| {
            let _ = sent.send(report);
        },
    )
    .unwrap();
    let report = received.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(report.failure.is_some());
    assert_eq!(
        report.projects,
        ProjectCosts {
            failed: true,
            ..ProjectCosts::default()
        }
    );
    drop(worker);
}

fn queue_with(feature: &str, models: &[ModelTokens]) -> Arc<AiUsageQueue> {
    let queue = AiUsageQueue::new();
    queue.attempt(feature, hide_ai::ProviderId::CLAUDE, models);
    queue
}

fn answered() -> ModelTokens {
    ModelTokens {
        model: "claude-fixture".into(),
        input: 100,
        output: 20,
        cache_read: 0,
        cache_write: 0,
        cache_write_1h: 0,
        reasoning: None,
        lower_bound: false,
    }
}

#[test]
fn hide_ai_calls_are_stored_while_hidden_and_make_no_new_report_until_a_window_shows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let queue = queue_with("context_label", &[answered()]);
    let mut engine = Engine::open(&path, "physical-device".into(), Arc::clone(&queue)).unwrap();
    let before = engine.report(false, &Default::default());
    // The batch is written, but nothing a hidden window shows has moved.
    queue.attempt("context_label", hide_ai::ProviderId::CLAUDE, &[answered()]);
    engine.flush_ai(true);
    assert!(engine.ai_dirty);
    assert_eq!(engine.report(false, &Default::default()), before);
    // The newest is read the moment a window shows.
    let shown = engine.report(true, &Default::default());
    assert_ne!(shown, before);
    let day = shown
        .projection
        .unwrap()
        .year
        .all
        .days
        .last()
        .cloned()
        .unwrap();
    assert_eq!(day.hide_ai.unwrap().features[0].amount.calls, 2);
    assert!(!engine.ai_dirty);
}

#[test]
fn hide_ai_is_read_back_after_a_restart_and_a_second_batch_adds_to_the_day() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let queue = AiUsageQueue::new();
    let mut engine = Engine::open(&path, "physical-device".into(), Arc::clone(&queue)).unwrap();
    queue.attempt("context_label", hide_ai::ProviderId::CLAUDE, &[answered()]);
    engine.flush_ai(true);
    queue.attempt("worktree_name", hide_ai::ProviderId::CLAUDE, &[answered()]);
    queue.attempt("context_label", hide_ai::ProviderId::CLAUDE, &[]);
    engine.flush_ai(true);
    drop(engine);
    let mut restarted = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    let day = restarted
        .report(true, &Default::default())
        .projection
        .unwrap()
        .year
        .all
        .days
        .last()
        .cloned()
        .unwrap();
    let hide_ai = day.hide_ai.unwrap();
    assert_eq!(hide_ai.amount.calls, 2);
    assert_eq!(hide_ai.unknown_calls, 1);
    let ids: Vec<_> = hide_ai
        .features
        .iter()
        .map(|f| f.feature.as_str())
        .collect();
    assert_eq!(ids, ["labels", "issue"]);
}

#[test]
fn a_flush_writes_at_most_once_a_second_unless_it_is_the_last() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let queue = AiUsageQueue::new();
    let mut engine = Engine::open(&path, "physical-device".into(), Arc::clone(&queue)).unwrap();
    queue.attempt("context_label", hide_ai::ProviderId::CLAUDE, &[answered()]);
    engine.flush_ai(false);
    assert!(
        !engine.ai_dirty,
        "a second has not passed since the engine opened"
    );
    engine.flush_ai(true);
    assert!(engine.ai_dirty);
}

/// PRD lane-two-columns B31: a project the core names gets its seven days
/// from the calls the ledger holds, whose session ran in its checkouts; a
/// project no call ran in gets none, and the same names build nothing new.
#[test]
fn the_report_carries_the_named_projects_costs() {
    let home = tempfile::tempdir().unwrap();
    let source = fixture(home.path(), "cwd");
    let mut line: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&source).unwrap()).unwrap();
    line["cwd"] = "/work/hide/src".into();
    std::fs::write(&source, format!("{line}\n")).unwrap();
    let node = OwnNode::new(home.path());
    let mut engine = Engine::open(
        &home.path().join("ledger.sqlite3"),
        "physical-device".into(),
        AiUsageQueue::new(),
    )
    .unwrap();
    finish(&mut engine, &node);
    let projects = Arc::new(vec![
        ProjectRoots {
            workspace_id: "hide".into(),
            roots: vec!["/work/hide".into()],
        },
        ProjectRoots {
            workspace_id: "quiet".into(),
            roots: vec!["/work/quiet".into()],
        },
    ]);
    let unnamed = engine.report(true, &Arc::default()).projects;
    assert_eq!(
        (unnamed.built, unnamed.failed),
        (None, false),
        "no project named yet: no project's cost is known, not zero (B33)"
    );
    // mission-134: the sessions' weeks need no project, so a bot's week is
    // read before any project is named.
    assert_eq!(
        unnamed
            .sessions
            .unwrap()
            .weeks
            .iter()
            .map(|week| week.session_id.as_str())
            .collect::<Vec<_>>(),
        ["fixture"]
    );
    let report = engine.report(true, &projects);
    let built = report.projects.built.clone().unwrap();
    assert_eq!(
        built
            .iter()
            .map(|cost| cost.workspace_id.as_str())
            .collect::<Vec<_>>(),
        ["hide"]
    );
    let hide = &built[0];
    assert_eq!(hide.days.len(), 7);
    assert!(hide.waiting, "no price table read yet, so no amount");
    let again = engine.report(true, &Arc::new((*projects).clone()));
    assert!(
        Arc::ptr_eq(&built, again.projects.built.as_ref().unwrap()),
        "nothing moved, nothing built"
    );
}

/// PRD lane-two-columns B31: a project's published cost moves with what its
/// calls of the last days cost. A later view of a Claude call that raises
/// no token count changes nothing and builds nothing; one that raises the
/// output reprices the call; older history read in leaves the cost as built.
#[test]
fn a_projects_cost_moves_only_with_a_call_of_its_days() {
    let home = tempfile::tempdir().unwrap();
    let node = OwnNode::new(home.path());
    let mut engine = Engine::open(
        &home.path().join("ledger.sqlite3"),
        "physical-device".into(),
        AiUsageQueue::new(),
    )
    .unwrap();
    let now = crate::links::now_ms();
    // Micro-USD per token: input 1, output 10, cache read 0.1, cache write 2.
    engine.prices = Cache {
        attempted_at: Some(now),
        table: Some(
            super::super::prices::Table::parse(
                br#"{"fixture-model":{"litellm_provider":"anthropic","input_cost_per_token":0.000001,"output_cost_per_token":0.00001,"cache_read_input_token_cost":0.0000001,"cache_creation_input_token_cost":0.000002}}"#,
                now,
            )
            .unwrap(),
        ),
    };
    // One call's views, each line a later view of the same native call.
    let views = |id: &str, at: jiff::Timestamp, outputs: &[u64]| {
        let path = fixture_at(home.path(), id, at);
        let mut line: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        line["cwd"] = "/work/hide".into();
        let mut body = String::new();
        for output in outputs {
            line["message"]["usage"]["output_tokens"] = (*output).into();
            body.push_str(&format!("{line}\n"));
        }
        std::fs::write(&path, body).unwrap();
    };
    let projects = Arc::new(vec![ProjectRoots {
        workspace_id: "hide".into(),
        roots: vec!["/work/hide".into()],
    }]);
    let published = |engine: &mut Engine| {
        for work in &mut engine.readers[0].agents {
            work.listed = None;
        }
        for _ in 0..60 {
            engine.step(
                &node,
                Activity {
                    visible: true,
                    open: true,
                },
            );
        }
        // Not the rebuild wait this test is about.
        engine.costs.built = None;
        let built = engine.report(true, &projects).projects.built.unwrap();
        let calls = engine
            .store
            .daily()
            .unwrap()
            .iter()
            .map(|row| row.totals.calls)
            .sum::<u64>();
        (built[0].micro_usd, calls, built)
    };

    let at = jiff::Timestamp::now();
    views("call", at, &[20]);
    // 10 input + 200 output + 90 cache read + 60 cache write.
    let (first, calls, built) = published(&mut engine);
    assert_eq!((first, calls), (360, 1));

    views("call", at, &[20, 19]);
    let (same, calls, again) = published(&mut engine);
    assert_eq!((same, calls), (360, 1), "no new maximum");
    assert!(Arc::ptr_eq(&built, &again), "nothing built");

    views("call", at, &[20, 19, 25]);
    let (raised, calls, built) = published(&mut engine);
    assert_eq!((raised, calls), (410, 1), "the output's new maximum");

    views("old", at - jiff::SignedDuration::from_hours(20 * 24), &[20]);
    let (old, calls, again) = published(&mut engine);
    assert_eq!((old, calls), (410, 2), "a call older than the eight days");
    assert!(Arc::ptr_eq(&built, &again), "nothing built");

    views("new", at, &[20]);
    let (new, calls, _) = published(&mut engine);
    assert_eq!((new, calls), (770, 3));
}

/// PRD lane-two-columns B31, B33: a build that fails keeps the last costs,
/// says so, and is tried again after the rebuild wait until it succeeds.
#[test]
fn a_failed_cost_build_keeps_the_last_costs_and_is_tried_again() {
    let home = tempfile::tempdir().unwrap();
    let source = fixture(home.path(), "cwd");
    let mut line: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&source).unwrap()).unwrap();
    line["cwd"] = "/work/hide/src".into();
    std::fs::write(&source, format!("{line}\n")).unwrap();
    let node = OwnNode::new(home.path());
    let mut engine = Engine::open(
        &home.path().join("ledger.sqlite3"),
        "physical-device".into(),
        AiUsageQueue::new(),
    )
    .unwrap();
    finish(&mut engine, &node);
    let projects = Arc::new(vec![ProjectRoots {
        workspace_id: "hide".into(),
        roots: vec!["/work/hide".into()],
    }]);
    let first = engine.report(true, &projects).projects;
    let kept = first.built.clone().unwrap();
    assert!(!first.failed);

    let past = Instant::now() - COST_REBUILD;
    engine
        .store
        .execute_for_test("ALTER TABLE calls RENAME TO calls_gone");
    engine.costs.dirty = true;
    engine.costs.built = Some(past);
    let failed = engine.report(true, &projects).projects;
    assert!(failed.failed);
    assert!(Arc::ptr_eq(failed.built.as_ref().unwrap(), &kept));
    assert!(engine.costs.dirty, "a failed build stays due");
    assert!(
        engine.report(true, &projects).projects.failed,
        "not tried again before the wait"
    );

    engine
        .store
        .execute_for_test("ALTER TABLE calls_gone RENAME TO calls");
    engine.costs.built = Some(past);
    let again = engine.report(true, &projects).projects;
    assert!(!again.failed);
    assert_eq!(again.built.unwrap().len(), 1);
}

/// with-hide/hide-private#672: an engine opened on a version 3 store moves
/// its calls before it reads, counts or prunes any, keeping the projects'
/// costs pending meanwhile, then compacts the file once and builds them
/// from the moved calls.
#[test]
fn a_version_3_store_is_converted_before_anything_reads_its_calls() {
    use crate::usage_ledger::store::v3_fixture::V3;
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("ledger.sqlite3");
    let event = hide_session::usage::Event {
        key: "ab".repeat(32),
        at_ms: crate::links::now_ms() - 60_000,
        model: "fixture-model".into(),
        tokens: hide_session::usage::Tokens {
            input: 10,
            output: 20,
            cache_read: 900,
            cache_write: 30,
            cache_write_1h: 0,
            reasoning: None,
        },
        recorded_cost_micro_usd: Some(4_000),
        session: "converted".into(),
        cwd: Some("/work/hide".into()),
        provider: None,
        incomplete: false,
    };
    let file = Candidate {
        path: "/native/calls.jsonl".into(),
        size: 1,
        modified_ms: 1,
    };
    let v3 = V3::write(&path, &[("physical-device", Agent::Claude, event)], &file);
    let node = OwnNode::new(home.path());
    let mut engine = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    let projects = Arc::new(vec![ProjectRoots {
        workspace_id: "hide".into(),
        roots: vec!["/work/hide".into()],
    }]);
    assert!(engine.converting);
    assert_eq!(
        engine.report(true, &projects).projects,
        ProjectCosts::default(),
        "pending while calls are moved"
    );
    let visible = Activity {
        visible: true,
        open: true,
    };
    engine.step(&node, visible);
    assert_eq!(node.calls.load(Ordering::SeqCst), 0, "nothing read yet");
    assert!(!engine.converting && engine.compacting);
    engine.step(&node, visible);
    assert!(!engine.compacting);
    let report = engine.report(true, &projects);
    assert_eq!(*engine.daily, v3.daily);
    let built = report.projects.built.unwrap();
    assert_eq!(
        (built[0].workspace_id.as_str(), built[0].tokens),
        ("hide", 60)
    );
}

/// Another machine's core as the ledger asks it: it answers from rows it
/// holds, the way `peer_days::answer` would there, and counts the asks.
struct OtherCore {
    rows: Vec<Daily>,
    asks: Mutex<Vec<serde_json::Value>>,
}

impl CoreLink for OtherCore {
    fn call(
        &self,
        _: &str,
        _: &crate::core_calls::Party,
        _: &crate::core_calls::Asked,
        _: Duration,
    ) -> Result<serde_json::Value, String> {
        unreachable!("the ledger asks for usage only")
    }
    fn settings(&self, _: &str, _: Duration) -> Result<serde_json::Value, String> {
        unreachable!("the ledger asks for usage only")
    }
    fn project(
        &self,
        _: &str,
        _: serde_json::Value,
        _: Duration,
    ) -> Result<serde_json::Value, String> {
        unreachable!("the ledger asks for usage only")
    }
    fn store(&self, _: &str, _: Duration) -> Result<Vec<u8>, String> {
        unreachable!("the ledger asks for usage only")
    }
    fn usage(
        &self,
        key: &str,
        ask: serde_json::Value,
        _: Duration,
    ) -> Result<serde_json::Value, String> {
        assert_eq!(key, "mini-key");
        self.asks.lock().unwrap().push(ask.clone());
        let ask: peer_days::Ask = serde_json::from_value(ask).unwrap();
        let answer = peer_days::answer(&self.rows, &[], "mini", ask.since.as_deref()).unwrap();
        Ok(serde_json::to_value(answer).unwrap())
    }
    fn catalog(&self, _: &str, _: Duration) -> Result<serde_json::Value, String> {
        Err("unused".into())
    }

    fn bot_call(
        &self,
        _: &str,
        _: serde_json::Value,
        _: Duration,
    ) -> Result<serde_json::Value, String> {
        Err("machine_unavailable".into())
    }

    fn outbox_moved(&self) {}
}

fn visible() -> Activity {
    Activity {
        visible: true,
        open: true,
    }
}

// Usage across devices: a device with no Hide of its own is read through its
// node as this machine is, under its own device; a machine that runs its own
// Hide is asked for the days it counted. Both reach the headline and the
// day's split, and a machine no longer named keeps its days.
#[test]
fn a_devices_files_are_read_and_a_paired_machines_days_are_asked() {
    let home = tempfile::tempdir().unwrap();
    let device_home = tempfile::tempdir().unwrap();
    fixture(home.path(), "own-call");
    fixture(device_home.path(), "device-call");
    let path = home.path().join("ledger.sqlite3");
    let own = OwnNode::new(home.path());
    let device: Arc<dyn NodeLink> = Arc::new(OwnNode::new(device_home.path()));
    let today =
        super::super::local_day(crate::links::now_ms(), &jiff::tz::TimeZone::system()).unwrap();
    let mini_day = {
        let mut totals = super::super::store::Totals {
            calls: 1,
            missing_cost_calls: 1,
            ..Default::default()
        };
        totals.tokens.input = 7;
        Daily {
            device: "mini".into(),
            agent: "codex".into(),
            day: today.clone(),
            model: "fixture-model".into(),
            totals,
        }
    };
    let other = Arc::new(OtherCore {
        rows: vec![mini_day.clone()],
        asks: Mutex::new(Vec::new()),
    });
    let mut engine = Engine::open(&path, "physical-device".into(), AiUsageQueue::new()).unwrap();
    engine.sources(&[
        Source {
            device: "ssh-box".into(),
            reach: Reach::Read(Arc::clone(&device)),
        },
        Source {
            device: "mini".into(),
            reach: Reach::Ask {
                key: "mini-key".into(),
                link: Arc::clone(&other) as Arc<dyn CoreLink>,
            },
        },
        // This machine named again is never read or asked twice.
        Source {
            device: "physical-device".into(),
            reach: Reach::Read(Arc::clone(&device)),
        },
    ]);
    assert_eq!(engine.readers.len(), 2);
    assert_eq!(engine.asks.len(), 1);
    // The ask runs on its own thread: step until both machines are counted,
    // bounded by time rather than by turns, so a loaded runner still passes.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut report = None;
    while std::time::Instant::now() < until {
        engine.step(&own, visible());
        engine.ask_step(visible());
        let read = engine
            .readers
            .iter()
            .all(|reader| reader.agents.iter().all(|work| !work.progress.reading));
        if read && engine.asks[0].passed.is_some() {
            report = Some(engine.report(true, &Default::default()));
            break;
        }
        std::thread::yield_now();
    }
    let report = report.expect("every machine was read and asked");
    let mut devices: Vec<_> = report
        .devices
        .iter()
        .map(|status| {
            (
                status.device.as_str(),
                status.as_of_ms.is_some(),
                status.away,
            )
        })
        .collect();
    devices.sort();
    assert_eq!(devices, [("mini", true, false), ("ssh-box", true, false)]);
    let range = report.projection.unwrap().year.all.clone();
    let day = range.days.iter().find(|day| day.date == today).unwrap();
    let mut split: Vec<_> = day
        .devices
        .iter()
        .map(|device| (device.device.as_str(), device.amount.new_tokens))
        .collect();
    split.sort();
    assert_eq!(
        split,
        [("mini", 7), ("physical-device", 60), ("ssh-box", 60)]
    );
    // The first ask was a pass over every kept day.
    assert_eq!(other.asks.lock().unwrap()[0], serde_json::json!({}));
    // What this machine hands on is its own rows only.
    assert!(report.own.daily.iter().any(|row| row.device == "ssh-box"));
    let own =
        peer_days::answer(&report.own.daily, &report.own.ai, "physical-device", None).unwrap();
    assert!(own.days.iter().all(|row| row.totals.tokens.input == 10));

    // Offline but still known, a machine is neither read nor asked; its days
    // stay, and it is shown away as of its last update, which the store
    // keeps for a restart.
    let as_of = |devices: &[DeviceStatus], name: &str| {
        devices
            .iter()
            .find(|status| status.device == name)
            .and_then(|status| status.as_of_ms)
    };
    let (mini_at, ssh_at) = (
        as_of(&report.devices, "mini"),
        as_of(&report.devices, "ssh-box"),
    );
    let offline = |device: &str| Source {
        device: device.into(),
        reach: Reach::Away,
    };
    engine.sources(&[
        offline("mini"),
        offline("ssh-box"),
        offline("never-counted"),
    ]);
    assert_eq!((engine.readers.len(), engine.asks.len()), (1, 0));
    let away = engine.report(true, &Default::default()).devices;
    assert_eq!(away.len(), 2, "a machine never counted has nothing to show");
    assert!(away.iter().all(|status| status.away));
    assert_eq!(
        (as_of(&away, "mini"), as_of(&away, "ssh-box")),
        (mini_at, ssh_at)
    );
    let stored: Vec<_> = engine
        .store
        .updated()
        .unwrap()
        .into_iter()
        .map(|row| (row.device, Some(row.at)))
        .collect();
    assert_eq!(
        stored,
        [("mini".to_owned(), mini_at), ("ssh-box".to_owned(), ssh_at)]
    );

    // Removed from Hide, a machine is not named: it is no longer listed,
    // and its kept days still count.
    engine.sources(&[]);
    assert!(engine.report(true, &Default::default()).devices.is_empty());
    let kept = engine.store.daily().unwrap();
    assert!(
        kept.iter()
            .any(|row| row.device == "mini" && row.totals.tokens.input == 7)
    );
    assert!(kept.iter().any(|row| row.device == "ssh-box"));
}
