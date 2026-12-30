//! `codex app-server` over stdio, newline-delimited JSON-RPC 2.0.
//!
//! Protocol facts come from `codex app-server generate-json-schema` for the
//! installed CLI, not from guesswork; the request and notification names used
//! here are listed in `agents/runs/hide-ai-provider-layer/CONTRACT-2026-09-10.md`.
//!
//! This backend owns the app-server it starts (`oh-my-principle` resident
//! process practice): it runs the child under a private `CODEX_HOME` that
//! carries only an `auth.json` link, so no `config.toml` pulls MCP servers
//! into the tree, or, where the account may not make that link, under the
//! account's own folder with every MCP server it declares switched off for
//! each thread; it shuts
//! the child down through one graceful path on every exit; it ends the child
//! after ten idle minutes; and it exposes the process measurement the
//! router's cap is enforced against.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::codex_home::{self, CodexHome};
use crate::log::AiLogEvent;
use hide_platform::process::{self as platform, OwnedChild};

use crate::process::{self, ProcessMeasurement};
use crate::program::{ItemRun, Program};
use crate::runner;
use crate::text_cli::{json_from_text, system_with_schema};
use crate::{
    AiBackend, AiError, AiLogSink, AiRequest, AiResponse, AiUsage, AnswerMode, Availability,
    CancelToken, Model, ModelCatalog, ModelTokens, ProviderId,
};

/// The user's decision for background features.
pub const DEFAULT_MODEL: &str = "gpt-5.6-luna";

/// Features that load tool definitions into every turn. Measured on
/// codex-cli 0.153.4: disabling them takes a label from 26,703 input tokens
/// to 11,898 on this model, and no config key disables the remainder.
const DISABLED_FEATURES: &[&str] = &[
    "shell_tool",
    "view_image",
    "sleep_tool",
    "unified_exec",
    "code_mode_host",
    "apps",
    "plugins",
    "browser_use",
    "browser_use_full_cdp_access",
    "browser_use_external",
    "computer_use",
    "image_generation",
    "multi_agent",
    "skill_search",
    "skill_mcp_dependency_install",
    "tool_suggest",
    "memories",
    "hooks",
    "goals",
    "guardian_approval",
    "mentions_v2",
    "personality",
    "in_app_browser",
    "in_app_chat",
    "in_app_dictation",
    "in_app_local_automation",
    "in_app_updates",
    "remote_plugin",
    "plugin_sharing",
    "fast_mode",
];

const CONTROL_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a new `codex` run gets for its first answer. A Codex CLI that runs
/// answers in well under a second, but that answer waits for the program to
/// start, which a busy machine slows by seconds (issue 3128: 7 s on the Mac
/// mini). Hide AI's `initialize` and the install kit's Codex CLI runs
/// (`hide-agent-hooks`: the trust check and the features read) wait this long,
/// so the same start never passes in one and fails in the other.
pub const CODEX_START_TIMEOUT: Duration = Duration::from_secs(30);
const INTERRUPT_GRACE: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(100);

/// Each stage of the graceful shutdown waits this long before escalating:
/// stdin close, then SIGTERM, then SIGKILL. Measured (2026-09-17): stdin close
/// or SIGTERM ends the whole codex tree within three seconds.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

/// The app-server is shut down after this long with no completed request. The
/// 2026-09-17 incident ran two idle days holding 1,699 processes; a count cap
/// does nothing while requests are zero, so idle time is the release that does.
const IDLE_TIMEOUT: Duration = Duration::from_secs(600);

/// How often the idle reaper checks the last-activity clock.
const REAPER_TICK: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
pub struct CodexConfig {
    /// `codex` on `PATH` by default; an explicit path is used as given.
    pub binary: PathBuf,
    pub model: String,
    /// The folder the app-server runs in, handed to every thread; `None` is
    /// Hide AI's own (`runner::folder`), which keeps a project's own AGENTS.md
    /// out of the prompt.
    pub cwd: Option<PathBuf>,
    /// The `PATH` the CLI is looked for on and run with. `None` is this
    /// account's search (`hide_platform::programs`); a caller that has to
    /// choose it, such as a test with a stand-in login shell, gives one built
    /// by `hide_platform::programs::cli_path_with`.
    pub search_path: Option<OsString>,
    /// The item this backend runs as (PRD agent-profiles-phase2 D-07, D-09):
    /// its variables and wrapper reach the app-server, and its account's
    /// `CODEX_HOME` is where the private home's `auth.json` link points,
    /// while the app-server itself runs under the private home, or under
    /// that account folder where the link cannot be made (`CodexHome`).
    pub run: ItemRun,
}

impl Default for CodexConfig {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("codex"),
            model: DEFAULT_MODEL.to_owned(),
            cwd: None,
            search_path: None,
            run: ItemRun::default(),
        }
    }
}

enum Line {
    Message(Value),
    Eof,
}

struct Session {
    child: OwnedChild,
    /// Held in an `Option` so shutdown can close the pipe (its EOF is the
    /// app-server's own shutdown signal) while the child is still owned.
    stdin: Option<ChildStdin>,
    incoming: Receiver<Line>,
    /// Notifications that arrived while a response was awaited.
    pending: VecDeque<Value>,
    next_id: u64,
    /// When the last turn finished, for the idle reaper.
    last_activity: Instant,
    /// The reasoning effort each model takes by default, read from the
    /// server's `model/list` the first time a turn in the account's own
    /// folder names none (see `run_turn`).
    default_efforts: Option<Vec<(String, String)>>,
    /// A private home is removed when the session ends; declared last so it
    /// is deleted after the child has stopped.
    home: CodexHome,
}

pub struct CodexAppServerBackend {
    config: CodexConfig,
    /// One child, one turn at a time: a background feature never competes
    /// with itself for the account's rate limit. Shared with the idle reaper.
    session: Arc<Mutex<Option<Session>>>,
    /// The measurement taken after the most recent turn.
    measurement: Mutex<ProcessMeasurement>,
    reaper_stop: Arc<AtomicBool>,
    reaper: Mutex<Option<JoinHandle<()>>>,
    sink: Arc<dyn AiLogSink>,
}

impl CodexAppServerBackend {
    /// Also sweeps, off this thread, the private homes earlier owners were
    /// killed before removing.
    pub fn new(config: CodexConfig, sink: Arc<dyn AiLogSink>) -> Self {
        codex_home::spawn_sweep(Arc::clone(&sink));
        let session: Arc<Mutex<Option<Session>>> = Arc::new(Mutex::new(None));
        let reaper_stop = Arc::new(AtomicBool::new(false));
        let reaper = spawn_idle_reaper(
            Arc::clone(&session),
            Arc::clone(&sink),
            Arc::clone(&reaper_stop),
        );
        Self {
            config,
            sink,
            session,
            measurement: Mutex::new(ProcessMeasurement::Unavailable),
            reaper_stop,
            reaper: Mutex::new(Some(reaper)),
        }
    }

    /// The exact argument vector the child is started with in a private
    /// home. The settings past the disabled features change nothing there,
    /// where no `config.toml` is read: they are what keeps the request the
    /// same in the account's own folder (with-hide/hide#2531, measured on
    /// codex-cli 0.155.1 and 0.167.2): OpenAI stays the provider over the
    /// user's `model_provider`, no `notify` command runs after a turn, and
    /// no skills catalog (the account's or `~/.agents/skills`) is sent.
    pub fn spawn_arguments() -> Vec<String> {
        Self::arguments(Vec::new())
    }

