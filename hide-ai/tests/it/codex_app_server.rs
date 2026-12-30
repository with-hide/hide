//! Drives `CodexAppServerBackend` against a scripted stand-in for
//! `codex app-server`, so the protocol client is exercised end to end
//! without a login or a network.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hide_ai::{
    AiBackend, AiError, AiLogEvent, AiLogSink, AiRequest, AiRouter, AiUsageSink, Availability,
    CancelToken, CodexAppServerBackend, CodexConfig, ModelTokens, NoopLogSink, OutputLanguage,
    ProviderId, RequestId, RouterConfig,
};
use serde_json::{Value, json};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-app-server.py")
}

fn backend() -> CodexAppServerBackend {
    CodexAppServerBackend::new(
        CodexConfig {
            binary: fixture(),
            model: "gpt-5.6-luna".to_owned(),
            cwd: None,
            search_path: None,
            run: hide_ai::ItemRun::default(),
        },
        Arc::new(NoopLogSink),
    )
}

fn request(deadline: Duration) -> AiRequest {
    AiRequest {
        feature_id: "fixture".into(),
        request_id: RequestId("req-1".to_owned()),
        subject_id: "pane-1".to_owned(),
        system: "Answer as JSON.".to_owned(),
        input: "hello".to_owned(),
        output_schema: json!({"type": "object", "required": ["summary"], "properties": {"summary": {"type": "string"}}}),
        deadline,
        schema_version: "fixture.v1".into(),
        pick: None,
        output_language: None,
        answer: hide_ai::AnswerMode::default(),
        provider_efforts: Vec::new(),
    }
}

