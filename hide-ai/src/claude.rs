//! `claude -p --output-format json`, one child per request.
//!
//! Print mode is Claude Code's only official structured-output path: there is
//! no `app-server` equivalent in `claude --help`. The flag set below is not a
//! preference. Measured on claude 2.1.267, a bare `claude -p` loads the whole
//! agent harness into the system prompt (32,903 cached input tokens) and
//! answers the wrong question, reviewing the transcript instead of
//! classifying it; `--system-prompt` with `--tools ''` and
//! `--setting-sources ''` strips that to 1,188 input tokens and returns a
//! schema-validated `structured_output`. Dropping any of the three is not a
//! cost regression, it is a wrong answer. The measurements are recorded in
//! `agents/runs/hide-ai-claude-backend/claude-print-mode-measurements.md`.
//!
//! One child per request, never a persistent one: a second request to a live
//! child reuses its `session_id` and accumulates the conversation.
//!
//! `--bare` is unusable here. It reads `ANTHROPIC_API_KEY` only and never the
//! OAuth keychain, so it is incompatible with the subscription login that is
//! the user's own credential.
//!
//! The same print mode answers `/usage`, a local command the CLI resolves
//! against its own login: no model turn, no cost, and the account's weekly
//! window as text in the result frame. That is how the toolbar's Weekly Usage
//! reads Claude Code, so Hide itself never touches the keychain; see
//! [`ClaudeCliBackend::usage_text`].

use std::ffi::OsString;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::program::{ItemRun, Program};
use crate::runner::{self, Environment, Run, Spec};
use crate::text_cli::{json_from_text, system_with_schema};
use crate::{
    AiBackend, AiError, AiRequest, AiResponse, AiUsage, AnswerMode, Availability, CancelToken,
    Model, ModelCatalog, ModelTokens, ProviderId,
};

/// The default for background features. With thinking off (see
/// [`THINKING_OFF`]) sonnet answered the label prompt in 3.6 to 7 s with about
/// 165 output tokens and followed its rules best of the aliases measured;
/// haiku without thinking was as fast but broke the rules, and haiku with
/// thinking took 56 to 81 s. Measured 2026-10-02 on claude 2.1.287.
pub const DEFAULT_MODEL: &str = "sonnet";

/// What Memory is asked for while nobody picked a model: it reads every
/// conversation in the background, where nobody waits for the answer, so the
/// cheaper token matters more than the seconds its thinking takes.
pub const LIGHT_MODEL: &str = "haiku";

/// The variable and value that turn thinking off for a model turn.
///
/// Print mode thinks by default, and a background answer is a short JSON
/// object: on 2026-10-02 the context label spent a median 2,656 output tokens
/// (at most 9,425) to return about 100, which put its median at 28 s and 17%
/// of requests past their 60 s deadline. There is no flag for it:
/// `--settings '{"alwaysThinkingEnabled":false}'` left the thinking in place,
/// and this variable removed it. It is set on the child whatever the
/// operator's environment says, so a budget exported in their shell cannot
/// bring the latency back. `claude-haiku-5-5` ignores it (384 to 403 thinking
/// tokens for a 60 token answer, measured 2026-10-16 on claude 2.1.301), which
/// the attempt line's `thinking_tokens` shows.
pub const THINKING_OFF: (&str, &str) = ("MAX_THINKING_TOKENS", "0");

/// The variable and value that write a model turn's prompt cache for five
/// minutes instead of an hour.
///
/// Every request is a new child with its own transcript, so of what a turn
/// writes to the cache only the fixed prefix (the system prompt and the
/// schema) is ever read again; the transcript is written and never read. On
/// a subscription the CLI writes for an hour, which the API prices at twice
/// the input rate, and five minutes at 1.25 times. Measured 2026-11-11 on
/// claude 2.1.322 with claude-haiku-5-5: a second call with the same system
/// prompt read the 2,281-token prefix and wrote its 3,472-token transcript,
/// and with this variable wrote its transcript as five-minute writes. It is
/// set on the child whatever the operator's environment says, like
/// [`THINKING_OFF`].
pub const PROMPT_CACHE_TTL: (&str, &str) = ("CLAUDE_CODE_PROMPT_CACHE_TTL", "5m");

/// How long the account's model list is kept before the CLI is asked again.
/// Settings reads the list while the Hide AI tab is on screen, and a model list
/// is not worth a child process every few seconds.
const MODELS_TTL: Duration = Duration::from_secs(600);
/// The `initialize` request answers from the CLI's own state without a model
/// turn; the bound covers a cold Node start on a loaded machine.
const MODELS_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the list is waited for with stdin open for what is asked after
/// it. The CLI answers in about 0.1 s (2.1.358, 2026-12-24); past this, stdin
/// closes, so a wrapper that reads its whole input before it starts the CLI,
/// and a CLI slow to start, still give the list, without its efforts.
const LIST_PATIENCE: Duration = Duration::from_secs(2);
/// How long the default model and the efforts of all the listed models
/// together may take once the list is in hand, so a CLI that is slow to say
/// them, or never does, holds the list no longer than this.
const EFFORTS_TIMEOUT: Duration = Duration::from_secs(1);

/// The availability probe is a local process that reads a token file; it has
/// no reason to take longer than this, and the router must not stall on it.
const AUTH_TIMEOUT: Duration = Duration::from_secs(15);
/// `/usage` is a local command: the measured run answers in under a second,
/// and the bound covers a cold Node start on a loaded machine. Past it the
/// child is killed and the popover keeps its last answer or says so.
const USAGE_TIMEOUT: Duration = Duration::from_secs(30);
/// The only variables a `/usage` child receives, and which they are is
/// `hide-platform`'s rule for a child that must find the account's login
/// (`process::LOGIN_CHILD_VARIABLES`). On macOS and Linux that is `HOME`,
/// `PATH`, `USER`, `LOGNAME` and `TMPDIR`: `USER` is what lets the CLI find
/// its keychain account (without it the CLI prints `/cost` text as if logged
/// out), `HOME` and `PATH` locate the login and Node. On Windows it is the
/// variables Node and the CLI read there instead (`USERPROFILE`,
/// `SystemRoot`, `APPDATA`, the standard system folders, and
/// `CLAUDE_CODE_GIT_BASH_PATH` for the Git Bash the CLI needs). Everything else is withheld on purpose:
/// without a pane's identity (`HIDE_PANE_ID`, or `HERDR_ENV`) the operator's hooks exit early, and
/// without `CLAUDECODE` the CLI does not think it is nested.
pub const USAGE_ENVIRONMENT: &[&str] = hide_platform::process::LOGIN_CHILD_VARIABLES;