    /// The argument vector in the account's own folder, which reads the
    /// user's `config.toml`: the user's developer instructions are not sent.
    /// Its MCP servers are switched off thread by thread
    /// (`Session::start_thread_with_servers_off`), because Codex reads that
    /// file again at every `thread/start`. Hooks are off on both paths
    /// (`--disable hooks`).
    fn account_arguments() -> Vec<String> {
        Self::arguments(vec![
            "-c".to_owned(),
            "developer_instructions=\"\"".to_owned(),
        ])
    }

    fn arguments(extra: Vec<String>) -> Vec<String> {
        let mut args = vec!["app-server".to_owned()];
        for setting in [
            "web_search=\"disabled\"",
            "model_provider=\"openai\"",
            "notify=[]",
            "skills.include_instructions=false",
        ] {
            args.push("-c".to_owned());
            args.push(setting.to_owned());
        }
        args.extend(disabled_features());
        args.extend(extra);
        args.push("--listen".to_owned());
        args.push("stdio://".to_owned());
        args
    }

    fn resolved_binary(&self) -> Option<Program> {
        self.config
            .run
            .program(&self.config.binary, self.config.search_path.as_deref())
    }

    fn folder(&self) -> Result<PathBuf, AiError> {
        runner::folder(self.config.cwd.as_deref()).map_err(|error| error.into_error("codex"))
    }

    fn lock(&self) -> MutexGuard<'_, Option<Session>> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn ensure_session<'a>(
        &self,
        guard: &'a mut Option<Session>,
    ) -> Result<&'a mut Session, AiError> {
        if guard.as_mut().is_some_and(|session| session.is_alive()) {
            return Ok(guard.as_mut().expect("checked above"));
        }
        let binary = self
            .resolved_binary()
            .ok_or_else(|| AiError::ProviderUnavailable("codex_not_installed".to_owned()))?;
        let run = &self.config.run;
        let home = CodexHome::create(&|name| run.variable(name))?;
        let session = Session::spawn(&binary, &self.folder()?, run, home)?;
        if let CodexHome::Account(_) = session.home {
            let mut event = AiLogEvent::new("ai.codex_home.account");
            event.provider = Some(ProviderId::CODEX);
            event.app_server_pid = Some(session.child.id());
            event.detail = Some("reason=link_needs_privilege".to_owned());
            self.sink.log(event);
        }
        *guard = Some(session);
        Ok(guard.as_mut().expect("just inserted"))
    }

    fn run_turn(
        &self,
        session: &mut Session,
        request: &AiRequest,
        cancel: &CancelToken,
    ) -> Result<AiResponse, AiError> {
        let deadline = Instant::now() + request.deadline;
        // `PlainJson` names the schema in the instructions and sends no
        // `outputSchema`, as the Claude backend does: the API's strict mode
        // refuses keywords a feature's schema may use (`oneOf`, `uniqueItems`:
        // HTTP 400 `invalid_json_schema`, codex-cli 0.163.0), and the router
        // validates the answer against the full schema either way.
        let instructions = match request.answer {
            AnswerMode::Schema => request.system_prompt().into_owned(),
            AnswerMode::PlainJson => {
                system_with_schema(&request.system_prompt(), &request.output_schema)
            }
        };
        // Asked for again at each turn: the app-server outlives a request.
        let cwd = self.folder()?;
        let thread_start = json!({
            "ephemeral": true,
            "sandbox": "read-only",
            "approvalPolicy": "never",
            "cwd": cwd,
            "model": request.model(&self.config.model),
            "baseInstructions": instructions,
        });
        let thread = match session.home {
            CodexHome::Private(_) => {
                session.request("thread/start", thread_start, CONTROL_TIMEOUT)?
            }
            CodexHome::Account(_) => session.start_thread_with_servers_off(thread_start, &cwd)?,
        };
        let thread_id = thread
            .pointer("/thread/id")
            .and_then(Value::as_str)
            .ok_or_else(|| AiError::Transient("thread_start_without_id".to_owned()))?
            .to_owned();
        // The model the server resolved for this thread, which is what the
        // usage ledger prices (D-11); the configured name may be an alias.
        let model = thread
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned);
        // Once this is written the server may be running the turn. A lost
        // answer no longer says whether it completed, and only that answer
        // would make a retry safe; a rejection still does.
        let mut turn_start = json!({
            "threadId": thread_id,
            "input": [{"type": "text", "text": request.input}],
            "clientUserMessageId": request.request_id.0,
        });
        if request.answer == AnswerMode::Schema {
            turn_start["outputSchema"] = request.output_schema.clone();
        }
        let effort = match request.effort(ProviderId::CODEX) {
            Some(effort) => Some(effort.to_owned()),
            // The account's own folder reads the user's
            // `model_reasoning_effort`; a private home runs the model at its
            // default, so a turn there is given that default by name.
            None if matches!(session.home, CodexHome::Account(_)) => {
                session.default_effort(request.model(&self.config.model))?
            }
            None => None,
        };
        if let Some(effort) = effort {
            turn_start["effort"] = json!(effort);
        }
        let turn = session
            .request_raw("turn/start", turn_start, CONTROL_TIMEOUT)
            .map_err(RequestFailure::after_submission)?;
        let turn_id = turn
            .pointer("/turn/id")
            .and_then(Value::as_str)
            .ok_or_else(|| AiError::CompletionUnknown("turn_start_without_id".to_owned()))?
            .to_owned();

        let mut usage = AiUsage::default();
        let mut total: Option<Value> = None;
        let mut text: Option<String> = None;
        loop {
            if cancel.is_cancelled() {
                session.interrupt(&thread_id, &turn_id);
                return Err(AiError::Cancelled);
            }
            let now = Instant::now();
            if now >= deadline {
                session.interrupt(&thread_id, &turn_id);
                return Err(AiError::Timeout);
            }
            let message = match session.next_message(POLL.min(deadline - now)) {
                Ok(message) => message,
                Err(Wait::Elapsed) => continue,
                Err(Wait::Gone(error)) => {
                    return Err(AiError::CompletionUnknown(error.to_string()));
                }
            };
            let Some(method) = message.get("method").and_then(Value::as_str) else {
                continue;
            };
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            if params.get("threadId").and_then(Value::as_str) != Some(thread_id.as_str()) {
                continue;
            }
            match method {
                "thread/tokenUsage/updated" => {
                    let last = params.pointer("/tokenUsage/last");
                    usage.input_tokens = last
                        .and_then(|v| v.get("inputTokens"))
                        .and_then(Value::as_u64);
                    usage.output_tokens = last
                        .and_then(|v| v.get("outputTokens"))
                        .and_then(Value::as_u64);
                    // Every request is a new thread with one turn, so the
                    // running total of the last update is this call's sum.
                    total = params.pointer("/tokenUsage/total").cloned();
                }
                "item/completed" => {
                    if params.pointer("/item/type").and_then(Value::as_str) == Some("agentMessage")
                    {
                        text = params
                            .pointer("/item/text")
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                    }
                }
                "turn/completed" => {
                    let status = params.pointer("/turn/status").and_then(Value::as_str);
                    return match status {
                        Some("completed") => {
                            let text = text.ok_or_else(|| {
                                AiError::InvalidOutput("turn_completed_without_message".to_owned())
                            })?;
                            // Under `outputSchema` the message is the object;
                            // without it the model may fence it, so it is read
                            // the way the other plain-JSON readers read it.
                            let value = match request.answer {
                                AnswerMode::Schema => serde_json::from_str::<Value>(&text).ok(),
                                AnswerMode::PlainJson => json_from_text(&text),
                            }
                            .ok_or_else(|| AiError::InvalidOutput("message_not_json".to_owned()))?;
                            usage.models = model
                                .as_deref()
                                .zip(total.as_ref())
                                .and_then(|(model, total)| ledger_tokens(model, total))
                                .into_iter()
                                .collect();
                            Ok(AiResponse { value, usage })
                        }
                        Some("failed") => Err(self.classify_turn_error(
                            session,
                            params.pointer("/turn/error").unwrap_or(&Value::Null),
                        )),
                        Some("interrupted") => Err(AiError::Cancelled),
                        other => Err(AiError::InvalidOutput(format!(
                            "turn_status_{}",
                            other.unwrap_or("unknown")
                        ))),
                    };
                }
                _ => {}
            }
        }
    }

    /// Maps the typed `codexErrorInfo` to the caller's failure classes. No
    /// prose is inspected: the enum is the contract, and an `other` failure's
    /// API error body is read only for its numeric status and its code.
    fn classify_turn_error(&self, session: &mut Session, error: &Value) -> AiError {
        let info = error.get("codexErrorInfo").unwrap_or(&Value::Null);
        // A response stream existed, so model work may already have run.
        // Its HTTP status cannot make this safe to submit a second time.
        if info.get("responseStreamDisconnected").is_some() {
            return AiError::CompletionUnknown("codex_response_stream_disconnected".to_owned());
        }
        let connection_failure = ["httpConnectionFailed", "responseStreamConnectionFailed"]
            .iter()
            .find_map(|key| info.get(key));
        let refusal = (info.as_str() == Some("other"))
            .then(|| api_refusal(error))
            .flatten();
        let http_status = connection_failure
            .and_then(|failure| failure.get("httpStatusCode"))
            .and_then(Value::as_u64)
            .or(refusal.as_ref().map(|(status, _)| *status));
        match (info.as_str(), http_status) {
            (Some("usageLimitExceeded" | "rateLimitExceeded"), _) | (_, Some(429)) => {
                AiError::UsageLimited {
                    retry_after: session.retry_after(),
                }
            }
            (Some("unauthorized"), _) | (_, Some(401 | 403)) => AiError::NotAuthenticated,
            (Some(code @ ("contextWindowExceeded" | "badRequest")), _) => {
                AiError::Rejected(format!("codex_{code}"))
            }
            // The API refused the request itself, before any model work: a
            // schema it does not take, a malformed parameter.
            (Some("other"), Some(status @ 400..=499)) => {
                let code = refusal.and_then(|(_, code)| code);
                AiError::Rejected(match code {
                    Some(code) => format!("codex_request_refused:http_{status}:{code}"),
                    None => format!("codex_request_refused:http_{status}"),
                })
            }
            (Some("sessionBudgetExceeded"), _) => {
                AiError::InvalidOutput("codex_sessionBudgetExceeded".to_owned())
            }
            (Some(code), _) => AiError::CompletionUnknown(format!("codex_{code}")),
            (None, Some(status)) => AiError::Transient(format!("codex_http_{status}")),
            (None, None) if connection_failure.is_some() => {
                AiError::Transient("codex_connection_failed".to_owned())
            }
            (None, None) => AiError::CompletionUnknown("codex_turn_failed".to_owned()),
        }
    }
}