fn with_mode<T>(mode: &str, body: impl FnOnce() -> T) -> T {
    let _guard = crate::FAKE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: FAKE_ENV serialises every writer of a FAKE_* variable in this
    // binary, and the fixture reads it once at spawn.
    unsafe { std::env::set_var("FAKE_MODE", mode) };
    let out = body();
    unsafe { std::env::remove_var("FAKE_MODE") };
    out
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_completed_turn_returns_the_message_as_json_with_usage() {
    with_mode("ok", || {
        let backend = backend();
        assert_eq!(backend.availability(), Availability::Ready);
        let response = backend
            .execute(&request(Duration::from_secs(10)), &CancelToken::new())
            .unwrap();
        assert_eq!(response.value["summary"], "fixture");
        assert_eq!(response.usage.output_tokens, Some(56));
        assert_eq!(response.usage.input_tokens, Some(1234));
    });
}

/// The ledger counts the thread's running total with the cache categories
/// taken out of `inputTokens`, under the model the server resolved.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_completed_turn_reports_the_thread_total_as_disjoint_ledger_tokens() {
    with_mode("ok", || {
        let response = backend()
            .execute(&request(Duration::from_secs(10)), &CancelToken::new())
            .unwrap();
        let [tokens] = response.usage.models.as_slice() else {
            panic!("{:?}", response.usage.models);
        };
        assert_eq!(tokens.model, "gpt-5.6-luna");
        assert_eq!(
            (
                tokens.input,
                tokens.output,
                tokens.cache_read,
                tokens.cache_write
            ),
            (1000, 56, 200, 34)
        );
        assert_eq!((tokens.cache_write_1h, tokens.reasoning), (0, Some(12)));
        assert!(!tokens.lower_bound);
    });
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn the_child_is_started_with_tools_disabled_and_stdio_listen() {
    with_mode("ok", || {
        let record = std::env::temp_dir().join(format!("hide-ai-args-{}.json", std::process::id()));
        unsafe { std::env::set_var("FAKE_ARGS_FILE", &record) };
        let _ = backend().availability();
        unsafe { std::env::remove_var("FAKE_ARGS_FILE") };
        let args: Vec<String> = serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
        let _ = std::fs::remove_file(&record);
        assert_eq!(args, CodexAppServerBackend::spawn_arguments());
        assert_eq!(args.first().map(String::as_str), Some("app-server"));
        assert!(args.windows(2).any(|w| w == ["--disable", "shell_tool"]));
        assert!(args.windows(2).any(|w| w == ["--disable", "hooks"]));
        // What keeps the request Hide's own in the account's folder too
        // (with-hide/hide#2531): OpenAI, no notify command, no skills.
        for setting in [
            "model_provider=\"openai\"",
            "notify=[]",
            "skills.include_instructions=false",
        ] {
            assert!(args.windows(2).any(|w| w == ["-c", setting]), "{setting}");
        }
        assert!(args.windows(2).any(|w| w == ["--listen", "stdio://"]));
        assert!(!args.iter().any(|a| a == "exec"));
    });
}

/// The app-server and the thread it is handed are in the empty folder every
/// backend shares, not in the temporary folder, which holds this test's own
/// records among much else (with-hide/hide#4675).
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn the_app_server_and_its_thread_run_in_an_empty_folder() {
    with_mode("ok", || {
        let seen = tempfile::tempdir().unwrap();
        let (starts, threads) = (seen.path().join("starts"), seen.path().join("threads"));
        unsafe {
            std::env::set_var("FAKE_CWD_FILE", &starts);
            std::env::set_var("FAKE_THREADS_FILE", &threads);
        }
        let turn = backend().execute(&request(Duration::from_secs(10)), &CancelToken::new());
        unsafe {
            std::env::remove_var("FAKE_CWD_FILE");
            std::env::remove_var("FAKE_THREADS_FILE");
        }
        turn.unwrap();
        let read = |path: &std::path::Path| -> Value {
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let (start, thread) = (read(&starts), read(&threads));
        assert_eq!(start["names"], json!([]), "{start}");
        let canonical = |folder: &Value| {
            hide_platform::fs::identity::canonical(folder.as_str().unwrap()).unwrap()
        };
        assert_eq!(canonical(&thread["cwd"]), canonical(&start["cwd"]));
    });
}

/// The request's language reaches the thread's base instructions, the
/// system prompt the server is given.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn the_thread_instructions_name_the_requests_language() {
    with_mode("ok", || {
        let record =
            std::env::temp_dir().join(format!("hide-ai-instructions-{}.txt", std::process::id()));
        unsafe { std::env::set_var("FAKE_INSTRUCTIONS_FILE", &record) };
        let request = AiRequest {
            output_language: Some(OutputLanguage::Japanese),
            answer: hide_ai::AnswerMode::default(),
            ..request(Duration::from_secs(10))
        };
        let outcome = backend().execute(&request, &CancelToken::new());
        unsafe { std::env::remove_var("FAKE_INSTRUCTIONS_FILE") };
        let instructions = std::fs::read_to_string(&record).unwrap();
        let _ = std::fs::remove_file(&record);
        outcome.unwrap();
        assert!(
            instructions.starts_with("Answer as JSON."),
            "{instructions}"
        );
        assert!(
            instructions.contains("Write every text a person reads in Japanese"),
            "{instructions}"
        );
    });
}

/// Waits until the slow fake has created `marker`, which it does once a turn
/// has started. The fake is another process, so the file is polled.
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
fn wait_for_turn(marker: &std::path::Path) {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !marker.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "the turn never started: {}",
            marker.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_cancelled_request_interrupts_the_turn_and_keeps_the_child() {
    with_mode("slow", || {
        let marker =
            std::env::temp_dir().join(format!("hide-ai-turn-started-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        // SAFETY: `with_mode` holds the lock every writer of FAKE_* takes.
        unsafe { std::env::set_var("FAKE_STARTED_FILE", &marker) };
        let backend = backend();
        let cancel = CancelToken::new();
        let canceller = cancel.clone();
        // The cancel is raised once the turn is running, so it is a running
        // turn that is interrupted, not a start that is abandoned.
        let raised = {
            let marker = marker.clone();
            std::thread::spawn(move || {
                wait_for_turn(&marker);
                canceller.cancel();
            })
        };
        let error = backend
            .execute(&request(Duration::from_secs(10)), &cancel)
            .unwrap_err();
        unsafe { std::env::remove_var("FAKE_STARTED_FILE") };
        let _ = std::fs::remove_file(&marker);
        raised.join().unwrap();
        assert_eq!(error, AiError::Cancelled);
        // The same child answers the next availability probe.
        assert_eq!(backend.availability(), Availability::Ready);
    });
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn an_expired_deadline_interrupts_and_reports_timeout() {
    with_mode("slow", || {
        let error = backend()
            .execute(&request(Duration::from_millis(400)), &CancelToken::new())
            .unwrap_err();
        assert_eq!(error, AiError::Timeout);
    });
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_usage_limit_carries_the_reset_window() {
    with_mode("usage_limit", || {
        let error = backend()
            .execute(&request(Duration::from_secs(10)), &CancelToken::new())
            .unwrap_err();
        match error {
            AiError::UsageLimited { retry_after } => {
                let wait = retry_after.expect("reset time from account/rateLimits/read");
                assert!(
                    wait <= Duration::from_secs(120) && wait > Duration::from_secs(60),
                    "{wait:?}"
                );
            }
            other => panic!("expected usage limit, got {other:?}"),
        }
    });
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_non_json_message_is_invalid_output() {
    with_mode("garbage", || {
        let error = backend()
            .execute(&request(Duration::from_secs(10)), &CancelToken::new())
            .unwrap_err();
        assert!(matches!(error, AiError::InvalidOutput(_)), "{error:?}");
    });
}

/// A feature's effort for Codex reaches the turn when the caller picked
/// none, and the attempt's log line names it (label-judgment-fixes B17).
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_features_codex_effort_is_sent_with_the_turn_and_logged() {
    with_mode("ok", || {
        let turn =
            std::env::temp_dir().join(format!("hide-ai-effort-turn-{}.json", std::process::id()));
        unsafe { std::env::set_var("FAKE_TURN_FILE", &turn) };
        let attempts = Arc::new(Attempts::default());
        let router = AiRouter::new(
            vec![Arc::new(backend())],
            RouterConfig {
                priority: vec![ProviderId::CODEX.into()],
                ..RouterConfig::default()
            },
            attempts.clone(),
        );
        let request = AiRequest {
            provider_efforts: vec![
                (ProviderId::CLAUDE, "high".to_owned()),
                (ProviderId::CODEX, "medium".to_owned()),
            ],
            ..request(Duration::from_secs(10))
        };
        let outcome = router.execute(&request, &CancelToken::new());
        unsafe { std::env::remove_var("FAKE_TURN_FILE") };
        let params: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&turn).unwrap()).unwrap();
        let _ = std::fs::remove_file(&turn);
        outcome.unwrap();
        assert_eq!(params["effort"], "medium");
        assert_eq!(
            *attempts.efforts.lock().unwrap(),
            [Some("medium".to_owned())]
        );
    });
}

/// The label END schema's shape: a `oneOf` of task kinds with unique ids,
/// which the API's strict mode refuses.
fn one_of_schema() -> serde_json::Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["task"],
        "properties": {"task": {"oneOf": [
            {"type": "object", "additionalProperties": false, "required": ["kind", "ids"],
             "properties": {"kind": {"const": "continue"},
                            "ids": {"type": "array", "uniqueItems": true, "items": {"type": "string"}}}},
            {"type": "object", "additionalProperties": false, "required": ["kind"],
             "properties": {"kind": {"const": "none"}}}
        ]}}
    })
}

/// `PlainJson` names the schema in the thread's instructions and sends no
/// `outputSchema`, so a schema strict mode refuses still gets an answer, read
/// from a fenced message and checked against the schema by the router.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_plain_json_request_carries_its_schema_in_the_instructions_and_not_as_output_schema() {
    with_mode("ok", || {
        let instructions =
            std::env::temp_dir().join(format!("hide-ai-plain-instr-{}.txt", std::process::id()));
        let turn =
            std::env::temp_dir().join(format!("hide-ai-plain-turn-{}.json", std::process::id()));
        unsafe {
            std::env::set_var("FAKE_INSTRUCTIONS_FILE", &instructions);
            std::env::set_var("FAKE_TURN_FILE", &turn);
            std::env::set_var("FAKE_REPLY", "```json\n{\"task\":{\"kind\":\"none\"}}\n```");
        }
        let router = AiRouter::new(
            vec![Arc::new(backend())],
            RouterConfig {
                priority: vec![ProviderId::CODEX.into()],
                ..RouterConfig::default()
            },
            Arc::new(NoopLogSink),
        );
        let request = AiRequest {
            output_schema: one_of_schema(),
            answer: hide_ai::AnswerMode::PlainJson,
            ..request(Duration::from_secs(10))
        };
        let outcome = router.execute(&request, &CancelToken::new());
        unsafe {
            std::env::remove_var("FAKE_INSTRUCTIONS_FILE");
            std::env::remove_var("FAKE_TURN_FILE");
            std::env::remove_var("FAKE_REPLY");
        }
        let sent = std::fs::read_to_string(&instructions).unwrap();
        let params: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&turn).unwrap()).unwrap();
        let _ = std::fs::remove_file(&instructions);
        let _ = std::fs::remove_file(&turn);
        assert_eq!(outcome.unwrap().value, json!({"task": {"kind": "none"}}));
        assert!(params.get("outputSchema").is_none(), "{params}");
        assert!(sent.starts_with("Answer as JSON."), "{sent}");
        assert!(sent.contains(&one_of_schema().to_string()), "{sent}");
    });
}