#[derive(Clone, Debug)]
pub struct ClaudeConfig {
    /// `claude` on `PATH` by default; an explicit path is used as given.
    pub binary: PathBuf,
    /// A model alias (`haiku`, `sonnet`, `opus`, `fable`) or a full name.
    pub model: String,
    /// The folder a child runs in; `None` is Hide AI's own
    /// (`runner::folder`), which keeps a project's own CLAUDE.md out of the
    /// prompt: `--setting-sources ''` does not stop CLAUDE.md discovery, the
    /// folder does.
    pub cwd: Option<PathBuf>,
    /// The `PATH` the CLI is looked for on and run with. `None` is this
    /// account's search (`hide_platform::programs`); a caller that has to
    /// choose it, such as a test with a stand-in login shell, gives one built
    /// by `hide_platform::programs::cli_path_with`.
    pub search_path: Option<OsString>,
    /// The item this backend runs as: its account's and profile's variables
    /// and its wrapper, for every child it starts (PRD agent-profiles-phase2
    /// D-09). The default is the built-in default profile.
    pub run: ItemRun,
}

impl Default for ClaudeConfig {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("claude"),
            model: DEFAULT_MODEL.to_owned(),
            cwd: None,
            search_path: None,
            run: ItemRun::default(),
        }
    }
}

/// Why a `/usage` read produced no text. The caller decides what each one
/// means for the screen; no variant carries output, a token, or an account.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "error", content = "kind", rename_all = "snake_case")]
pub enum UsageError {
    /// The binary is not on `PATH` (or the configured path is not a file).
    NotInstalled,
    /// The child outlived [`USAGE_TIMEOUT`] and was killed.
    Timeout,
    Cancelled,
    /// The child could not be started, exited non-zero, or reported
    /// `is_error`; the payload is the diagnostic token only.
    Failed(String),
    /// stdout was not a result frame, or the frame had no `result` text.
    NoResultFrame,
    /// The CLI said it is not signed in, or was never signed in here.
    NotAuthenticated,
}

/// Drives the installed Claude Code CLI in print mode, one child per request.
pub struct ClaudeCliBackend {
    config: ClaudeConfig,
    /// The account's model list and when it was read.
    models: Mutex<Option<(Instant, ModelCatalog)>>,
}

impl ClaudeCliBackend {
    pub fn new(config: ClaudeConfig) -> Self {
        Self {
            config,
            models: Mutex::new(None),
        }
    }

    /// The exact argument vector one request is started with. The prompt body
    /// is not here: it goes on stdin, so no transcript reaches an argument
    /// list, a process listing, or the argv length limit.
    ///
    /// `output_schema` is the schema the CLI itself enforces, or `None` when
    /// the system prompt carries it and the answer is read from the text
    /// ([`AnswerMode::PlainJson`]).
    pub fn print_arguments(
        model: &str,
        effort: Option<&str>,
        system: &str,
        output_schema: Option<&Value>,
    ) -> Vec<String> {
        let mut arguments = vec![
            "-p".to_owned(),
            "--model".to_owned(),
            model.to_owned(),
            // The three that decide whether the answer is right at all.
            "--system-prompt".to_owned(),
            system.to_owned(),
            "--tools".to_owned(),
            String::new(),
            "--setting-sources".to_owned(),
            String::new(),
            // Nothing else may enter the turn or outlive it.
            "--strict-mcp-config".to_owned(),
            "--disable-slash-commands".to_owned(),
            "--no-session-persistence".to_owned(),
            "--permission-prompts".to_owned(),
            "none".to_owned(),
            "--output-format".to_owned(),
            "json".to_owned(),
        ];
        if let Some(schema) = output_schema {
            arguments.extend(["--json-schema".to_owned(), schema.to_string()]);
        }
        if let Some(effort) = effort {
            arguments.extend(["--effort".to_owned(), effort.to_owned()]);
        }
        arguments
    }

    /// The argument vector the availability probe is started with.
    pub fn auth_arguments() -> Vec<String> {
        vec!["auth".to_owned(), "status".to_owned(), "--json".to_owned()]
    }

    /// The argument vector a weekly-usage read is started with. `/usage` is
    /// answered locally, so none of the model-turn flags apply. Two matter:
    /// `--no-session-persistence` keeps the read out of `~/.claude/projects/`
    /// and every resume list, and `--setting-sources ''` keeps the operator's
    /// hooks and plugins from running for it. A session-start hook may leave
    /// a folder in `~/.claude/session-env/` for every session, which Claude
    /// Code never removes; measured 2026-10-18 on claude 2.1.302, the read
    /// left one every five minutes with the settings and none without them,
    /// and answered the same windows either way.
    pub fn usage_arguments() -> Vec<String> {
        vec![
            "-p".to_owned(),
            "/usage".to_owned(),
            "--output-format".to_owned(),
            "json".to_owned(),
            "--no-session-persistence".to_owned(),
            "--setting-sources".to_owned(),
            String::new(),
        ]
    }

    /// Runs `/usage` and returns the result frame's `result` text: the CLI's
    /// own rendering of the account's limits, which the caller parses.
    ///
    /// The child gets [`USAGE_ENVIRONMENT`] and nothing else, and runs in the
    /// configured `cwd`. The text is returned whatever it says: a CLI that
    /// cannot read its login still exits 0 with `is_error: false` and prints
    /// `/cost` text instead, so "logged out" is the caller's reading of the
    /// text, not a class this function can name.
    pub fn usage_text(&self, cancel: &CancelToken) -> Result<String, UsageError> {
        self.usage_text_in(&[], cancel)
    }