/// The status and code of the API error body an `other` turn failure
/// carries as its `message` (codex-cli 0.163.0 forwards the Responses API's
/// own frame: `{"type":"error","error":{"code":...},"status":400}`). The
/// code is kept only when it is a short identifier, so no free text reaches
/// the log.
fn api_refusal(error: &Value) -> Option<(u64, Option<String>)> {
    let body: Value = serde_json::from_str(error.get("message")?.as_str()?).ok()?;
    let status = body.get("status")?.as_u64()?;
    let code = body
        .pointer("/error/code")
        .and_then(Value::as_str)
        .filter(|code| {
            !code.is_empty()
                && code.len() <= 64
                && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
        .map(str::to_owned);
    Some((status, code))
}

impl AiBackend for CodexAppServerBackend {
    fn id(&self) -> ProviderId {
        ProviderId::CODEX
    }

    /// The app-server is resident, so its descendants and size are measured
    /// after each turn and held to the router's caps.
    fn measurable(&self) -> bool {
        true
    }

    fn availability(&self) -> Availability {
        if self.resolved_binary().is_none() {
            return Availability::NotInstalled;
        }
        let mut guard = self.lock();
        let session = match self.ensure_session(&mut guard) {
            Ok(session) => session,
            Err(error) => {
                return Availability::Unavailable {
                    reason: error.to_string(),
                };
            }
        };
        let account = match session.request("account/read", json!({}), CONTROL_TIMEOUT) {
            Ok(account) => account,
            Err(error) => {
                return Availability::Unavailable {
                    reason: error.to_string(),
                };
            }
        };
        if account.get("account").is_none_or(Value::is_null) {
            return Availability::NeedsLogin;
        }
        match session.request("model/list", json!({}), CONTROL_TIMEOUT) {
            Ok(models) => {
                let offered = models
                    .get("data")
                    .and_then(Value::as_array)
                    .is_some_and(|models| {
                        models.iter().any(|m| {
                            m.get("id").and_then(Value::as_str) == Some(&self.config.model)
                        })
                    });
                if offered {
                    Availability::Ready
                } else {
                    Availability::Unavailable {
                        reason: format!("model_not_offered:{}", self.config.model),
                    }
                }
            }
            Err(error) => Availability::Unavailable {
                reason: error.to_string(),
            },
        }
    }

    /// `model/list` is the app-server's own answer, so nothing above this
    /// backend keeps a list of Codex models.
    fn models(&self) -> ModelCatalog {
        if self.resolved_binary().is_none() {
            return ModelCatalog::Unknown {
                reason: "codex_not_installed".to_owned(),
            };
        }
        let mut guard = self.lock();
        let session = match self.ensure_session(&mut guard) {
            Ok(session) => session,
            Err(error) => {
                return ModelCatalog::Unknown {
                    reason: error.to_string(),
                };
            }
        };
        match session.request("model/list", json!({}), CONTROL_TIMEOUT) {
            Ok(models) => match models.get("data").and_then(Value::as_array) {
                Some(offered) => {
                    let id =
                        |model: &Value| model.get("id").and_then(Value::as_str).map(str::to_owned);
                    let recommended = offered
                        .iter()
                        .find(|model| model.get("isDefault") == Some(&Value::Bool(true)))
                        .and_then(id);
                    // A session with no model or effort named runs what the
                    // account's `config.toml` names, which this private home
                    // does not carry, else the model Codex recommends and
                    // that model's own effort. A configuration that cannot
                    // be read may name others, so the list has no default
                    // then, of either.
                    let run = &self.config.run;
                    let configured = codex_home::configured(&|name| run.variable(name)).ok();
                    let effort = |model: &Value| {
                        let own = model.get("defaultReasoningEffort").and_then(Value::as_str);
                        let configured = configured.as_ref()?;
                        configured.effort.as_deref().or(own).map(str::to_owned)
                    };
                    let default = configured
                        .as_ref()
                        .and_then(|configured| configured.model.clone().or(recommended));
                    let listed = offered.iter().filter_map(|model| {
                        Some(Model {
                            effort: effort(model),
                            efforts: efforts_taken(model),
                            ..Model::plain(id(model)?)
                        })
                    });
                    ModelCatalog::Offered(listed.collect()).with_default(default.as_deref())
                }
                // The field is the contract; without it the list is unknown
                // rather than empty.
                None => ModelCatalog::Unknown {
                    reason: "model_list_without_data".to_owned(),
                },
            },
            Err(error) => ModelCatalog::Unknown {
                reason: error.to_string(),
            },
        }
    }

    fn execute(&self, request: &AiRequest, cancel: &CancelToken) -> Result<AiResponse, AiError> {
        let mut guard = self.lock();
        let session = self.ensure_session(&mut guard)?;
        let pid = session.child.id();
        let result = self.run_turn(session, request, cancel);
        session.last_activity = Instant::now();
        // A refusal or a lost connection means the child is gone; measure the
        // live tree otherwise, while the lock still holds the session still.
        let child_gone = matches!(
            result,
            Err(AiError::ProviderUnavailable(_) | AiError::CompletionUnknown(_))
        );
        *self.measurement.lock().unwrap_or_else(|e| e.into_inner()) = if child_gone {
            ProcessMeasurement::Unavailable
        } else {
            process::measure(pid)
        };
        if child_gone {
            // Take the dead session out, release the lock, then drop it: its
            // shutdown runs `Session::terminate` and a lost-but-not-yet-dead
            // child can hold that for the full graceful grace, which must not
            // block the mutex other callers (the idle reaper, `restart`, the
            // backend's own `Drop`) wait on. The next request starts a fresh
            // one.
            let dead = guard.take();
            drop(guard);
            drop(dead);
        }
        result
    }

    fn last_measurement(&self) -> ProcessMeasurement {
        *self.measurement.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn restart(&self) {
        let victim = self.lock().take();
        // Drop outside the lock: shutdown may take a few seconds and no other
        // request can start one meanwhile.
        drop(victim);
        *self.measurement.lock().unwrap_or_else(|e| e.into_inner()) =
            ProcessMeasurement::Unavailable;
    }
}

impl Drop for CodexAppServerBackend {
    fn drop(&mut self) {
        self.reaper_stop.store(true, Ordering::SeqCst);
        // End the child now rather than waiting for the reaper to notice.
        let victim = self.lock().take();
        drop(victim);
        if let Some(handle) = self.reaper.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
    }
}

/// The efforts a `model/list` entry says its model takes; `None` where it
/// does not say.
fn efforts_taken(model: &Value) -> Option<Vec<String>> {
    let levels = model.get("supportedReasoningEfforts")?.as_array()?;
    Some(
        levels
            .iter()
            .filter_map(|level| level.get("reasoningEffort")?.as_str())
            .map(str::to_owned)
            .collect(),
    )
}

/// Watches the last-activity clock and ends the app-server once it has been
/// idle past [`IDLE_TIMEOUT`], releasing it during the quiet the 2026-09-17
/// incident held it through.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn spawn_idle_reaper(
    session: Arc<Mutex<Option<Session>>>,
    sink: Arc<dyn AiLogSink>,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("hide-ai-codex-idle".to_owned())
        .spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                // Sleep in short steps so the thread joins promptly on drop
                // (a CLI that builds a router and exits must not wait a whole
                // tick), while still only checking idle once per tick.
                let mut waited = Duration::ZERO;
                while waited < REAPER_TICK {
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                    waited += Duration::from_millis(200);
                }
                let victim = {
                    let mut guard = session.lock().unwrap_or_else(|e| e.into_inner());
                    match guard.as_ref() {
                        Some(active) if active.last_activity.elapsed() >= IDLE_TIMEOUT => {
                            guard.take()
                        }
                        _ => None,
                    }
                };
                if let Some(active) = victim {
                    let pid = active.child.id();
                    // Drop outside the lock so the graceful shutdown does not
                    // hold requests.
                    drop(active);
                    let mut event = AiLogEvent::new("ai.app_server.idle_exit");
                    event.provider = Some(ProviderId::CODEX);
                    event.app_server_pid = Some(pid);
                    event.detail = Some(format!("idle_s={}", IDLE_TIMEOUT.as_secs()));
                    sink.log(event);
                }
            }
        })
        .expect("idle reaper thread")
}