/// A request the API refuses (strict mode's 400 for a `oneOf` schema) is a
/// refusal with a code of its own, not an unknown completion: nothing ran,
/// so it spends no unknown call.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_schema_the_api_refuses_is_a_refused_request_with_its_code() {
    with_mode("ok", || {
        let attempts = Arc::new(Attempts::default());
        let router = AiRouter::new(
            vec![Arc::new(backend())],
            RouterConfig {
                priority: vec![ProviderId::CODEX.into()],
                backoff_base: Duration::ZERO,
                usage_sink: Some(attempts.clone()),
                ..RouterConfig::default()
            },
            attempts.clone(),
        );
        let request = AiRequest {
            output_schema: one_of_schema(),
            answer: hide_ai::AnswerMode::Schema,
            ..request(Duration::from_secs(10))
        };
        let error = router.execute(&request, &CancelToken::new()).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid_output:codex_request_refused:http_400:invalid_json_schema"
        );
        assert!(attempts.calls.lock().unwrap().is_empty());
        // The log names the refusal and the request, and nothing of the
        // conversation.
        let finished = attempts.finished.lock().unwrap();
        let [(request_id, Some(detail))] = finished.as_slice() else {
            panic!("{finished:?}");
        };
        assert_eq!(request_id.as_deref(), Some("req-1"));
        assert!(
            detail.starts_with("invalid_output:codex_request_refused:http_400:invalid_json_schema"),
            "{detail}"
        );
        assert!(
            !detail.contains("hello") && !detail.contains("strict"),
            "{detail}"
        );
    });
}