    /// [`Self::usage_text`] of the account the variables `set` name (a
    /// profile's `CLAUDE_CONFIG_DIR`, PRD agent-profiles B23), set on the
    /// child alone.
    pub fn usage_text_in(
        &self,
        set: &[(&str, String)],
        cancel: &CancelToken,
    ) -> Result<String, UsageError> {
        let binary = self.resolved_binary().ok_or(UsageError::NotInstalled)?;
        let mut variables = self.config.run.set();
        variables.extend(set.iter().cloned());
        let run = runner::run(
            &Spec {
                binary: &binary,
                args: &Self::usage_arguments(),
                cwd: self.config.cwd.as_deref(),
                stdin: None,
                environment: Environment::Login,
                set: &variables,
                deadline: USAGE_TIMEOUT,
            },
            cancel,
        )
        .map_err(|error| match error {
            runner::RunError::Deadline => UsageError::Timeout,
            runner::RunError::Cancelled => UsageError::Cancelled,
            other => UsageError::Failed(other.diagnostic("usage")),
        })?;
        // A non-zero exit is the child failing, whatever it printed on the
        // way down; only a child that finished is held to the frame shape.
        if !run.succeeded() {
            return Err(UsageError::Failed(format!("usage_exit_{}", run.exit())));
        }
        let frame = result_frame(&run.stdout).ok_or(UsageError::NoResultFrame)?;
        if frame.get("is_error").and_then(Value::as_bool) == Some(true) {
            return Err(UsageError::Failed("usage_is_error".to_owned()));
        }
        frame
            .get("result")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or(UsageError::NoResultFrame)
    }

    fn resolved_binary(&self) -> Option<Program> {
        self.config
            .run
            .program(&self.config.binary, self.config.search_path.as_deref())
    }

    /// The argument vector the account's model list is asked with: the
    /// stream-json control protocol with no message, so no model turn runs
    /// and nothing is persisted. It reads the account's own settings, as a
    /// session started there does, with their hooks off, since no session
    /// starts here.
    pub fn models_arguments() -> Vec<String> {
        [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--no-session-persistence",
            "--tools",
            "",
            "--setting-sources",
            "user",
            "--settings",
            r#"{"disableAllHooks":true}"#,
            "--strict-mcp-config",
            "--disable-slash-commands",
        ]
        .map(str::to_owned)
        .to_vec()
    }

    /// The first two lines written to the child's stdin for
    /// [`Self::models_arguments`]: the list, and the settings the CLI
    /// resolved, which say the model a session with none named runs.
    /// [`ModelsRead`] asks the rest.
    const MODELS_REQUESTS: &'static str = concat!(
        r#"{"type":"control_request","request_id":"hide-models","request":{"subtype":"initialize"}}"#,
        "\n",
        r#"{"type":"control_request","request_id":"hide-default-model","request":{"subtype":"get_settings"}}"#,
        "\n",
    );

    /// Asks the CLI which models the logged-in account can use, which one a
    /// session started with none runs and the effort each runs at when a
    /// start names none, in the item's own environment and settings: the
    /// variables of its account and profile, and its wrapper, which is what
    /// moves the list to a gateway's models.
    ///
    /// The answers also carry the account (an email, an organization, the
    /// plan) and its whole settings, their variables among them: only the
    /// models' names and efforts are read from them, and no part of them is
    /// logged or returned. A CLI from before the settings request leaves the
    /// list without a default or an effort, never with a guessed one, and a
    /// list already read stands when a later answer does not come.
    fn read_models(&self, binary: &Program) -> Result<ModelCatalog, String> {
        let mut read = ModelsRead::default();
        let run = runner::converse(
            &Spec {
                binary,
                args: &Self::models_arguments(),
                cwd: self.config.cwd.as_deref(),
                stdin: Some(Self::MODELS_REQUESTS),
                environment: Environment::Inherit,
                set: &self.config.run.set(),
                deadline: MODELS_TIMEOUT,
            },
            &CancelToken::new(),
            runner::Patience {
                first: LIST_PATIENCE,
                rest: EFFORTS_TIMEOUT,
            },
            &mut |line| read.hear(line),
        );
        match (read.models, run) {
            (Some(models), _) => {
                Ok(ModelCatalog::Offered(models).with_default(read.runs.as_deref()))
            }
            (None, Ok(run)) => Err(format!("claude_models_unreadable:exit={}", run.exit())),
            (None, Err(error)) => Err(error.diagnostic("claude_models")),
        }
    }
}

/// One read of the account's models over the control protocol: what the CLI
/// answered so far, and which model it is asked about now.
///
/// The CLI says the effort of the model it is on (`get_settings`'s
/// `applied.effort`), so each listed model is switched to and asked in turn
/// in the one child: the settings' own effort, or that model's where they
/// name none, which differs between models. A switch to a listed model makes
/// no request, changes no settings file and ends with the child (claude
/// 2.1.357, 2026-12-24: about 10 ms each); one to an unlisted model asks the
/// service, so none is made. A second request is read before the switch is
/// done, so each waits for the last one's answer. The list and the default
/// model are in hand before the first switch, and stand whatever comes of it;
/// everything after the list has [`EFFORTS_TIMEOUT`] in all. A list that takes
/// longer than [`LIST_PATIENCE`] comes without efforts.
#[derive(Default)]
struct ModelsRead {
    models: Option<Vec<Model>>,
    /// The model a session with none named runs.
    runs: Option<String>,
    /// Whether the CLI answered what it resolved, or refused to.
    settled: bool,
    /// The listed model being asked about.
    at: usize,
}

impl ModelsRead {
    fn hear(&mut self, line: &str) -> ControlFlow<(), Option<String>> {
        let Ok(frame) = serde_json::from_str::<Value>(line.trim()) else {
            return ControlFlow::Continue(None);
        };
        if frame.get("type").and_then(Value::as_str) != Some("control_response") {
            return ControlFlow::Continue(None);
        }
        let applied = |field: &str| {
            frame
                .pointer("/response/response/applied")?
                .get(field)?
                .as_str()
                .map(str::to_owned)
        };
        let refused = frame.pointer("/response/subtype").and_then(Value::as_str) != Some("success");
        match frame
            .pointer("/response/request_id")
            .and_then(Value::as_str)
        {
            Some("hide-default-model") => {
                self.runs = applied("model");
                self.settled = true;
                if refused {
                    // A CLI from before the request says no model's effort either.
                    self.at = usize::MAX;
                }
            }
            Some("hide-switch") if !refused => {
                return ControlFlow::Continue(Some(control_request(
                    "hide-effort",
                    json!({"subtype": "get_settings"}),
                )));
            }
            Some("hide-switch") => self.at += 1,
            Some("hide-effort") => {
                if let Some(model) = self.models.as_mut().and_then(|m| m.get_mut(self.at)) {
                    model.effort = applied("effort");
                }
                self.at += 1;
            }
            // The list is known by what it holds: a wrapper's own answer may
            // name no request.
            id => match parse_models(line) {
                Some(models) => self.models = Some(models),
                None if id == Some("hide-models") => return ControlFlow::Break(()),
                None => return ControlFlow::Continue(None),
            },
        }
        match &self.models {
            Some(models) if self.settled => match models.get(self.at) {
                Some(model) => ControlFlow::Continue(Some(control_request(
                    "hide-switch",
                    json!({"subtype": "set_model", "model": model.id}),
                ))),
                None => ControlFlow::Break(()),
            },
            // The list is in hand: writing nothing more yet starts the bound of
            // what is still to come, a settings answer that never does included.
            Some(_) => ControlFlow::Continue(Some(String::new())),
            None => ControlFlow::Continue(None),
        }
    }
}