enum Wait {
    Elapsed,
    Gone(AiError),
}

/// How a control request ended without a result. Only a rejection proves
/// the server declined the request; the other two leave its fate open,
/// which matters once the request is a turn.
enum RequestFailure {
    /// The server answered with a JSON-RPC error.
    Rejected { method: &'static str, code: i64 },
    /// No answer before the control timeout.
    Unanswered { method: &'static str },
    /// The child or its connection is gone.
    Gone(AiError),
}

impl RequestFailure {
    /// The classification for a request the server has not acted on yet.
    fn before_submission(self) -> AiError {
        match self {
            Self::Rejected { method, code } => {
                AiError::Transient(format!("rpc_error:{method}:{code}"))
            }
            Self::Unanswered { method } => AiError::Transient(format!("control_timeout:{method}")),
            Self::Gone(error) => error,
        }
    }

    /// The classification once the request may already be running.
    fn after_submission(self) -> AiError {
        match self {
            Self::Rejected { .. } => self.before_submission(),
            Self::Unanswered { method } => {
                AiError::CompletionUnknown(format!("control_timeout:{method}"))
            }
            Self::Gone(error) => AiError::CompletionUnknown(error.to_string()),
        }
    }
}

/// `--disable <feature>` for each of [`DISABLED_FEATURES`].
fn disabled_features() -> impl Iterator<Item = String> {
    DISABLED_FEATURES
        .iter()
        .flat_map(|feature| ["--disable".to_owned(), (*feature).to_owned()])
}

impl Session {
    /// Starts the app-server in `home`. No MCP server starts with it: Codex
    /// starts a thread's servers at `thread/start` (measured on codex-cli
    /// 0.155.1 and 0.167.2), where the account's own folder switches them off.
    fn spawn(
        program: &Program,
        cwd: &Path,
        run: &ItemRun,
        home: CodexHome,
    ) -> Result<Self, AiError> {
        let args = match home {
            CodexHome::Private(_) => CodexAppServerBackend::spawn_arguments(),
            CodexHome::Account(_) => CodexAppServerBackend::account_arguments(),
        };
        let mut command = program.command();
        program.apply(&mut command);
        // The item's variables, then the home over its own: in a private home
        // the account is reached through the `auth.json` link alone.
        for (key, value) in &run.env {
            command.env(key, value);
        }
        command
            .args(args)
            .current_dir(cwd)
            .env("CODEX_HOME", home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = OwnedChild::spawn(&mut command).map_err(|error| {
            AiError::ProviderUnavailable(format!("app_server_spawn_failed:{}", error.kind()))
        })?;
        let stdin = child
            .take_stdin()
            .ok_or_else(|| AiError::ProviderUnavailable("app_server_no_stdin".to_owned()))?;
        let stdout = child
            .take_stdout()
            .ok_or_else(|| AiError::ProviderUnavailable("app_server_no_stdout".to_owned()))?;
        let (sender, incoming) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(line) => {
                        if line.trim().is_empty() {
                            continue;
                        }
                        if let Ok(value) = serde_json::from_str::<Value>(&line)
                            && sender.send(Line::Message(value)).is_err()
                        {
                            return;
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = sender.send(Line::Eof);
        });
        let mut session = Self {
            child,
            stdin: Some(stdin),
            incoming,
            pending: VecDeque::new(),
            next_id: 0,
            last_activity: Instant::now(),
            default_efforts: None,
            home,
        };
        session.request(
            "initialize",
            json!({"clientInfo": {"name": "hide-ai", "version": env!("CARGO_PKG_VERSION")}}),
            CODEX_START_TIMEOUT,
        )?;
        session.notify("initialized", json!({}))?;
        Ok(session)
    }

    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn write(&mut self, message: &Value) -> Result<(), AiError> {
        let mut line = serde_json::to_vec(message)
            .map_err(|_| AiError::Transient("request_not_encodable".to_owned()))?;
        line.push(b'\n');
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| AiError::ProviderUnavailable("app_server_stdin_closed".to_owned()))?;
        stdin
            .write_all(&line)
            .and_then(|()| stdin.flush())
            .map_err(|error| {
                AiError::ProviderUnavailable(format!("app_server_write_failed:{}", error.kind()))
            })
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<(), AiError> {
        self.write(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    /// A control request the server has not acted on: any failure is a
    /// refusal and safe to repeat.
    fn request(
        &mut self,
        method: &'static str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, AiError> {
        self.request_raw(method, params, timeout)
            .map_err(RequestFailure::before_submission)
    }

    fn request_raw(
        &mut self,
        method: &'static str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, RequestFailure> {
        self.next_id += 1;
        let id = self.next_id;
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .map_err(RequestFailure::Gone)?;
        let deadline = Instant::now() + timeout;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(RequestFailure::Unanswered { method });
            }
            let message = match self.recv(deadline - now) {
                Ok(message) => message,
                Err(Wait::Elapsed) => continue,
                Err(Wait::Gone(error)) => return Err(RequestFailure::Gone(error)),
            };
            if message.get("id").and_then(Value::as_u64) == Some(id)
                && message.get("method").is_none()
            {
                if let Some(error) = message.get("error") {
                    let code = error.get("code").and_then(Value::as_i64).unwrap_or(0);
                    return Err(RequestFailure::Rejected { method, code });
                }
                return Ok(message.get("result").cloned().unwrap_or(Value::Null));
            }
            self.route(message).map_err(RequestFailure::Gone)?;
        }
    }

    /// Next notification, draining what a control request set aside first.
    fn next_message(&mut self, timeout: Duration) -> Result<Value, Wait> {
        if let Some(message) = self.pending.pop_front() {
            return Ok(message);
        }
        let message = self.recv(timeout)?;
        if message.get("id").is_some() && message.get("method").is_some() {
            self.route(message).map_err(Wait::Gone)?;
            return Err(Wait::Elapsed);
        }
        Ok(message)
    }

    fn recv(&mut self, timeout: Duration) -> Result<Value, Wait> {
        match self.incoming.recv_timeout(timeout) {
            Ok(Line::Message(message)) => Ok(message),
            Ok(Line::Eof) | Err(RecvTimeoutError::Disconnected) => {
                let status = match self.child.try_wait() {
                    Ok(Some(status)) => {
                        status.code().map_or("signal".to_owned(), |c| c.to_string())
                    }
                    _ => "unknown".to_owned(),
                };
                Err(Wait::Gone(AiError::ProviderUnavailable(format!(
                    "app_server_exited:{status}"
                ))))
            }
            Err(RecvTimeoutError::Timeout) => Err(Wait::Elapsed),
        }
    }

    /// A server-to-client request (an approval) cannot happen under
    /// `approvalPolicy: never` with a read-only sandbox; refuse it so the
    /// server never waits on us. Notifications are kept for the turn loop.
    fn route(&mut self, message: Value) -> Result<(), AiError> {
        if let (Some(id), Some(_)) = (message.get("id"), message.get("method")) {
            let id = id.clone();
            return self.write(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": "hide-ai does not serve requests"},
            }));
        }
        self.pending.push_back(message);
        Ok(())
    }

    /// Asks the server to stop the turn and waits briefly for its completion
    /// so the next request starts on a quiet connection. The child lives on.
    fn interrupt(&mut self, thread_id: &str, turn_id: &str) {
        let _ = self.request(
            "turn/interrupt",
            json!({"threadId": thread_id, "turnId": turn_id}),
            INTERRUPT_GRACE,
        );
        let deadline = Instant::now() + INTERRUPT_GRACE;
        while Instant::now() < deadline {
            match self.next_message(POLL) {
                Ok(message)
                    if message.get("method").and_then(Value::as_str) == Some("turn/completed")
                        && message.pointer("/params/threadId").and_then(Value::as_str)
                            == Some(thread_id) =>
                {
                    return;
                }
                Ok(_) | Err(Wait::Elapsed) => {}
                Err(Wait::Gone(_)) => return,
            }
        }
    }

    /// Starts a thread in the account's own folder with every MCP server its
    /// configuration declares switched off. Codex reads `config.toml` again
    /// at every `thread/start` and merges an override into it name by name
    /// (no switch turns every server off, codex-cli 0.155.1 to 0.167.2), so
    /// the names are read with `config/read` from the thread's folder, for
    /// its project layers too, right before each start and switched off in
    /// the thread's own `config`. A name that left the file in between makes
    /// Codex refuse the thread (`invalid transport`, measured), so a refused
    /// start is tried once more when the names read again differ. A server
    /// added in between starts for that thread: the window AI_PROVIDERS.md
    /// states (5 to 32 ms on macOS).
    fn start_thread_with_servers_off(
        &mut self,
        mut params: Value,
        cwd: &Path,
    ) -> Result<Value, AiError> {
        let servers = self.mcp_servers(cwd)?;
        params["config"] = servers_off(&servers);
        let refused = match self.request_raw("thread/start", params.clone(), CONTROL_TIMEOUT) {
            Err(refused @ RequestFailure::Rejected { .. }) => refused,
            answered => return answered.map_err(RequestFailure::before_submission),
        };
        let again = self.mcp_servers(cwd)?;
        if again == servers {
            return Err(refused.before_submission());
        }
        params["config"] = servers_off(&again);
        self.request("thread/start", params, CONTROL_TIMEOUT)
    }

    /// The names of the MCP servers the account's configuration declares, as
    /// `config/read` reads it from `cwd`. An answer without that table refuses
    /// the request, since then no server could be switched off; a
    /// configuration that declares none answers an empty table (measured).
    fn mcp_servers(&mut self, cwd: &Path) -> Result<Vec<String>, AiError> {
        let read = self.request("config/read", json!({"cwd": cwd}), CONTROL_TIMEOUT)?;
        let servers = read
            .pointer("/config/mcp_servers")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                AiError::ProviderUnavailable("codex_config_without_mcp_servers".to_owned())
            })?;
        // Sorted, so two reads compare by their names alone: Codex answers
        // the table in no fixed order (measured).
        let mut names: Vec<String> = servers.keys().cloned().collect();
        names.sort();
        Ok(names)
    }

    /// The reasoning effort `model` takes by default, as this server's
    /// `model/list` says (`defaultReasoningEffort`), read once per session;
    /// `None` for a model the list does not carry or gives no default.
    fn default_effort(&mut self, model: &str) -> Result<Option<String>, AiError> {
        if self.default_efforts.is_none() {
            let listed = self.request("model/list", json!({}), CONTROL_TIMEOUT)?;
            let models = listed
                .get("data")
                .and_then(Value::as_array)
                .ok_or_else(|| AiError::Transient("model_list_without_data".to_owned()))?;
            let efforts = models
                .iter()
                .filter_map(|listed| {
                    Some((
                        listed.get("id")?.as_str()?.to_owned(),
                        listed.get("defaultReasoningEffort")?.as_str()?.to_owned(),
                    ))
                })
                .collect();
            self.default_efforts = Some(efforts);
        }
        Ok(self
            .default_efforts
            .iter()
            .flatten()
            .find(|(id, _)| id == model)
            .map(|(_, effort)| effort.clone()))
    }

    /// Seconds until the primary window resets, when the server knows.
    fn retry_after(&mut self) -> Option<Duration> {
        let limits = self
            .request("account/rateLimits/read", json!({}), CONTROL_TIMEOUT)
            .ok()?;
        let resets_at = limits
            .pointer("/rateLimits/primary/resetsAt")
            .and_then(Value::as_u64)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        Some(Duration::from_secs(resets_at.saturating_sub(now)))
    }

    /// Ends the child through one path: close stdin (its EOF is the
    /// app-server's shutdown signal and ends the whole tree), then escalate to
    /// SIGTERM and finally SIGKILL if it has not exited. Every exit path -
    /// `Drop`, a session swap, an over-budget restart - goes through here.
    fn terminate(&mut self) {
        let pid = self.child.id();
        // 1. stdin EOF: the app-server's own graceful shutdown.
        self.stdin = None;
        if self.wait_for_exit(SHUTDOWN_GRACE) {
            // Whatever the wrapper left in its group goes too: a helper that
            // outlived its parent is the leak the process cap exists for.
            let _ = self.child.kill_tree();
            return;
        }
        // 2. SIGTERM (an immediate end where the system has no polite one).
        let _ = platform::terminate(pid);
        if self.wait_for_exit(SHUTDOWN_GRACE) {
            let _ = self.child.kill_tree();
            return;
        }
        // 3. SIGKILL for the wrapper and everything it started, and reap so
        // no zombie is left.
        let _ = self.child.kill_tree();
        let _ = self.child.wait();
    }

    #[allow(clippy::disallowed_methods)] // a production wait, not test code
    fn wait_for_exit(&mut self, grace: Duration) -> bool {
        let deadline = Instant::now() + grace;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) => {}
                Err(_) => return false,
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(
                POLL.min(deadline - Instant::now())
                    .max(Duration::from_millis(1)),
            );
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.terminate();
    }
}