/// An `other` failure is read for the API body's status and code only: a
/// 4xx is a refused request, an account status keeps its own class, and a
/// server error or a message that is no API body stays an unknown completion.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn an_other_failure_is_classified_by_the_api_bodys_status_alone() {
    let body = |status: u64, code: Option<&str>| {
        json!({"type": "error", "status": status,
               "error": {"message": "prose that is never read", "code": code}})
        .to_string()
    };
    for (message, expected) in [
        (
            body(404, None),
            "invalid_output:codex_request_refused:http_404",
        ),
        (
            body(400, Some("has spaces in it")),
            "invalid_output:codex_request_refused:http_400",
        ),
        (body(401, Some("invalid_api_key")), "not_authenticated"),
        (
            body(500, Some("server_error")),
            "completion_unknown:codex_other",
        ),
        (
            "not an api body".to_owned(),
            "completion_unknown:codex_other",
        ),
    ] {
        with_mode("api_error", || {
            unsafe { std::env::set_var("FAKE_API_MESSAGE", &message) };
            let error = backend()
                .execute(&request(Duration::from_secs(10)), &CancelToken::new())
                .unwrap_err();
            unsafe { std::env::remove_var("FAKE_API_MESSAGE") };
            assert_eq!(error.to_string(), expected, "{message}");
        });
    }
}

#[derive(Debug, Default)]
struct Attempts {
    calls: Mutex<Vec<Vec<ModelTokens>>>,
    started: Mutex<usize>,
    /// Each `ai.request.finished` as its request id and detail.
    finished: Mutex<Vec<(Option<String>, Option<String>)>>,
    /// The effort each `ai.attempt` names.
    efforts: Mutex<Vec<Option<String>>>,
}

impl AiUsageSink for Attempts {
    fn attempt(&self, _: &str, _: ProviderId, models: &[ModelTokens]) {
        self.calls.lock().unwrap().push(models.to_vec());
    }
}