/// One control request as a line of the child's stdin.
fn control_request(id: &str, request: Value) -> String {
    let mut line =
        json!({"type": "control_request", "request_id": id, "request": request}).to_string();
    line.push('\n');
    line
}

/// The control answer that carries `field`; `None` for a refusal or no
/// answer.
fn control_answer(stdout: &str, field: &str) -> Option<Value> {
    stdout.lines().find_map(|line| {
        let mut frame = serde_json::from_str::<Value>(line.trim()).ok()?;
        if frame.get("type").and_then(Value::as_str) != Some("control_response") {
            return None;
        }
        let response = frame.get_mut("response")?;
        if response.get("subtype").and_then(Value::as_str) != Some("success") {
            return None;
        }
        let answer = response.get_mut("response")?.take();
        answer.get(field).is_some().then_some(answer)
    })
}

/// The models in the `initialize` control response, in the order the CLI
/// lists them, without `default`: that is the CLI choosing for the account,
/// which the shell offers as "CLI default" (no `--model`) instead.
///
/// Each is its `value`, which `--model` takes, and its `displayName`, which
/// the CLI's own menu shows. Behind a gateway the CLI names the gateway's
/// model there (`ANTHROPIC_DEFAULT_SONNET_MODEL` set makes `sonnet` show as
/// that model, measured 2026-11-10 on claude 2.1.319), so two values can show
/// one name: the first of them stands for it, since either runs that model
/// (PRD agent-profiles-phase2 B8).
fn parse_models(stdout: &str) -> Option<Vec<Model>> {
    let answer = control_answer(stdout, "models")?;
    let models = answer.get("models")?.as_array()?;
    let mut listed: Vec<Model> = Vec::new();
    for model in models {
        let Some(id) = model.get("value").and_then(Value::as_str) else {
            continue;
        };
        if id == "default" {
            continue;
        }
        let label = model
            .get("displayName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|label| !label.is_empty() && *label != id);
        let shown = label.unwrap_or(id);
        if listed
            .iter()
            .any(|seen| seen.label.as_deref().unwrap_or(&seen.id) == shown)
        {
            continue;
        }
        // The model a session started with it records (`opus` runs as
        // `claude-opus-5-5`, claude 2.1.340 on 2026-12-09).
        let runs = model
            .get("resolvedModel")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|runs| !runs.is_empty() && *runs != id);
        listed.push(Model {
            id: id.to_owned(),
            label: label.map(str::to_owned),
            runs: runs.map(str::to_owned),
            default: false,
            effort: None,
            efforts: efforts_taken(model),
        });
    }
    (!listed.is_empty()).then_some(listed)
}

/// The efforts `model`'s entry says it takes, none for one the CLI says
/// takes no effort; `None` where the entry says neither.
fn efforts_taken(model: &Value) -> Option<Vec<String>> {
    match model.get("supportsEffort").and_then(Value::as_bool) {
        Some(false) => Some(Vec::new()),
        _ => {
            let levels = model.get("supportedEffortLevels")?.as_array()?;
            let named = levels.iter().filter_map(Value::as_str);
            Some(named.map(str::to_owned).collect())
        }
    }
}

impl AiBackend for ClaudeCliBackend {
    fn id(&self) -> ProviderId {
        ProviderId::CLAUDE
    }

    /// `claude auth status --json` is the contract for the login state. The
    /// credentials file is never read: the CLI's own answer is the record.
    fn availability(&self) -> Availability {
        let Some(binary) = self.resolved_binary() else {
            return Availability::NotInstalled;
        };
        let run = match runner::run(
            &Spec {
                binary: &binary,
                args: &Self::auth_arguments(),
                cwd: self.config.cwd.as_deref(),
                stdin: None,
                environment: Environment::Inherit,
                set: &self.config.run.set(),
                deadline: AUTH_TIMEOUT,
            },
            &CancelToken::new(),
        ) {
            Ok(run) => run,
            Err(error) => {
                return Availability::Unavailable {
                    reason: error.diagnostic("auth"),
                };
            }
        };
        let status = match serde_json::from_str::<Value>(run.stdout.trim()) {
            Ok(status) => status,
            Err(_) => {
                return Availability::Unavailable {
                    reason: format!("auth_status_unreadable:exit={}", run.exit()),
                };
            }
        };
        match status.get("loggedIn").and_then(Value::as_bool) {
            Some(true) => Availability::Ready,
            Some(false) => Availability::NeedsLogin,
            // The field is the contract; without it nothing is known, and a
            // guess either way would be a silent default over an unknown.
            None => Availability::Unavailable {
                reason: "auth_status_without_logged_in".to_owned(),
            },
        }
    }

    /// The models the logged-in account can use, asked of the CLI itself (the
    /// `initialize` control request) and kept for ten minutes. A CLI that is
    /// not installed or does not answer reports why instead of a list the
    /// account may not be able to use (B36).
    fn models(&self) -> ModelCatalog {
        let Some(binary) = self.resolved_binary() else {
            return ModelCatalog::Unknown {
                reason: "claude_not_installed".to_owned(),
            };
        };
        let mut cached = self.models.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((read_at, models)) = cached.as_ref()
            && read_at.elapsed() < MODELS_TTL
        {
            return models.clone();
        }
        match self.read_models(&binary) {
            Ok(offered) => {
                *cached = Some((Instant::now(), offered.clone()));
                offered
            }
            Err(reason) => ModelCatalog::Unknown { reason },
        }
    }