/// A thread's `config` that switches off each of `servers`: an object keyed by
/// the name, which Codex does not split at a `.` (measured).
fn servers_off(servers: &[String]) -> Value {
    let off: serde_json::Map<String, Value> = servers
        .iter()
        .map(|name| (name.clone(), json!({"enabled": false})))
        .collect();
    json!({"mcp_servers": off})
}

/// What the usage ledger counts from a thread's running total, or `None` when
/// the total does not give it (D-11). `inputTokens` includes both cache
/// categories, so they come out of it; reasoning is part of output. Required
/// counts are input and output; a missing cache count is zero, and a
/// subtraction below zero is an inconsistent report, not a count.
fn ledger_tokens(model: &str, total: &Value) -> Option<ModelTokens> {
    let count = |key: &str| total.get(key).and_then(Value::as_u64);
    let cache_read = count("cachedInputTokens").unwrap_or(0);
    let cache_write = count("cacheWriteInputTokens").unwrap_or(0);
    let input = count("inputTokens")?
        .checked_sub(cache_read)?
        .checked_sub(cache_write)?;
    let output = count("outputTokens")?;
    let reasoning = count("reasoningOutputTokens");
    if reasoning.is_some_and(|reasoning| reasoning > output) {
        return None;
    }
    Some(ModelTokens {
        model: model.to_owned(),
        input,
        output,
        cache_read,
        cache_write,
        cache_write_1h: 0,
        reasoning,
        lower_bound: false,
    })
}