impl AiLogSink for Attempts {
    fn log(&self, event: AiLogEvent) {
        if event.event == "ai.attempt" {
            *self.started.lock().unwrap() += 1;
            self.efforts.lock().unwrap().push(event.effort.clone());
        }
        if event.event == "ai.request.finished" {
            self.finished
                .lock()
                .unwrap()
                .push((event.request_id, event.detail));
        }
    }
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_started_turn_that_ends_without_an_answer_is_one_unknown_call_without_retry() {
    for mode in [
        "interrupted_after_usage",
        "stream_disconnected",
        "stream_disconnected_500",
        "generic_failure",
        "unknown_failure",
    ] {
        with_mode(mode, || {
            let attempts = Arc::new(Attempts::default());
            let router = AiRouter::new(
                vec![Arc::new(backend())],
                RouterConfig {
                    priority: vec![ProviderId::CODEX.into()],
                    backoff_base: Duration::ZERO,
                    usage_sink: Some(attempts.clone()),
                    ..RouterConfig::default()
                },
                attempts.clone(),
            );
            let error = router
                .execute(&request(Duration::from_secs(10)), &CancelToken::new())
                .unwrap_err();
            assert!(
                matches!(error, AiError::Cancelled | AiError::CompletionUnknown(_)),
                "{mode}: {error:?}"
            );
            assert_eq!(*attempts.started.lock().unwrap(), 1, "{mode}: retried");
            let calls = attempts.calls.lock().unwrap();
            assert_eq!(calls.len(), 1, "{mode}: unknown calls");
            assert!(calls[0].is_empty(), "incomplete turn usage is not a total");
        });
    }
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_definite_input_or_pre_response_connection_refusal_spends_no_unknown_call() {
    for (mode, expected_attempts) in [("bad_request", 2), ("connection_failed", 4)] {
        with_mode(mode, || {
            let attempts = Arc::new(Attempts::default());
            let router = AiRouter::new(
                vec![Arc::new(backend())],
                RouterConfig {
                    priority: vec![ProviderId::CODEX.into()],
                    backoff_base: Duration::ZERO,
                    usage_sink: Some(attempts.clone()),
                    ..RouterConfig::default()
                },
                attempts.clone(),
            );
            let error = router
                .execute(&request(Duration::from_secs(10)), &CancelToken::new())
                .unwrap_err();
            match mode {
                "bad_request" => assert!(matches!(error, AiError::Rejected(_)), "{error:?}"),
                _ => assert!(matches!(error, AiError::Transient(_)), "{error:?}"),
            }
            assert_eq!(*attempts.started.lock().unwrap(), expected_attempts);
            assert!(attempts.calls.lock().unwrap().is_empty(), "{mode}");
        });
    }
}

/// Losing the child before `turn/start` is written is a refusal; losing it
/// once `turn/start` is on the wire, answered or not, leaves the turn's fate
/// unknown. Both restart the child on the next request.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_child_lost_around_turn_start_is_classified_by_what_was_submitted() {
    with_mode("exit_at_thread_start", || {
        let error = backend()
            .execute(&request(Duration::from_secs(10)), &CancelToken::new())
            .unwrap_err();
        assert!(
            matches!(error, AiError::ProviderUnavailable(_)),
            "{error:?}"
        );
    });
    with_mode("exit", || {
        let error = backend()
            .execute(&request(Duration::from_secs(10)), &CancelToken::new())
            .unwrap_err();
        assert!(matches!(error, AiError::CompletionUnknown(_)), "{error:?}");
    });
    with_mode("exit_after_turn_start", || {
        let backend = backend();
        let error = backend
            .execute(&request(Duration::from_secs(10)), &CancelToken::new())
            .unwrap_err();
        assert!(matches!(error, AiError::CompletionUnknown(_)), "{error:?}");
        // The child is gone; the same instance starts a fresh one for the
        // next request instead of reporting the dead one again. The fixture
        // exits again in this mode, so a fresh child is what the second
        // completion-unknown error proves.
        let again = backend
            .execute(&request(Duration::from_secs(10)), &CancelToken::new())
            .unwrap_err();
        assert!(matches!(again, AiError::CompletionUnknown(_)), "{again:?}");
    });
    with_mode("ok", || {
        assert!(
            backend()
                .execute(&request(Duration::from_secs(10)), &CancelToken::new())
                .is_ok()
        );
    });
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn availability_reports_login_model_and_install_state() {
    with_mode("no_account", || {
        assert_eq!(backend().availability(), Availability::NeedsLogin);
    });
    with_mode("no_model", || {
        assert!(matches!(
            backend().availability(),
            Availability::Unavailable { .. }
        ));
    });
    let missing = CodexAppServerBackend::new(
        CodexConfig {
            binary: PathBuf::from("/nonexistent/codex-binary-that-does-not-exist"),
            ..CodexConfig::default()
        },
        Arc::new(NoopLogSink),
    );
    assert_eq!(missing.availability(), Availability::NotInstalled);
    let missing: Arc<dyn AiBackend> = Arc::new(missing);
    assert!(matches!(
        missing.execute(&request(Duration::from_secs(1)), &CancelToken::new()),
        Err(AiError::ProviderUnavailable(_))
    ));
}

/// One read of the model list of the item `run`, and what its app-server
/// recorded: its `CODEX_HOME`, where that home's `auth.json` points, and the
/// variables a profile or a wrapper set.
fn models_of(run: hide_ai::ItemRun) -> (hide_ai::ModelCatalog, serde_json::Value) {
    let _guard = crate::FAKE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let seen = tempfile::tempdir().unwrap();
    let env_file = seen.path().join("env.json");
    // SAFETY: FAKE_ENV serialises every writer of a FAKE_* variable, and the
    // app-server reads it once it is started, inside `models`.
    unsafe { std::env::set_var("FAKE_ENV_FILE", &env_file) };
    let catalog = CodexAppServerBackend::new(
        CodexConfig {
            binary: fixture(),
            model: "gpt-5.6-luna".to_owned(),
            cwd: None,
            // The wrapper runs with the account's search, which a test gives
            // as its own `PATH` rather than asking the login shell.
            search_path: std::env::var_os("PATH"),
            run,
        },
        Arc::new(NoopLogSink),
    )
    .models();
    unsafe { std::env::remove_var("FAKE_ENV_FILE") };
    let env = serde_json::from_slice(&std::fs::read(&env_file).unwrap()).unwrap();
    (catalog, env)
}

/// The list as it is but for the efforts, which the `config.toml` of the
/// account this machine is signed in to may set (`model_reasoning_effort`):
/// a read of the default item reads that file.
fn without_efforts(catalog: hide_ai::ModelCatalog) -> hide_ai::ModelCatalog {
    let hide_ai::ModelCatalog::Offered(models) = catalog else {
        return catalog;
    };
    let plain = models.into_iter().map(|model| hide_ai::Model {
        effort: None,
        ..model
    });
    hide_ai::ModelCatalog::Offered(plain.collect())
}

/// Reads the model list of an item whose gateway is `base_url` on a backend
/// the caller keeps, and returns it with what its app-server recorded and
/// that app-server's identity, its pid and start time, taken while the
/// backend holds it.
fn held_item(base_url: &str) -> (CodexAppServerBackend, serde_json::Value, (u32, u64)) {
    let _guard = crate::FAKE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let seen = tempfile::tempdir().unwrap();
    let env_file = seen.path().join("env.json");
    // SAFETY: FAKE_ENV serialises every writer of a FAKE_* variable, and the
    // app-server reads it once it is started, inside `models`.
    unsafe { std::env::set_var("FAKE_ENV_FILE", &env_file) };
    let backend = CodexAppServerBackend::new(
        CodexConfig {
            binary: fixture(),
            model: "gpt-5.6-luna".to_owned(),
            cwd: None,
            search_path: None,
            run: hide_ai::ItemRun {
                env: vec![("OPENAI_BASE_URL".to_owned(), base_url.to_owned())],
                program: None,
            },
        },
        Arc::new(NoopLogSink),
    );
    let catalog = backend.models();
    unsafe { std::env::remove_var("FAKE_ENV_FILE") };
    assert_eq!(
        without_efforts(catalog),
        hide_ai::ModelCatalog::plain(["gpt-5.6-luna"]).with_default(Some("gpt-5.6-luna"))
    );
    let seen: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&env_file).unwrap()).unwrap();
    let pid = u32::try_from(seen["pid"].as_u64().unwrap()).unwrap();
    let started = hide_platform::process::start_time(pid)
        .expect("the app-server runs while its backend holds it");
    (backend, seen, (pid, started))
}