    fn execute(&self, request: &AiRequest, cancel: &CancelToken) -> Result<AiResponse, AiError> {
        let binary = self
            .resolved_binary()
            .ok_or_else(|| AiError::ProviderUnavailable("claude_not_installed".to_owned()))?;
        let mut variables = self.config.run.set();
        variables.push((PROMPT_CACHE_TTL.0, PROMPT_CACHE_TTL.1.to_owned()));
        // Print mode thinks by default; see `THINKING_OFF`. A picked effort
        // is a request for thinking, so it is left on.
        if request.effort(ProviderId::CLAUDE).is_none() {
            variables.push((THINKING_OFF.0, THINKING_OFF.1.to_owned()));
        }
        let (system, schema) = match request.answer {
            AnswerMode::Schema => (
                request.system_prompt().into_owned(),
                Some(&request.output_schema),
            ),
            AnswerMode::PlainJson => (
                system_with_schema(&request.system_prompt(), &request.output_schema),
                None,
            ),
        };
        let run = runner::run(
            &Spec {
                binary: &binary,
                args: &Self::print_arguments(
                    request.model(&self.config.model),
                    request.effort(ProviderId::CLAUDE),
                    &system,
                    schema,
                ),
                cwd: self.config.cwd.as_deref(),
                stdin: Some(&request.input),
                environment: Environment::Inherit,
                set: &variables,
                deadline: request.deadline,
            },
            cancel,
        )
        .map_err(|error| error.into_error("claude"))?;
        answer(&run, request.answer)
    }
}

/// The `result` frame of one finished print-mode run, whichever shape its
/// stdout has.
///
/// `--output-format json` prints the frame as one object, unless the account's
/// global config (`~/.claude.json`, the `/config` "Verbose output" toggle) has
/// `verbose` on: then the same flag prints every event of the run as a JSON
/// array (`system/init`, the messages, then `result`). `--setting-sources ''`
/// does not drop that config, and `--verbose` can only turn it on, so no
/// argument vector pins the shape. Measured 2026-11-05 on claude 2.1.316 to
/// 2.1.318: both shapes carry the same `result` frame, last in the array.
/// Reading only the object made every usage read and every label of such an
/// account end as `no_result_frame` with exit 0 (with-hide/hide#1942).
///
/// `None` is stdout that is not JSON, or has no `result` frame.
fn result_frame(stdout: &str) -> Option<Value> {
    let is_result = |frame: &Value| frame.get("type").and_then(Value::as_str) == Some("result");
    match serde_json::from_str::<Value>(stdout.trim()).ok()? {
        Value::Array(events) => events.into_iter().rev().find(is_result),
        frame => is_result(&frame).then_some(frame),
    }
}

/// Turns one finished child into the answer or the failure it reported.
fn answer(run: &Run, mode: AnswerMode) -> Result<AiResponse, AiError> {
    // The child ran, so the prompt was submitted, and without a result frame
    // nothing says whether the turn completed.
    let Some(frame) = result_frame(&run.stdout) else {
        return Err(AiError::CompletionUnknown(format!(
            "claude_no_result_frame:exit={}",
            run.exit()
        )));
    };
    let failed = frame.get("is_error").and_then(Value::as_bool) == Some(true) || !run.succeeded();
    if failed {
        return Err(classify(&frame, run));
    }
    let value = match mode {
        // The schema-bound answer is `structured_output`, never the `result`
        // string: the CLI validated that field against `--json-schema`.
        AnswerMode::Schema => frame
            .get("structured_output")
            .filter(|value| !value.is_null())
            .cloned()
            .ok_or_else(|| {
                AiError::InvalidOutput("claude_result_without_structured_output".to_owned())
            })?,
        // Without `--json-schema` the object is in the `result` text, plain
        // or inside a code fence; the router checks its shape against the
        // feature's schema, so nothing unvalidated is accepted.
        AnswerMode::PlainJson => frame
            .get("result")
            .and_then(Value::as_str)
            .and_then(json_from_text)
            .ok_or_else(|| AiError::InvalidOutput("claude_result_not_json".to_owned()))?,
    };
    Ok(AiResponse {
        value,
        usage: usage(&frame),
    })
}

/// Maps a failed result frame to the caller's failure classes.
///
/// The mapping is measured, not inferred: each `api_error_status` below was
/// observed end to end by answering the CLI's own API request with that
/// status and reading the frame it printed. `terminal_reason` and `subtype`
/// cover the failures that never reach the API. Nothing reads the prose in
/// `result`, which is localised and carries no class.
fn classify(frame: &Value, run: &Run) -> AiError {
    if let Some(status) = frame.get("api_error_status").and_then(Value::as_u64) {
        return match status {
            401 | 403 => AiError::NotAuthenticated,
            // Print mode names the reset window only inside the localised
            // `result` sentence, so no reset time is claimed here and the
            // router's default cooldown applies.
            429 => AiError::UsageLimited { retry_after: None },
            500.. => AiError::Transient(format!("claude_api_{status}")),
            // A refused request is settled by its input, like a schema the
            // API rejects; asking again with the same input repeats it.
            _ => AiError::Rejected(format!("claude_api_{status}")),
        };
    }
    let terminal_reason = frame.get("terminal_reason").and_then(Value::as_str);
    if let Some(reason @ ("blocking_limit" | "prompt_too_long" | "rapid_refill_breaker")) =
        terminal_reason
    {
        // The transcript did not fit. Deterministic in the input.
        return AiError::Rejected(format!("claude_context_limit:{reason}"));
    }
    match frame.get("subtype").and_then(Value::as_str) {
        Some("error_max_structured_output_retries") => {
            AiError::InvalidOutput("claude_structured_output_retries".to_owned())
        }
        Some("error_max_turns") => AiError::InvalidOutput("claude_max_turns".to_owned()),
        // Anything else is a refusal that may clear: the frame is the CLI's
        // own settled outcome, so nothing ran to completion, and the token
        // that was actually seen travels with the error.
        subtype => AiError::Transient(format!(
            "claude_{}",
            terminal_reason
                .or(subtype)
                .map_or_else(|| format!("exit_{}", run.exit()), str::to_owned)
        )),
    }
}

fn usage(frame: &Value) -> AiUsage {
    let usage = frame.get("usage");
    AiUsage {
        input_tokens: usage
            .and_then(|usage| usage.get("input_tokens"))
            .and_then(Value::as_u64),
        output_tokens: usage
            .and_then(|usage| usage.get("output_tokens"))
            .and_then(Value::as_u64),
        models: ledger_tokens(frame).unwrap_or_default(),
        thinking_tokens: usage
            .and_then(|usage| usage.pointer("/output_tokens_details/thinking_tokens"))
            .and_then(Value::as_u64),
    }
}