/// The account's own folder (with-hide/hide#2531), which no Unix account is
/// refused a link for, so these start the stand-in app-server there by
/// hand; whether a machine takes that folder is `codex_home`'s test. The
/// stand-in rereads the servers the configuration declares at every request,
/// as Codex rereads `config.toml`, and records each one a thread starts; its
/// switches go through the item's variables, so no test here changes this
/// process's environment.
#[cfg(all(test, unix))]
mod account_home_tests {
    use super::*;
    use crate::NoopLogSink;

    struct Account {
        dir: tempfile::TempDir,
    }

    impl Account {
        /// An account folder whose configuration declares `servers`.
        fn declaring(servers: &[&str]) -> Self {
            let dir = tempfile::tempdir().expect("a test folder is creatable");
            std::fs::create_dir(dir.path().join("codex")).expect("the account folder is creatable");
            let account = Self { dir };
            account.declare(servers);
            account
        }

        /// The user edits the configuration to declare `servers`.
        fn declare(&self, servers: &[&str]) {
            std::fs::write(self.file("mcp.json"), json!(servers).to_string())
                .expect("the server list writes");
        }

        fn folder(&self) -> PathBuf {
            self.dir.path().join("codex")
        }

        fn file(&self, name: &str) -> String {
            self.dir.path().join(name).display().to_string()
        }

        fn run(&self, switches: &[(&str, &str)]) -> ItemRun {
            let mut env = vec![
                ("FAKE_MCP_FILE".to_owned(), self.file("mcp.json")),
                ("FAKE_MCP_STARTED_FILE".to_owned(), self.file("started")),
                ("FAKE_THREADS_FILE".to_owned(), self.file("threads")),
                ("FAKE_STARTS_FILE".to_owned(), self.file("starts")),
                ("FAKE_ENV_FILE".to_owned(), self.file("env.json")),
                ("FAKE_TURN_FILE".to_owned(), self.file("turn.json")),
            ];
            env.extend(
                switches
                    .iter()
                    .map(|(key, value)| ((*key).to_owned(), (*value).to_owned())),
            );
            ItemRun { env, program: None }
        }

        fn spawn(&self, run: &ItemRun) -> Session {
            Session::spawn(
                &fake(),
                &std::env::temp_dir(),
                run,
                CodexHome::Account(self.folder()),
            )
            .expect("the app-server starts")
        }

        fn lines(&self, name: &str) -> Vec<String> {
            match std::fs::read_to_string(self.file(name)) {
                Ok(text) => text.lines().map(str::to_owned).collect(),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(error) => panic!("{name} is unreadable: {error}"),
            }
        }

        /// Every MCP server a thread started, in order.
        fn started_servers(&self) -> Vec<String> {
            self.lines("started")
        }

        /// The parameters of every `thread/start`, in order.
        fn threads(&self) -> Vec<Value> {
            self.lines("threads")
                .iter()
                .map(|line| serde_json::from_str(line).expect("a thread is recorded as JSON"))
                .collect()
        }

        /// The `config` of every `thread/start`, in order.
        fn thread_configs(&self) -> Vec<Value> {
            self.threads()
                .into_iter()
                .map(|thread| thread["config"].clone())
                .collect()
        }

        /// The argument vector of every app-server started, in order.
        fn starts(&self) -> Vec<Vec<String>> {
            self.lines("starts")
                .iter()
                .map(|line| serde_json::from_str(line).expect("a start is recorded as JSON"))
                .collect()
        }

        fn recorded(&self, name: &str) -> Value {
            serde_json::from_str(&std::fs::read_to_string(self.file(name)).expect("recorded"))
                .expect("recorded as JSON")
        }
    }

    fn fake() -> Program {
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-app-server.py");
        Program::resolve(&fake, None).expect("the stand-in is a file")
    }

    fn backend(run: &ItemRun) -> CodexAppServerBackend {
        CodexAppServerBackend::new(
            CodexConfig {
                binary: PathBuf::from("codex"),
                model: DEFAULT_MODEL.to_owned(),
                cwd: None,
                search_path: None,
                run: run.clone(),
            },
            Arc::new(NoopLogSink),
        )
    }

    /// The value following each `-c`.
    fn settings(args: &[String]) -> Vec<&str> {
        args.windows(2)
            .filter(|pair| pair[0] == "-c")
            .map(|pair| pair[1].as_str())
            .collect()
    }

    fn turn_request(efforts: Vec<(ProviderId, String)>) -> AiRequest {
        AiRequest {
            feature_id: "fixture".into(),
            request_id: crate::RequestId("req-1".to_owned()),
            subject_id: "pane-1".to_owned(),
            system: "Answer as JSON.".to_owned(),
            input: "hello".to_owned(),
            output_schema: json!({"type": "object"}),
            deadline: Duration::from_secs(10),
            schema_version: "fixture.v1".into(),
            pick: None,
            output_language: None,
            answer: AnswerMode::default(),
            provider_efforts: efforts,
        }
    }

    fn ask(backend: &CodexAppServerBackend, session: &mut Session) -> Result<AiResponse, AiError> {
        backend.run_turn(session, &turn_request(Vec::new()), &CancelToken::new())
    }