/// Whether the process `identity` names no longer runs: its pid is gone, or
/// another process that started later holds it now.
fn ended((pid, started): (u32, u64)) -> bool {
    !hide_platform::process::is_alive(pid)
        || hide_platform::process::start_time(pid).ok() != Some(started)
}

/// Engineering 14, PRD agent-profiles-phase2 D-09: an item's app-server ends
/// when its backend is dropped, which is how the core lets go of an item no
/// window reads any more, and an edited item is read by a new app-server
/// that runs with the edit.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn an_items_app_server_ends_with_its_backend_and_an_edit_starts_a_new_one() {
    let (first, seen, first_server) = held_item("https://first.example/v1");
    assert_eq!(seen["OPENAI_BASE_URL"], "https://first.example/v1");
    assert!(!ended(first_server));
    drop(first);
    assert!(
        ended(first_server),
        "dropping the backend ended its app-server"
    );

    let (second, seen, second_server) = held_item("https://second.example/v1");
    assert_ne!(
        second_server, first_server,
        "the edit runs a new app-server"
    );
    assert_eq!(seen["OPENAI_BASE_URL"], "https://second.example/v1");
    drop(second);
    assert!(ended(second_server));
}

/// PRD agent-profiles-phase2 D-07, D-09: a Codex item's list is read by an
/// app-server that still runs under Hide's private home, signed in with the
/// item's own account (its `auth.json`), with the item's variables, through
/// its wrapper.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn an_items_model_list_is_read_with_its_accounts_login_and_through_its_wrapper() {
    let (default, seen) = models_of(hide_ai::ItemRun::default());
    assert_eq!(
        without_efforts(default),
        hide_ai::ModelCatalog::plain(["gpt-5.6-luna"]).with_default(Some("gpt-5.6-luna"))
    );
    assert_eq!(seen["FAKE_WRAPPED"], serde_json::Value::Null);

    let account = tempfile::tempdir().unwrap();
    let (profiled, seen) = models_of(hide_ai::ItemRun {
        env: vec![
            (
                "CODEX_HOME".to_owned(),
                account.path().display().to_string(),
            ),
            (
                "OPENAI_BASE_URL".to_owned(),
                "https://gw.example/v1".to_owned(),
            ),
        ],
        program: Some(hide_ai::Wrapper {
            file: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(if cfg!(windows) {
                "tests/fixtures/wrap-app-server.cmd"
            } else {
                "tests/fixtures/wrap-app-server.sh"
            }),
            leading: Vec::new(),
        }),
    });
    assert_eq!(
        profiled,
        hide_ai::ModelCatalog::plain(["deepseek-chat"]).with_default(Some("deepseek-chat"))
    );
    assert_eq!(seen["FAKE_WRAPPED"], "1", "the wrapper ran the app-server");
    assert_eq!(seen["OPENAI_BASE_URL"], "https://gw.example/v1");
    let home = seen["CODEX_HOME"].as_str().unwrap();
    assert!(
        home.contains("hide-ai-codex-home-"),
        "the app-server runs under Hide's private home, not the account's: {home}"
    );
    assert_eq!(
        seen["auth_link"],
        serde_json::Value::from(account.path().join("auth.json").display().to_string()),
        "the private home signs in with the item's account"
    );
}