/// The five disjoint counts of one result frame, or of one model in it.
#[derive(Clone, Copy, Default)]
struct Counts {
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
    cache_write_1h: u64,
}

impl Counts {
    fn plus(self, other: Self) -> Option<Self> {
        Some(Self {
            input: self.input.checked_add(other.input)?,
            output: self.output.checked_add(other.output)?,
            cache_read: self.cache_read.checked_add(other.cache_read)?,
            cache_write: self.cache_write.checked_add(other.cache_write)?,
            cache_write_1h: 0,
        })
    }

    fn same_as(self, other: Self) -> bool {
        (self.input, self.output, self.cache_read, self.cache_write)
            == (
                other.input,
                other.output,
                other.cache_read,
                other.cache_write,
            )
    }

    fn of(self, model: &str, lower_bound: bool) -> ModelTokens {
        ModelTokens {
            model: model.to_owned(),
            input: self.input,
            output: self.output,
            cache_read: self.cache_read,
            cache_write: self.cache_write,
            cache_write_1h: self.cache_write_1h,
            reasoning: None,
            lower_bound,
        }
    }
}

/// What the usage ledger counts from a result frame, or `None` when the frame
/// does not give it (D-11): `usage` is the whole call and carries the one-hour
/// cache split, `modelUsage` names the models. One model takes `usage` under
/// that model's name. Several take their own `modelUsage` values, which must
/// add up to `usage` in every category; a call with one-hour writes cannot say
/// which model made them, so those models are priced as a lower bound.
/// Required counts are input and output; a missing cache count is zero.
fn ledger_tokens(frame: &Value) -> Option<Vec<ModelTokens>> {
    let usage = frame.get("usage")?;
    let by_model = frame
        .get("modelUsage")?
        .as_object()
        .filter(|models| !models.is_empty())?;
    let count = |value: &Value, key: &str| value.get(key).and_then(Value::as_u64);
    let whole = Counts {
        input: count(usage, "input_tokens")?,
        output: count(usage, "output_tokens")?,
        cache_read: count(usage, "cache_read_input_tokens").unwrap_or(0),
        cache_write: count(usage, "cache_creation_input_tokens").unwrap_or(0),
        cache_write_1h: usage
            .pointer("/cache_creation/ephemeral_1h_input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    };
    if whole.cache_write_1h > whole.cache_write {
        return None;
    }
    if by_model.len() == 1 {
        let (model, _) = by_model.iter().next()?;
        return Some(vec![whole.of(model, false)]);
    }
    let lower_bound = whole.cache_write_1h > 0;
    let mut sum = Counts::default();
    let mut models = Vec::with_capacity(by_model.len());
    for (model, value) in by_model {
        let part = Counts {
            input: count(value, "inputTokens")?,
            output: count(value, "outputTokens")?,
            cache_read: count(value, "cacheReadInputTokens").unwrap_or(0),
            cache_write: count(value, "cacheCreationInputTokens").unwrap_or(0),
            cache_write_1h: 0,
        };
        sum = sum.plus(part)?;
        models.push(part.of(model, lower_bound));
    }
    sum.same_as(whole).then_some(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> Value {
        json!({"type": "object", "required": ["summary"]})
    }

    /// The three flags the measurements name are the reason this test exists:
    /// dropping one produces a confident wrong answer, which no output
    /// assertion would catch.
    #[test]
    fn the_argument_vector_carries_the_three_flags_that_decide_correctness() {
        let args =
            ClaudeCliBackend::print_arguments("haiku", None, "classify this", Some(&schema()));
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--system-prompt", "classify this"]),
            "{args:?}"
        );
        assert!(
            args.windows(2).any(|pair| pair == ["--tools", ""]),
            "{args:?}"
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--setting-sources", ""]),
            "{args:?}"
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--json-schema", &schema().to_string()]),
            "{args:?}"
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--output-format", "json"]),
            "{args:?}"
        );
        assert_eq!(args.first().map(String::as_str), Some("-p"));
        assert!(args.iter().any(|arg| arg == "--no-session-persistence"));
        assert!(!args.iter().any(|arg| arg == "--bare"));
    }

    /// The transcript is the one thing that must not be in argv.
    #[test]
    fn the_prompt_body_is_absent_from_the_argument_vector() {
        let args = ClaudeCliBackend::print_arguments("haiku", None, "sys", Some(&schema()));
        assert!(
            !args.iter().any(|arg| arg.contains("the user's transcript")),
            "{args:?}"
        );
    }

    #[test]
    fn a_picked_effort_reaches_the_argument_vector_and_none_adds_nothing() {
        let plain = ClaudeCliBackend::print_arguments("opus", None, "sys", Some(&schema()));
        assert!(!plain.iter().any(|arg| arg == "--effort"));
        let picked = ClaudeCliBackend::print_arguments("opus", Some("max"), "sys", Some(&schema()));
        assert!(
            picked.windows(2).any(|pair| pair == ["--effort", "max"]),
            "{picked:?}"
        );
    }

    fn frame(extra: Value) -> Value {
        let mut frame = json!({"type": "result", "subtype": "success", "is_error": false});
        let Value::Object(extra) = extra else {
            unreachable!("test frames are objects")
        };
        for (key, value) in extra {
            frame[key] = value;
        }
        frame
    }

    fn run_of(frame: &Value, code: i32) -> Run {
        Run {
            code: Some(code),
            stdout: frame.to_string(),
            stderr: String::new(),
        }
    }

    #[test]
    fn a_result_frame_without_structured_output_is_invalid_output() {
        let ok = frame(json!({"structured_output": {"summary": "x"},
                              "usage": {"input_tokens": 12, "output_tokens": 3}}));
        let response = answer(&run_of(&ok, 0), AnswerMode::Schema).unwrap();
        assert_eq!(response.value["summary"], "x");
        assert_eq!(response.usage.input_tokens, Some(12));
        assert_eq!(response.usage.output_tokens, Some(3));

        // The answer text is present and schema-shaped, and is still not the
        // answer: only `structured_output` is.
        let missing = frame(json!({"result": "{\"summary\":\"x\"}"}));
        assert_eq!(
            answer(&run_of(&missing, 0), AnswerMode::Schema).unwrap_err(),
            AiError::InvalidOutput("claude_result_without_structured_output".to_owned())
        );
        let null = frame(json!({"structured_output": null}));
        assert!(matches!(
            answer(&run_of(&null, 0), AnswerMode::Schema),
            Err(AiError::InvalidOutput(_))
        ));
    }

    fn ledger(frame: &Value) -> Vec<ModelTokens> {
        usage(frame).models
    }

    #[test]
    fn one_model_takes_the_whole_calls_usage_under_its_name() {
        let frame = frame(json!({
            "usage": {"input_tokens": 2, "output_tokens": 7, "cache_creation_input_tokens": 900,
                      "cache_read_input_tokens": 100,
                      "cache_creation": {"ephemeral_1h_input_tokens": 300, "ephemeral_5m_input_tokens": 600}},
            "modelUsage": {"claude-sonnet-4-5": {"inputTokens": 2, "outputTokens": 7}}
        }));
        let [tokens] = ledger(&frame).try_into().unwrap();
        assert_eq!(tokens.model, "claude-sonnet-4-5");
        assert_eq!(
            (
                tokens.input,
                tokens.output,
                tokens.cache_read,
                tokens.cache_write,
                tokens.cache_write_1h
            ),
            (2, 7, 100, 900, 300)
        );
        assert!(!tokens.lower_bound);
    }

    #[test]
    fn several_models_take_their_own_values_when_they_add_up_to_the_call() {
        let frame = frame(json!({
            "usage": {"input_tokens": 30, "output_tokens": 9, "cache_creation_input_tokens": 50,
                      "cache_read_input_tokens": 70,
                      "cache_creation": {"ephemeral_1h_input_tokens": 10}},
            "modelUsage": {
                "claude-haiku-4-5": {"inputTokens": 10, "outputTokens": 4, "cacheReadInputTokens": 70, "cacheCreationInputTokens": 0},
                "claude-sonnet-4-5": {"inputTokens": 20, "outputTokens": 5, "cacheCreationInputTokens": 50}
            }
        }));
        let models = ledger(&frame);
        assert_eq!(models.len(), 2);
        let sonnet = models
            .iter()
            .find(|m| m.model == "claude-sonnet-4-5")
            .unwrap();
        assert_eq!(
            (
                sonnet.input,
                sonnet.output,
                sonnet.cache_read,
                sonnet.cache_write
            ),
            (20, 5, 0, 50)
        );
        // Which model made the one-hour writes is not said.
        assert!(
            models
                .iter()
                .all(|m| m.cache_write_1h == 0 && m.lower_bound)
        );
    }

    #[test]
    fn several_models_without_one_hour_writes_are_exact() {
        let frame = frame(json!({
            "usage": {"input_tokens": 3, "output_tokens": 3},
            "modelUsage": {"a": {"inputTokens": 1, "outputTokens": 1}, "b": {"inputTokens": 2, "outputTokens": 2}}
        }));
        assert!(ledger(&frame).iter().all(|m| !m.lower_bound));
        assert_eq!(ledger(&frame).len(), 2);
    }

    #[test]
    fn a_frame_whose_models_disagree_with_its_usage_is_an_unknown_call() {
        let disagree = frame(json!({
            "usage": {"input_tokens": 3, "output_tokens": 4},
            "modelUsage": {"a": {"inputTokens": 1, "outputTokens": 1}, "b": {"inputTokens": 2, "outputTokens": 2}}
        }));
        assert!(ledger(&disagree).is_empty());
    }

    #[test]
    fn a_frame_without_the_required_counts_or_models_is_an_unknown_call() {
        for broken in [
            json!({"usage": {"output_tokens": 1}, "modelUsage": {"a": {}}}),
            json!({"usage": {"input_tokens": 1}, "modelUsage": {"a": {}}}),
            json!({"usage": {"input_tokens": 1, "output_tokens": 1}, "modelUsage": {}}),
            json!({"usage": {"input_tokens": 1, "output_tokens": 1}}),
            json!({"modelUsage": {"a": {}}}),
            json!({"usage": {"input_tokens": 1, "output_tokens": 1, "cache_creation_input_tokens": 5,
                             "cache_creation": {"ephemeral_1h_input_tokens": 6}},
                   "modelUsage": {"a": {}}}),
        ] {
            assert!(ledger(&frame(broken.clone())).is_empty(), "{broken}");
        }
    }

    #[test]
    fn output_without_a_result_frame_is_completion_unknown() {
        for stdout in ["", "not json", r#"{"type":"system","subtype":"init"}"#] {
            let run = Run {
                code: Some(1),
                stdout: stdout.to_owned(),
                stderr: String::new(),
            };
            match answer(&run, AnswerMode::Schema) {
                Err(AiError::CompletionUnknown(reason)) => {
                    assert!(reason.contains("exit=1"), "{reason}");
                }
                other => panic!("{stdout:?} gave {other:?}"),
            }
        }
    }

    /// Every row here was observed by answering the CLI's own API request
    /// with that status; see the measurements file named in this module.
    #[test]
    fn each_measured_api_error_status_maps_to_its_class() {
        let cases: [(u64, AiError); 6] = [
            (401, AiError::NotAuthenticated),
            (403, AiError::NotAuthenticated),
            (429, AiError::UsageLimited { retry_after: None }),
            (500, AiError::Transient("claude_api_500".to_owned())),
            (529, AiError::Transient("claude_api_529".to_owned())),
            (400, AiError::Rejected("claude_api_400".to_owned())),
        ];
        for (status, expected) in cases {
            let failed = frame(json!({
                "is_error": true,
                "terminal_reason": "api_error",
                "api_error_status": status,
                "result": "API Error"
            }));
            assert_eq!(
                answer(&run_of(&failed, 1), AnswerMode::Schema).unwrap_err(),
                expected,
                "status {status}"
            );
        }
    }

    #[test]
    fn turn_limits_and_context_limits_are_settled_by_the_input() {
        let retries = frame(json!({
            "is_error": true, "subtype": "error_max_structured_output_retries",
            "terminal_reason": "structured_output_retry_exhausted", "errors": []
        }));
        assert_eq!(
            answer(&run_of(&retries, 1), AnswerMode::Schema).unwrap_err(),
            AiError::InvalidOutput("claude_structured_output_retries".to_owned())
        );
        for reason in ["blocking_limit", "prompt_too_long", "rapid_refill_breaker"] {
            let limited = frame(json!({"is_error": true, "terminal_reason": reason}));
            match answer(&run_of(&limited, 1), AnswerMode::Schema) {
                Err(AiError::Rejected(detail)) => {
                    assert!(detail.contains(reason), "{detail}");
                }
                other => panic!("{reason} gave {other:?}"),
            }
        }
    }

    /// An unrecognised failure is never a silent default: it reports the
    /// token the CLI actually printed.
    #[test]
    fn an_unrecognised_failure_carries_the_token_it_was_given() {
        let unknown = frame(json!({"is_error": true, "terminal_reason": "model_error"}));
        assert_eq!(
            answer(&run_of(&unknown, 1), AnswerMode::Schema).unwrap_err(),
            AiError::Transient("claude_model_error".to_owned())
        );
        // A frame that claims success while the process failed is still a
        // failure, and the exit status is what names it.
        let inconsistent = frame(json!({"structured_output": {"summary": "x"}}));
        assert_eq!(
            answer(&run_of(&inconsistent, 7), AnswerMode::Schema).unwrap_err(),
            AiError::Transient("claude_success".to_owned())
        );
    }

    #[test]
    fn a_missing_binary_is_not_installed_and_refuses_before_submitting() {
        let backend = ClaudeCliBackend::new(ClaudeConfig {
            binary: PathBuf::from("/nonexistent/claude-binary-that-does-not-exist"),
            ..ClaudeConfig::default()
        });
        assert_eq!(backend.availability(), Availability::NotInstalled);
        let request = AiRequest {
            feature_id: "test".into(),
            request_id: crate::RequestId("r".to_owned()),
            subject_id: "s".to_owned(),
            system: "sys".to_owned(),
            input: "in".to_owned(),
            output_schema: schema(),
            deadline: Duration::from_secs(1),
            schema_version: "v1".into(),
            pick: None,
            output_language: None,
            answer: crate::AnswerMode::default(),
            provider_efforts: Vec::new(),
        };
        assert_eq!(
            backend.execute(&request, &CancelToken::new()).unwrap_err(),
            AiError::ProviderUnavailable("claude_not_installed".to_owned())
        );
    }

    #[test]
    fn the_models_are_the_values_of_the_initialize_answer_without_the_account() {
        let answer = json!({
            "type": "control_response",
            "response": {
                "subtype": "success",
                "request_id": "hide-models",
                "response": {
                    "models": [
                        {"value": "default", "displayName": "Default (recommended)"},
                        {"value": "opus", "resolvedModel": "claude-opus-5-5",
                         "supportsEffort": true, "supportedEffortLevels": ["low", "high"]},
                        {"value": "sonnet"},
                        {"value": "haiku", "supportsEffort": false}
                    ],
                    "account": {"email": "someone@example.invalid"}
                }
            }
        });
        let stdout = format!("{}\n", answer);
        let models = parse_models(&stdout).unwrap();
        // `opus` runs as the model its `resolvedModel` names, which a session
        // started with it records. The efforts are the entry's own, none for
        // a model that takes none and unknown where it says nothing.
        assert_eq!(
            models,
            [
                Model {
                    runs: Some("claude-opus-5-5".to_owned()),
                    efforts: Some(vec!["low".to_owned(), "high".to_owned()]),
                    ..Model::plain("opus")
                },
                Model::plain("sonnet"),
                Model {
                    efforts: Some(Vec::new()),
                    ..Model::plain("haiku")
                }
            ]
        );
        assert!(!format!("{models:?}").contains("example"));
    }

    /// What claude 2.1.319 answered on 2026-11-10 with a gateway's
    /// variables set (`ANTHROPIC_BASE_URL`, the three
    /// `ANTHROPIC_DEFAULT_*_MODEL` and `ANTHROPIC_CUSTOM_MODEL_OPTION`): the
    /// aliases keep their values and show the gateway's models. A start
    /// passes the value and the menu shows the name, once per name (B8).
    #[test]
    fn a_gateways_models_show_their_names_once_and_run_by_their_values() {
        let answer = json!({
            "type": "control_response",
            "response": {
                "subtype": "success",
                "request_id": "hide-models",
                "response": {"models": [
                    {"value": "default", "displayName": "Default (recommended)"},
                    {"value": "opus", "displayName": "glm-4.6"},
                    {"value": "fable", "displayName": "Fable"},
                    {"value": "sonnet", "displayName": "glm-4.6"},
                    {"value": "haiku", "displayName": "deepseek-chat"},
                    {"value": "deepseek-reasoner", "displayName": "deepseek-reasoner"}
                ]}
            }
        });
        let labelled = |id: &str, label: &str| Model {
            label: Some(label.to_owned()),
            ..Model::plain(id)
        };
        assert_eq!(
            parse_models(&format!("{answer}\n")).unwrap(),
            [
                labelled("opus", "glm-4.6"),
                labelled("fable", "Fable"),
                labelled("haiku", "deepseek-chat"),
                Model::plain("deepseek-reasoner"),
            ]
        );
    }

    #[test]
    fn an_answer_without_models_is_not_a_list() {
        for stdout in [
            "",
            "not json",
            r#"{"type":"system","subtype":"init"}"#,
            r#"{"type":"control_response","response":{"subtype":"error","error":"x"}}"#,
            r#"{"type":"control_response","response":{"subtype":"success","response":{"models":[]}}}"#,
        ] {
            assert_eq!(parse_models(stdout), None, "{stdout}");
        }
    }

    /// One object and the verbose array carry the same frame; the array's
    /// other events are never taken for it.
    #[test]
    fn the_result_frame_is_read_from_an_object_and_from_a_verbose_array() {
        let result = json!({"type": "result", "subtype": "success", "result": "x"});
        let events = json!([
            {"type": "system", "subtype": "init", "result": "not this"},
            {"type": "assistant", "message": {"content": []}},
            result,
        ]);
        assert_eq!(result_frame(&result.to_string()), Some(result.clone()));
        assert_eq!(result_frame(&format!("{events}\n")), Some(result.clone()));
        // Only the last result counts when a run printed more than one.
        let first = json!({"type": "result", "result": "first"});
        assert_eq!(
            result_frame(&json!([first, result]).to_string()),
            Some(result)
        );
    }

    #[test]
    fn stdout_without_a_result_frame_has_none() {
        for stdout in [
            "",
            "Loading...",
            "[]",
            r#"{"type":"system","subtype":"init"}"#,
            r#"[{"type":"system","subtype":"init"},{"type":"assistant"}]"#,
            r#""result""#,
            r#"[{"type":"result"} trailing"#,
        ] {
            assert_eq!(result_frame(stdout), None, "{stdout}");
        }
    }
}