    #[test]
    fn the_account_folder_runs_with_its_hooks_notify_and_instructions_off() {
        let account = Account::declaring(&["docs"]);
        let run = account.run(&[]);
        let mut session = account.spawn(&run);
        ask(&backend(&run), &mut session).expect("the turn completes");
        assert_eq!(
            account.recorded("env.json")["CODEX_HOME"],
            account.folder().display().to_string(),
        );
        drop(session);

        let starts = account.starts();
        assert_eq!(starts.len(), 1, "one app-server start: {starts:?}");
        let settings = settings(&starts[0]);
        for expected in [
            "notify=[]",
            r#"model_provider="openai""#,
            "skills.include_instructions=false",
            r#"developer_instructions="""#,
        ] {
            assert!(
                settings.contains(&expected),
                "{expected} missing from {settings:?}"
            );
        }
        assert!(
            starts[0]
                .windows(2)
                .any(|pair| pair == ["--disable", "hooks"]),
            "hooks stay off: {:?}",
            starts[0]
        );
        assert!(
            account.folder().is_dir(),
            "the account's folder outlives the session"
        );
    }

    #[test]
    fn every_server_the_configuration_declares_stays_off_for_the_thread() {
        let account = Account::declaring(&["docs", "acme.search", "a\"quote"]);
        let run = account.run(&[]);
        let mut session = account.spawn(&run);
        ask(&backend(&run), &mut session).expect("the turn completes");

        assert_eq!(account.started_servers(), Vec::<String>::new());
    }

    /// Codex reads `config.toml` at `thread/start`, not at its own start, so
    /// a server added after the app-server started is switched off too, from
    /// a configuration that declared none.
    #[test]
    fn a_server_added_after_the_app_server_started_stays_off() {
        let account = Account::declaring(&[]);
        let run = account.run(&[]);
        let mut session = account.spawn(&run);
        account.declare(&["late"]);
        ask(&backend(&run), &mut session).expect("the turn completes");

        assert_eq!(account.started_servers(), Vec::<String>::new());
    }

    #[test]
    fn a_server_added_between_two_requests_stays_off() {
        let account = Account::declaring(&["docs"]);
        let run = account.run(&[]);
        let backend = backend(&run);
        let mut session = account.spawn(&run);
        ask(&backend, &mut session).expect("the first turn completes");
        account.declare(&["docs", "added"]);
        ask(&backend, &mut session).expect("the second turn completes");

        assert_eq!(account.started_servers(), Vec::<String>::new());
    }