/// with-hide/hide#3846: the default is the model the account's own
/// `config.toml` names, itself or by the profile it selects, else the one
/// Codex recommends, and none where that file cannot be read. No second
/// app-server is started to ask.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn the_default_model_is_the_one_the_accounts_configuration_names() {
    let account = tempfile::tempdir().unwrap();
    let starts = account.path().join("starts");
    let read = |config: Option<&str>| {
        let file = account.path().join("config.toml");
        let _ = std::fs::remove_file(&file);
        if let Some(config) = config {
            std::fs::write(&file, config).unwrap();
        }
        let env = [
            ("CODEX_HOME", account.path().display().to_string()),
            ("FAKE_SECOND_MODEL", "gpt-6.2-sol".to_owned()),
            ("FAKE_STARTS_FILE", starts.display().to_string()),
        ];
        let (catalog, _) = models_of(hide_ai::ItemRun {
            env: env.map(|(name, value)| (name.to_owned(), value)).to_vec(),
            program: None,
        });
        catalog
    };
    let listed = || hide_ai::ModelCatalog::plain(["gpt-5.6-luna", "gpt-6.2-sol"]);
    for (config, default) in [
        (None, Some("gpt-5.6-luna")),
        (Some("approval_policy = \"never\""), Some("gpt-5.6-luna")),
        (Some("model = \"gpt-6.2-sol\""), Some("gpt-6.2-sol")),
        // Codex refuses a selected profile that names a model, or a version
        // Hide does not know reads it: what a session runs is not known.
        (
            Some("profile = \"deep\"\n[profiles.deep]\nmodel = \"gpt-6.2-sol\""),
            None,
        ),
        (Some("model = \"gpt-unlisted\""), None),
        (Some("model = "), None),
    ] {
        assert_eq!(read(config), listed().with_default(default), "{config:?}");
    }
    let started = std::fs::read_to_string(&starts).unwrap();
    assert_eq!(started.lines().count(), 6, "one app-server a read");
}

/// The effort a model runs at when a start names none: the account's
/// `model_reasoning_effort` for every model, else the one `model/list` says
/// for it, and none where the account's configuration is not known, as its
/// default model is.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn each_models_default_effort_is_the_accounts_else_the_models_own() {
    let account = tempfile::tempdir().unwrap();
    let read = |config: &str| {
        std::fs::write(account.path().join("config.toml"), config).unwrap();
        let env = [
            ("CODEX_HOME", account.path().display().to_string()),
            ("FAKE_DEFAULT_EFFORT", "low".to_owned()),
        ];
        let (catalog, _) = models_of(hide_ai::ItemRun {
            env: env.map(|(name, value)| (name.to_owned(), value)).to_vec(),
            program: None,
        });
        let model = catalog.offered()[0].clone();
        assert_eq!(
            model.efforts,
            Some(vec!["low".to_owned(), "high".to_owned()]),
            "{config:?}"
        );
        (model.default, model.effort)
    };
    let known = |effort: &str| (true, Some(effort.to_owned()));
    assert_eq!(read(""), known("low"));
    assert_eq!(read("model_reasoning_effort = \"xhigh\""), known("xhigh"));
    for unknown in [
        "model_reasoning_effort = ",
        "profile = \"deep\"\n[profiles.deep]\nmodel_reasoning_effort = \"high\"",
    ] {
        assert_eq!(read(unknown), (false, None), "{unknown:?}");
    }
}

/// One Hide AI request of the item `run`, and what its app-server recorded
/// when the turn started.
fn turn_of(run: hide_ai::ItemRun) -> serde_json::Value {
    let _guard = crate::FAKE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let seen = tempfile::tempdir().unwrap();
    let env_file = seen.path().join("env.json");
    // SAFETY: FAKE_ENV serialises every writer of a FAKE_* variable, and the
    // app-server reads it once it is started, inside `execute`.
    unsafe { std::env::set_var("FAKE_ENV_FILE", &env_file) };
    let backend = CodexAppServerBackend::new(
        CodexConfig {
            binary: fixture(),
            model: "gpt-5.6-luna".to_owned(),
            cwd: None,
            search_path: None,
            run,
        },
        Arc::new(NoopLogSink),
    );
    let answer = backend.execute(&request(Duration::from_secs(10)), &CancelToken::new());
    unsafe { std::env::remove_var("FAKE_ENV_FILE") };
    assert_eq!(answer.unwrap().value["summary"], "fixture");
    serde_json::from_slice(&std::fs::read(&env_file).unwrap()).unwrap()
}

/// PRD agent-profiles-phase2 B19, D-07 (inventory I-3.26): a Hide AI request
/// of a Codex item runs under Hide's private home, never the account's own
/// folder, so the account's conversation list gains nothing, and that home
/// signs in with the item's account: the built-in default's is the account
/// Codex reads by default, a profile's is its own folder.
#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in agent is a script its `#!` line starts"
)]
fn a_codex_items_request_runs_in_the_private_home_signed_in_as_that_items_account() {
    let default = turn_of(hide_ai::ItemRun::default());
    let default_account = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| hide_platform::host::home_dir().unwrap().join(".codex"));
    assert_eq!(
        default["auth_link"],
        serde_json::Value::from(default_account.join("auth.json").display().to_string()),
        "the built-in default signs in as the account Codex reads by default"
    );

    let account = tempfile::tempdir().unwrap();
    let profiled = turn_of(hide_ai::ItemRun {
        env: vec![(
            "CODEX_HOME".to_owned(),
            account.path().display().to_string(),
        )],
        program: None,
    });
    let home = profiled["CODEX_HOME"].as_str().unwrap();
    assert!(
        home.contains("hide-ai-codex-home-")
            && !home.starts_with(&*account.path().to_string_lossy()),
        "the turn runs under Hide's private home: {home}"
    );
    assert_eq!(
        profiled["auth_link"],
        serde_json::Value::from(account.path().join("auth.json").display().to_string()),
        "the private home signs in with the item's account"
    );
    assert_eq!(
        std::fs::read_dir(account.path()).unwrap().count(),
        0,
        "nothing of the request is written into the account's folder"
    );
}