    /// Switching off a name the configuration no longer holds makes Codex
    /// refuse the thread, so an edit that removes a server must not stop
    /// Hide AI.
    #[test]
    fn a_server_removed_before_the_thread_starts_is_read_again_and_the_thread_tried_once_more() {
        let account = Account::declaring(&["docs", "gone"]);
        let run = account.run(&[("FAKE_MCP_AFTER_CONFIG_READ", r#"["docs"]"#)]);
        let mut session = account.spawn(&run);
        ask(&backend(&run), &mut session).expect("the second thread starts");

        let threads = account.thread_configs();
        assert_eq!(threads.len(), 2, "{threads:?}");
        assert_eq!(
            threads[1],
            json!({"mcp_servers": {"docs": {"enabled": false}}})
        );
        assert_eq!(account.started_servers(), Vec::<String>::new());
    }

    #[test]
    fn a_refused_thread_whose_servers_read_again_the_same_is_not_tried_again() {
        // Two names, which the stand-in answers in another order the second
        // time, as Codex may.
        let account = Account::declaring(&["docs", "notes"]);
        let run = account.run(&[("FAKE_THREAD_START_REFUSED", "1")]);
        let mut session = account.spawn(&run);
        assert!(ask(&backend(&run), &mut session).is_err());
        assert_eq!(account.thread_configs().len(), 1);
    }

    #[test]
    fn a_configuration_codex_cannot_read_starts_no_thread() {
        let account = Account::declaring(&["docs"]);
        let run = account.run(&[("FAKE_CONFIG_READ_FAIL", "1")]);
        let mut session = account.spawn(&run);
        assert!(ask(&backend(&run), &mut session).is_err());
        assert!(
            account.thread_configs().is_empty(),
            "no server could be switched off"
        );
        assert_eq!(account.started_servers(), Vec::<String>::new());
    }

    /// What this code sends for the live request, as the stand-in receives
    /// it in an account folder, written to `HIDE_AI_LIVE_EVIDENCE` as
    /// `requests.json` for the Windows check to replay; not a check itself.
    #[test]
    #[ignore = "writes the live request for the Windows check"]
    fn the_live_request_as_codex_receives_it() {
        let account = Account::declaring(&["docs"]);
        let run = account.run(&[("FAKE_DEFAULT_EFFORT", "medium")]);
        let mut session = account.spawn(&run);
        backend(&run)
            .run_turn(
                &mut session,
                &super::live_tests::live_request(),
                &CancelToken::new(),
            )
            .expect("the turn completes");
        let evidence = PathBuf::from(
            std::env::var("HIDE_AI_LIVE_EVIDENCE").expect("HIDE_AI_LIVE_EVIDENCE names the folder"),
        );
        std::fs::create_dir_all(&evidence).expect("the evidence folder is creatable");
        let sent = json!({
            "thread_start": account.threads()[0],
            "turn_start": account.recorded("turn.json"),
        });
        std::fs::write(
            evidence.join("requests.json"),
            serde_json::to_string_pretty(&sent).expect("the requests serialize"),
        )
        .expect("the requests write");
    }

    /// The account's `model_reasoning_effort` would apply to a turn that
    /// names none, so the turn names the model's default instead; an effort
    /// the feature chose still wins.
    #[test]
    fn a_turn_in_the_account_folder_names_the_models_default_effort_unless_one_was_chosen() {
        let account = Account::declaring(&[]);
        let run = account.run(&[("FAKE_DEFAULT_EFFORT", "low")]);
        let backend = backend(&run);
        let mut session = account.spawn(&run);

        ask(&backend, &mut session).expect("the turn completes");
        assert_eq!(account.recorded("turn.json")["effort"], "low");

        let chosen = vec![(ProviderId::CODEX, "high".to_owned())];
        backend
            .run_turn(&mut session, &turn_request(chosen), &CancelToken::new())
            .expect("the turn completes");
        assert_eq!(account.recorded("turn.json")["effort"], "high");
    }
}

/// The real, logged-in `codex` found on this machine's search, on both of a
/// request's paths, writing what each run showed to `HIDE_AI_LIVE_EVIDENCE`:
/// model ids, outcome classes, counts and marker names, never an account
/// field or a prompt.
///
/// ```sh
/// HIDE_AI_LIVE_EVIDENCE=<folder> HIDE_TEST_CODEX_ACCOUNTS=<case>,<case> \
///   scripts/verify-cargo.sh nextest -p hide-ai --lib --run-ignored only -E 'test(/live_tests::/)'
/// ```
///
/// An account-folder case is a folder holding `home/.codex` (a
/// `config.toml` that declares MCP servers, hooks and `notify`, the hooks
/// trusted, and `auth.json` linked to a signed-in account), `markers/`,
/// where each of those stand-ins writes a file when it runs, and
/// `stand-in.json`, the command and leading arguments of an MCP stand-in.
#[cfg(test)]
mod live_tests {
    use super::*;
    use crate::{AiRouter, NoopLogSink, RouterConfig};

    /// The request both live paths send, and the one the Windows check
    /// replays (`account_home_tests::the_live_request_as_codex_receives_it`).
    /// Schema mode hands `outputSchema` to the API's strict mode, which
    /// refuses an object that does not close its properties (HTTP 400
    /// `invalid_json_schema`), so it closes them as a feature's schema does.
    pub(super) fn live_request() -> AiRequest {
        AiRequest {
            feature_id: "live".into(),
            request_id: crate::RequestId("live-1".to_owned()),
            subject_id: "pane-1".to_owned(),
            system: "Name the developer's task in a few words. Answer as JSON.".to_owned(),
            input: "user: please rename the build script".to_owned(),
            output_schema: json!({
                "type": "object",
                "required": ["summary"],
                "additionalProperties": false,
                "properties": {"summary": {"type": "string"}},
            }),
            deadline: Duration::from_secs(120),
            schema_version: "live.v1".into(),
            pick: None,
            output_language: None,
            answer: AnswerMode::Schema,
            provider_efforts: Vec::new(),
        }
    }

    fn evidence() -> PathBuf {
        let evidence = PathBuf::from(
            std::env::var("HIDE_AI_LIVE_EVIDENCE").expect("HIDE_AI_LIVE_EVIDENCE names the folder"),
        );
        std::fs::create_dir_all(&evidence).expect("the evidence folder is creatable");
        evidence
    }

    fn class<T>(outcome: &Result<T, AiError>) -> &'static str {
        match outcome {
            Ok(_) => "ok",
            Err(error) => error.class(),
        }
    }

    /// The name of every log event, in order.
    #[derive(Default)]
    struct EventNames(Mutex<Vec<String>>);

    impl AiLogSink for EventNames {
        fn log(&self, event: AiLogEvent) {
            self.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(event.event.to_string());
        }
    }

    /// The model list, then one request through the router, on whichever
    /// home this account gets (`account` where the link needs a privilege).
    #[test]
    #[ignore = "needs a logged-in codex on the search"]
    fn real_codex_lists_its_models_and_answers_one_request() {
        let events = Arc::new(EventNames::default());
        let backend = Arc::new(CodexAppServerBackend::new(
            CodexConfig::default(),
            events.clone(),
        ));
        let ModelCatalog::Offered(models) = backend.models() else {
            panic!("the live model list was not offered");
        };
        assert!(!models.is_empty());
        let router = AiRouter::new(
            vec![backend.clone()],
            RouterConfig {
                priority: vec![ProviderId::CODEX.into()],
                ..RouterConfig::default()
            },
            Arc::new(NoopLogSink),
        );
        let outcome = router.execute(&live_request(), &CancelToken::new());
        let names = events.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let home = if names.iter().any(|name| name == "ai.codex_home.account") {
            "account"
        } else {
            "private"
        };
        std::fs::write(
            evidence().join("codex-live.json"),
            serde_json::to_string_pretty(&json!({
                "models": models.iter().map(|model| model.id.as_str()).collect::<Vec<_>>(),
                "codex_home": home,
                "request_outcome": class(&outcome),
                "events": names,
            }))
            .expect("the record serializes"),
        )
        .expect("the record writes");
        assert!(outcome.is_ok(), "{outcome:?}");
    }

    /// The account's own folder, taken by hand since this machine may make
    /// the link: the model list and two requests, a server declared after
    /// the app-server started and another between the requests, on each
    /// case of `HIDE_TEST_CODEX_ACCOUNTS`. No MCP server, hook or `notify`
    /// may run, and nothing may reach the history or the conversation list.
    #[cfg(unix)]
    #[test]
    #[ignore = "needs a logged-in codex on the search and prepared account folders"]
    fn real_codex_in_an_account_folder_runs_none_of_its_servers_hooks_or_notify() {
        let cases = std::env::var("HIDE_TEST_CODEX_ACCOUNTS")
            .expect("HIDE_TEST_CODEX_ACCOUNTS names the cases");
        let mut records = Vec::new();
        for case in cases.split(',').map(PathBuf::from) {
            records.push(account_case(&case));
        }
        std::fs::write(
            evidence().join("codex-live-account.json"),
            serde_json::to_string_pretty(&records).expect("the record serializes"),
        )
        .expect("the record writes");
        for record in &records {
            assert_eq!(record["requests"], json!(["ok", "ok"]), "{record}");
            assert_eq!(record["markers"], json!([]), "{record}");
            assert_eq!(record["threads_listed"], 0, "{record}");
            assert_eq!(record["sessions_files"], 0, "{record}");
            assert_eq!(record["history"], false, "{record}");
            assert_eq!(record["session_index"], false, "{record}");
        }
    }

    fn account_case(case: &Path) -> Value {
        let folder = case.join("home/.codex");
        let backend = CodexAppServerBackend::new(CodexConfig::default(), Arc::new(NoopLogSink));
        let program = backend.resolved_binary().expect("codex is installed");
        let cwd = backend.folder().expect("the empty folder is made");
        let mut session = Session::spawn(
            &program,
            &cwd,
            &backend.config.run,
            CodexHome::Account(folder.clone()),
        )
        .expect("the app-server starts in the account folder");
        let declared_at_start = session.mcp_servers(&cwd).expect("config/read");
        declare(case, "after.start");
        let listed = session
            .request("model/list", json!({}), CONTROL_TIMEOUT)
            .expect("model/list");
        let models = listed["data"].as_array().map_or(0, Vec::len);
        let first = backend.run_turn(&mut session, &live_request(), &CancelToken::new());
        declare(case, "between \"requests\"");
        let second = backend.run_turn(&mut session, &live_request(), &CancelToken::new());
        let declared_at_end = session.mcp_servers(&cwd).expect("config/read");
        let threads = session
            .request("thread/list", json!({}), CONTROL_TIMEOUT)
            .expect("thread/list");
        // A stand-in writes its marker the moment it starts, and a server a
        // thread starts is up before that thread's turn ends.
        drop(session);
        let mut markers: Vec<String> = std::fs::read_dir(case.join("markers"))
            .expect("the markers folder is readable")
            .map(|entry| {
                entry
                    .expect("a marker entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        markers.sort();
        let sessions = folder.join("sessions");
        let sessions_files = if sessions.is_dir() {
            walk_files(&sessions)
        } else {
            0
        };
        json!({
            "case": case.file_name().map(|name| name.to_string_lossy().into_owned()),
            "declared_at_start": declared_at_start,
            "declared_at_end": declared_at_end,
            "models": models,
            "requests": [class(&first), class(&second)],
            "markers": markers,
            "threads_listed": threads["data"].as_array().map_or(usize::MAX, Vec::len),
            "sessions_files": sessions_files,
            "history": folder.join("history.jsonl").exists(),
            "session_index": folder.join("session_index.jsonl").exists(),
        })
    }

    /// Declares one more MCP stand-in in the case's `config.toml`, as the
    /// user editing it would.
    fn declare(case: &Path, name: &str) {
        let stand_in: Value = serde_json::from_str(
            &std::fs::read_to_string(case.join("stand-in.json")).expect("stand-in.json"),
        )
        .expect("stand-in.json is JSON");
        let mut args: Vec<Value> = stand_in["args"].as_array().expect("args").clone();
        args.push(json!(name));
        args.push(json!(case.join("markers").display().to_string()));
        let table = format!(
            "\n[mcp_servers.{}]\ncommand = {}\nargs = {}\n",
            Value::from(name),
            stand_in["command"],
            Value::from(args),
        );
        let config = case.join("home/.codex/config.toml");
        let mut text = std::fs::read_to_string(&config).expect("config.toml");
        text.push_str(&table);
        std::fs::write(&config, text).expect("config.toml writes");
    }

    fn walk_files(folder: &Path) -> usize {
        std::fs::read_dir(folder)
            .expect("readable")
            .map(|entry| {
                let path = entry.expect("an entry").path();
                if path.is_dir() { walk_files(&path) } else { 1 }
            })
            .sum()
    }
}
