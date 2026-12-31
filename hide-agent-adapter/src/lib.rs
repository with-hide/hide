//! Static agent declarations shared by hooks, sessions, installation and UI.
//!
//! A dialect id selects code in its existing owner; who each agent is comes
//! from its definition file (`definition`). This crate reads no file and no
//! network at run time, starts no work and keeps no state of a caller's.
//! An adapter lookup borrows the input and static rows: no allocation, lock,
//! normalization buffer or cache. The one exception is
//! `definition::builtins`, which compiles the built-in files' screen rules
//! once, on first use, behind a `LazyLock`, and keeps them for the process.
use schemars::JsonSchema;

pub mod account;
pub use account::{
    Account, AccountKey, AccountRef, LaunchTarget, NodeEnv, Os, Place, Profile, ProfileId, Refusal,
    default_folder, new_account_below, port_file, resolve, resolve_rule,
};
pub mod composer;
mod copies;
pub use copies::{
    Copies, OwnCopies, copy_name, own_copies, replace_copies, runtime_kind, start_adapter,
    started_copy,
};
mod declarations;
pub mod definition;
pub use definition::{AccountPath, McpFormat, Systems, TrustFormat};
mod journey;
pub mod scene;
mod scene_declarations;
pub mod usage;
pub use declarations::{ADAPTERS, ANTIGRAVITY_UPDATE_OFF};
pub use journey::{
    JourneyAdapter, JourneyCells, JourneyLetter, JourneyScene, JourneyWake, journey_contract,
};
mod web;
pub use web::{WebAdapter, web_contract};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum AgentId {
    ClaudeCode,
    Codex,
    Antigravity,
    Grok,
    Pi,
    Omp,
    Hermes,
    OpenCode,
    Gjc,
    Cursor,
}

impl AgentId {
    pub const fn adapter(self) -> &'static AgentAdapter {
        match self {
            Self::Cursor => &declarations::RETIRED_CURSOR,
            _ => &ADAPTERS[self as usize],
        }
    }
}

/// The input and output protocol of an agent's own hook: how its payload
/// names the shell call and session, and how a refusal is written. Claude
/// Code's and Codex's six-event hook, a script file of Hide's in the agent's
/// own folder (Pi's, omp's and Gajae-Code's extension, Hermes's and OpenCode's
/// plugins), which calls the same helper, and Grok's own hook file. Cursor's dialect remains for
/// legacy cleanup.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum HookDialect {
    ClaudeCode,
    Codex,
    Grok,
    Cursor,
    Pi,
    Omp,
    Antigravity,
    Hermes,
    OpenCode,
    Gjc,
}

impl HookDialect {
    pub const ALL: [Self; 9] = [
        Self::ClaudeCode,
        Self::Codex,
        Self::Grok,
        Self::Pi,
        Self::Omp,
        Self::Antigravity,
        Self::Hermes,
        Self::OpenCode,
        Self::Gjc,
    ];

    pub const fn adapter(self) -> &'static AgentAdapter {
        match self {
            Self::ClaudeCode => AgentId::ClaudeCode.adapter(),
            Self::Codex => AgentId::Codex.adapter(),
            Self::Grok => AgentId::Grok.adapter(),
            Self::Cursor => AgentId::Cursor.adapter(),
            Self::Pi => AgentId::Pi.adapter(),
            Self::Omp => AgentId::Omp.adapter(),
            Self::Antigravity => AgentId::Antigravity.adapter(),
            Self::Hermes => AgentId::Hermes.adapter(),
            Self::OpenCode => AgentId::OpenCode.adapter(),
            Self::Gjc => AgentId::Gjc.adapter(),
        }
    }
}

/// Hide's own hook file for an agent of the basic tier
/// (`hide_agent_hooks::guidance`): the events that agent documents, under
/// one marker, beside every other tool's hooks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuidanceDialect {
    Cursor,
    Grok,
    /// agy's `hide` block in `~/.gemini/config/hooks.json`, beside any
    /// other tool's and the operator's blocks: the collaboration tier through a command
    /// hook, since agy's `injectSteps` put text into a prompt and its
    /// `PreToolUse` refuses a call.
    Antigravity,
}

impl GuidanceDialect {
    /// Whether the file's session-start entry adds Hide's guidance to the
    /// agent's context. Grok discards what a session-start hook prints.
    pub const fn prints_guidance(self) -> bool {
        matches!(self, Self::Cursor | Self::Antigravity)
    }
}

/// A script file Hide owns in the agent's own plugin or extension folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PluginDialect {
    /// Pi's, omp's and Gajae-Code's extension: one source, a file for each.
    Pi,
    Omp,
    Gjc,
    /// Hermes's plugin: a folder of Hide's own.
    Hermes,
    /// OpenCode's plugin: a folder of Hide's own with two halves.
    OpenCode,
}

impl PluginDialect {
    /// What the agent calls the file, as a sentence and Settings name it.
    pub const fn noun(self) -> &'static str {
        match self {
            Self::Pi | Self::Omp | Self::Gjc => "extension",
            Self::Hermes | Self::OpenCode => "plugin",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HookInstall {
    Runtime(HookDialect),
    Guidance(GuidanceDialect),
    Plugin(PluginDialect),
    None,
}

/// Where context actually enters the model, independently of installing a hook.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextRoute {
    /// Native SessionStart guidance/index and UserPromptSubmit Memory capsules.
    NativeHook(HookDialect),
    /// A guidance hook whose output the host consumes as model context.
    GuidanceHook(GuidanceDialect),
    /// The host's prompt event carries guidance/index on the first prompt,
    /// and matching Memory cards on subsequent prompts.
    PluginPrompt(PluginDialect),
}

/// A missing context/title capability is a decision with a verifiable reference,
/// never an omitted field or an unexplained `None`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CapabilityAbsence {
    pub reason: &'static str,
    /// Repository-relative owning guide or recorded contract fixture.
    pub evidence: &'static str,
    pub would_change: &'static str,
}

pub type Capability<S> = usage::Support<S, CapabilityAbsence>;

/// How Hide reads the agent's session as a thread of ACP updates
/// (`hide-session`, `thread`; PRD session-thread-acp D-06): the record format
/// its converter reads, and what that agent's records cannot show.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ThreadReading {
    pub format: SessionFormat,
    /// Each part the agent's same-scenario sample cannot show, with why.
    /// A part the converter does draw from that sample must not be listed.
    pub absent: &'static [(ThreadPart, CapabilityAbsence)],
}

/// The parts of a thread every agent's samples are checked for
/// (`hide-session/tests/it/thread.rs`): the first three in the sample of the
/// same task, the model and the effort in the sample of the same one-word
/// reply (docs/adr/0026-session-threads.md, What a reply ran with).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ThreadPart {
    /// An image the operator attached or the agent read.
    Image,
    /// A created or changed file, as a diff.
    FileChange,
    /// A command with its output and how it ended.
    CommandOutput,
    /// The model a reply ran with, named by a record the reply follows.
    Model,
    /// The effort a reply ran with, named by a record the reply follows.
    Effort,
}

impl ThreadPart {
    pub const ALL: [Self; 5] = [
        Self::Image,
        Self::FileChange,
        Self::CommandOutput,
        Self::Model,
        Self::Effort,
    ];
}

impl ThreadReading {
    /// Whether the agent's records show `part`: it is not declared absent.
    pub fn shows(&self, part: ThreadPart) -> bool {
        !self.absent.iter().any(|(absent, _)| *absent == part)
    }
}

/// The local agent session formats Hide reads, each a file per session but
/// Hermes's and OpenCode's, one database of every session.
// `hide_session::Agent` is this type: which reader reads an agent's records.
// The variant names are the wire and store names, in the order the generated
// contract lists them.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SessionFormat {
    Codex,
    Claude,
    Grok,
    Pi,
    Omp,
    Cursor,
    Antigravity,
    Hermes,
    #[serde(rename = "opencode")]
    OpenCode,
    Gjc,
}

impl SessionFormat {
    /// Every format with a reader, the ones no listing walks yet included
    /// ([`Self::supported`]).
    pub const ALL: [Self; 10] = [
        Self::Codex,
        Self::Claude,
        Self::Grok,
        Self::Pi,
        Self::Omp,
        Self::Cursor,
        Self::Antigravity,
        Self::Hermes,
        Self::OpenCode,
        Self::Gjc,
    ];

    pub const fn adapter(self) -> &'static AgentAdapter {
        match self {
            Self::Claude => AgentId::ClaudeCode.adapter(),
            Self::Codex => AgentId::Codex.adapter(),
            Self::Grok => AgentId::Grok.adapter(),
            Self::Pi => AgentId::Pi.adapter(),
            Self::Omp => AgentId::Omp.adapter(),
            Self::Cursor => AgentId::Cursor.adapter(),
            Self::Antigravity => AgentId::Antigravity.adapter(),
            Self::Hermes => AgentId::Hermes.adapter(),
            Self::OpenCode => AgentId::OpenCode.adapter(),
            Self::Gjc => AgentId::Gjc.adapter(),
        }
    }

    /// The session formats Hide reads for the operator, including retained
    /// history for retired agents, independent of active launch, hook or
    /// provider support. Every listing walks this list, so a format whose row
    /// is not in [`ADAPTERS`] yet shows on no screen.
    pub fn supported() -> impl Iterator<Item = Self> {
        ADAPTERS
            .iter()
            .filter_map(|row| row.session)
            .chain(std::iter::once(Self::Cursor))
    }

    pub fn from_kind(kind: &str) -> Option<Self> {
        // Cursor is retired from active support; its existing history remains readable.
        if kind.trim().eq_ignore_ascii_case("cursor") {
            return Some(Self::Cursor);
        }
        adapter(kind)?.session
    }

    /// The name a wire and a store carry the format by, the same as its
    /// `Serialize` form.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Grok => "grok",
            Self::Pi => "pi",
            Self::Omp => "omp",
            Self::Cursor => "cursor",
            Self::Antigravity => "antigravity",
            Self::Hermes => "hermes",
            Self::OpenCode => "opencode",
            Self::Gjc => "gjc",
        }
    }

    /// The agent kind the engine reports its panes as.
    pub const fn as_str(self) -> &'static str {
        self.adapter().engine_kind
    }

    /// The definition file's `[session]`, which every answer below is read
    /// from (`definition::Session` says what each one means).
    const fn records(self) -> definition::Session {
        self.adapter().definition.session()
    }

    pub const fn reports_turns(self) -> bool {
        self.records().turns
    }
    pub const fn waits_while_working(self) -> bool {
        self.records().waits_while_working
    }
    pub const fn reads_tool_failures(self) -> bool {
        self.records().tool_failures
    }
    /// An agent whose file does not say so waits on the screen's word alone.
    pub const fn reports_wake_devices(self) -> bool {
        self.records().wake_devices
    }
    /// An agent whose file does not say so draws no end of background work,
    /// whatever its records hold.
    pub const fn reports_background_ends(self) -> bool {
        self.records().background_ends
    }
    pub const fn knows_background(self) -> bool {
        self.records().background_known
    }

    /// What Hide copies to carry one of its conversations to another account
    /// (`[session] carries`); none for an agent whose conversations stay.
    pub const fn carries(self) -> Option<definition::Carries> {
        self.records().carries
    }
    pub const fn reports_session_path(self) -> bool {
        self.records().reports_path
    }
    pub const fn is_jsonl(self) -> bool {
        self.records().jsonl
    }
    /// The records are read on in order from where a reader stopped: JSON
    /// lines from an offset, Hermes's and OpenCode's rows from a row. Cursor's graph keeps no
    /// such order.
    pub const fn reads_on(self) -> bool {
        !matches!(self, Self::Cursor)
    }
    pub const fn requires_native_file_proof(self) -> bool {
        self.records().native_proof
    }
    /// A lifecycle effect asks for the same proof as a read of the file.
    pub const fn requires_native_proof(self) -> bool {
        self.requires_native_file_proof()
    }
    pub const fn proof_reference_kind(self) -> &'static str {
        self.records().proof_reference.kind()
    }
    pub const fn has_goal_command(self) -> bool {
        self.records().goal_command
    }
    /// Whether the agent's records write one model call several times as it
    /// grows, so a later record of a call replaces what was counted for it.
    pub const fn repeats_calls(self) -> bool {
        match self.adapter().usage.tokens {
            usage::Support::Supported(source) => source.repeats_calls(),
            usage::Support::Unsupported(_) => false,
        }
    }
    /// Whether Hide counts the agent's tokens from its records.
    pub const fn counts_usage(self) -> bool {
        self.adapter().usage.tokens.is_some()
    }
}

/// How Hide starts an agent, puts it to sleep, wakes it and forks it: its
/// definition file's `[launch]`, `efforts` and `[resume]`
/// (`definition::LaunchFile` says what each field means). This is the one rule
/// every start and restart follows (the start surfaces, `hide agent spawn`,
/// and a wake, fork or reopen of any of them), so a model or effort an agent
/// does not declare is refused wherever it is asked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Launch {
    pub model: &'static [&'static str],
    pub effort: &'static [&'static str],
    pub efforts: &'static [&'static str],
    pub full_access: FullAccess,
    pub prompt: &'static [&'static str],
    pub prompt_file: Option<&'static str>,
    /// A prompt that begins with this character gets a space before it.
    pub prompt_spaced: Option<char>,
    pub resume: &'static [&'static str; 2],
    pub fork: &'static [&'static str],
    /// The commands typed into the fork's pane, for an agent that forks by no
    /// option: the last makes the fork, and one before it takes the
    /// conversation, which `fork` did not open.
    pub fork_typed: &'static [&'static str],
    /// `None` for an agent whose pane a sleep closes.
    pub quit: Option<Quit>,
    pub sleeps_without_session: bool,
    pub resume_reports_session: bool,
    pub brief_after_session: bool,
    pub turn_takes_brief: bool,
    pub prompt_hook_records: bool,
    pub one_paste: Systems,
}

/// The key that makes an idle agent quit, and what it shows while it waits
/// for that key a second time (`[launch] quit`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Quit {
    pub key: &'static str,
    pub again: &'static str,
}

impl Launch {
    /// How the first interactive prompt is given at the start, `{}` replaced
    /// by the prompt, which the native CLI holds through its own start
    /// screens.
    pub fn prompt_form(&self) -> Vec<String> {
        self.prompt_arguments("{}")
    }

    /// The words a start adds to carry `prompt`, in [`Self::prompt_form`]:
    /// the option and the prompt, one word for an option that ends with `=`.
    /// The prompt ends the last of them.
    pub fn prompt_arguments(&self, prompt: &str) -> Vec<String> {
        let spaced = self
            .prompt_spaced
            .is_some_and(|first| prompt.starts_with(first))
            .then(|| format!(" {prompt}"));
        let prompt = spaced.as_deref().unwrap_or(prompt);
        match self.prompt[0] {
            option if option.ends_with('=') => vec![format!("{option}{prompt}")],
            option => vec![option.to_owned(), prompt.to_owned()],
        }
    }

    /// Whether native arguments already give the start a prompt: they hold
    /// the end of options, or one of the prompt's own options under any of
    /// its names, alone or joined.
    pub fn carries_prompt(&self, args: &[String]) -> bool {
        args.iter().any(|arg| {
            arg == "--"
                || self.prompt.iter().any(|option| {
                    arg.strip_prefix(option).is_some_and(|rest| {
                        rest.is_empty() || rest.starts_with('=') || option.ends_with('=')
                    })
                })
        })
    }

    pub const fn closes_pane_when_sleeping(&self) -> bool {
        self.quit.is_none()
    }

    /// The native selector a resume's words start with.
    pub const fn resume_flag(&self) -> &'static str {
        self.resume[0]
    }

    /// The word of `args` that gives the start its prompt in the form Hide
    /// writes, one word with its option.
    pub fn prompt_word(&self, args: &[String]) -> Option<usize> {
        let option = self.prompt[0];
        args.iter()
            .position(|arg| option.ends_with('=') && arg.starts_with(option))
    }

    /// The words that open `session` again.
    pub fn resume_arguments(&self, session: &str) -> Vec<String> {
        with_session(self.resume, session)
    }

    /// The words that open `session` as a new conversation; none for a CLI
    /// whose start says it by a variable ([`Self::start_variables`]).
    pub fn fork_arguments(&self, session: &str) -> Vec<String> {
        if start_variable(self.fork).is_some() {
            return Vec::new();
        }
        with_session(self.fork, session)
    }

    /// The commands then typed to make the fork of `session`.
    pub fn fork_commands(&self, session: &str) -> Vec<String> {
        with_session(self.fork_typed, session)
    }
}

fn with_session(words: &[&str], session: &str) -> Vec<String> {
    words
        .iter()
        .map(|word| word.replace("{session}", session))
        .collect()
}

/// How a CLI is started without asking before each tool call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FullAccess {
    /// The options that turn its questions off, each as its words with the
    /// option's name first: the words its `--help` names for that (Codex's
    /// two `-c` overrides are one option), then any option the CLI needs so
    /// that it does not stop to confirm them.
    Options(&'static [&'static [&'static str]]),
    /// The CLI asks no permission question, so there is nothing to turn off.
    NotAsked,
}

impl FullAccess {
    /// Each option a full-access start adds, as its words; none for `NotAsked`.
    pub const fn options(self) -> &'static [&'static [&'static str]] {
        match self {
            Self::Options(options) => options,
            Self::NotAsked => &[],
        }
    }

    /// The words a full-access start adds, in order.
    pub fn arguments(self) -> Vec<&'static str> {
        self.options()
            .iter()
            .flat_map(|option| option.iter().copied())
            .collect()
    }

    /// Each option's name, which the CLI's `--help` lists.
    pub fn names(self) -> Vec<&'static str> {
        self.options()
            .iter()
            .filter_map(|option| option.first().copied())
            .collect()
    }
}

/// The one check of a model name, wherever a start or a restart takes one.
/// It reaches the agent's command line as one argument: the engine
/// types each argument into the pane's shell in single quotes, so a glob or
/// a parameter in it stays literal (`opus[1m]` and `$HOME` reached the agent
/// unchanged through zsh, measured on Herdr 0.9.5, 2026-10-18), and the name
/// is held to the characters model ids use so it can never read as an option
/// or carry a space or a control character. `None` is a name it takes.
pub fn model_refusal(model: &str) -> Option<ModelRefusal> {
    // A leading dash would read as an option to the agent's CLI.
    let taken = !model.is_empty()
        && !model.starts_with('-')
        && model
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._:/@[]".contains(&byte));
    if !taken {
        return Some(ModelRefusal::Characters);
    }
    (model.len() > MODEL_NAME_LIMIT).then_some(ModelRefusal::Length)
}

/// The longest model name a start takes.
const MODEL_NAME_LIMIT: usize = 80;

/// What of a model name a start does not take.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelRefusal {
    /// A space or a sign no model id has, or a dash in front.
    Characters,
    Length,
}

impl std::fmt::Display for ModelRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Characters => formatter.write_str(
                "a model name holds letters, digits and -._:/@[] alone and does not begin with -",
            ),
            Self::Length => write!(
                formatter,
                "a model name is at most {MODEL_NAME_LIMIT} characters"
            ),
        }
    }
}

/// The model and reasoning effort an agent was started with; both empty is
/// the CLI's own default. Hide keeps it with the pane it started the agent in
/// and with every record a restart is made from, so a wake, a fork or a
/// reopen starts the agent with the same choice: a CLI resuming a session
/// does not bring them back by itself (Claude Code 2.1.302 resumes and forks
/// with its configured effort, Codex 0.163.0 forks with its configured model
/// and effort; measured 2026-10-18).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LaunchChoice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

impl LaunchChoice {
    pub fn is_default(&self) -> bool {
        self.model.is_none() && self.effort.is_none()
    }
}

/// The variable a start hands a value over by, for an agent whose CLI has no
/// option for it (`[launch] model = ["NAME={}"]`, `fork = ["NAME={session}"]`).
fn start_variable(words: &'static [&'static str]) -> Option<&'static str> {
    words
        .first()
        .filter(|word| !word.starts_with('-'))
        .and_then(|word| word.split_once('='))
        .map(|(name, _)| name)
}

/// The words of `choice`'s option with `value` in them; none for one handed
/// over by a variable.
fn option_words(words: &'static [&'static str], value: &str) -> Vec<String> {
    if start_variable(words).is_some() {
        return Vec::new();
    }
    words.iter().map(|part| part.replace("{}", value)).collect()
}

impl Launch {
    /// What a start hands over as variables of the agent's process alone, for
    /// a CLI with no option for it: Hide's script in the agent reads them.
    /// That is the conversation `fork` opens as a new one, which keeps the
    /// model it has, as one that is opened again does, or for a new
    /// conversation the `choice`, one [`Self::choice_arguments`] took. `args`
    /// are the start's own.
    pub fn start_variables(
        &self,
        choice: &LaunchChoice,
        fork: Option<&str>,
        args: &[String],
    ) -> Vec<(String, String)> {
        if let Some(session) = fork {
            return start_variable(self.fork)
                .map(|name| (name.to_owned(), session.to_owned()))
                .into_iter()
                .collect();
        }
        if args.iter().any(|arg| arg == self.resume_flag()) {
            return Vec::new();
        }
        [(self.model, &choice.model), (self.effort, &choice.effort)]
            .into_iter()
            .filter_map(|(words, value)| Some((start_variable(words)?.to_owned(), value.clone()?)))
            .collect()
    }

    /// The arguments a start or a restart adds for `choice`, in the form the
    /// agent declares; refused with the reason for a model or an effort it
    /// does not take.
    pub fn choice_arguments(&self, choice: &LaunchChoice) -> Result<Vec<String>, String> {
        self.arguments(choice.model.as_deref(), choice.effort.as_deref())
    }

    /// The launch arguments for a model and an effort, refused with the
    /// reason when either is not something this CLI declares.
    pub fn arguments(
        &self,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let mut arguments = Vec::new();
        if let Some(model) = model {
            if self.model.is_empty() {
                return Err("this agent takes no model at launch".to_owned());
            }
            if let Some(refusal) = model_refusal(model) {
                return Err(format!("model `{model}` is refused: {refusal}"));
            }
            arguments.extend(option_words(self.model, model));
        }
        if let Some(effort) = effort {
            if self.efforts.is_empty() {
                return Err("this agent takes no effort at launch".to_owned());
            }
            if !self.efforts.contains(&effort) {
                return Err(format!(
                    "effort `{effort}` is not one of {}",
                    self.efforts.join(", ")
                ));
            }
            arguments.extend(option_words(self.effort, effort));
        }
        Ok(arguments)
    }
}

/// The agent's own search over its conversation (`[find]`;
/// `definition::FindFile` says what each field means).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Find {
    pub open: &'static [&'static str],
    pub already_open: Option<AlreadyOpen>,
}

/// The view of [`Find`] that its opening keys would close again.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AlreadyOpen {
    pub footer: &'static str,
    pub keys: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SkillLocation {
    Shared,
    Claude,
    /// The agent's own global skill folder, which it alone reads: agy's model
    /// gets neither `~/.agents/skills` nor `~/.claude/skills`, and of agy's
    /// own folders only `~/.gemini/config/skills` (agy 1.4.0, measured: its
    /// documented `~/.gemini/antigravity-cli/skills` is listed by `/skills`
    /// but not given to the model).
    Antigravity,
    /// `skills` in Hermes's own folder: Hermes 1.1.1 reads no shared folder
    /// unless its settings name one.
    Hermes,
    /// `skills` in Gajae-Code's own agent folder: gjc 0.24.1 lists the skills
    /// of `~/.claude` and `~/.codex` for import and gives its model none of
    /// them, and reads no `~/.agents/skills`.
    Gjc,
}

/// The agent as a Hide AI provider (`hide-ai`, registry). Every provider's
/// call is proven read-only (`docs/AI_PROVIDERS.md`, D-15): an agent without
/// that proof is not a provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AiProvider {
    /// The provider id Hide AI's settings persist, kept apart from the
    /// adapter id because files an earlier Hide wrote carry it (`claude`).
    pub id: &'static str,
}

/// How a letter's bell rings for an agent: the doorbell types one line into
/// its empty prompt, and its prompt hook hands the turn that line opens the
/// letters (`docs/delivery.md`, The bell line). An agent whose [`Self`] is
/// declared is rung, and one with none takes its letters on its next prompt.
/// What else a bell asks of an agent is not declared but held by a test that
/// runs every rung agent's own hook (`hide-agent-hooks/tests/it/turn_letters.rs`)
/// and by the adapter contract's (`tests/it/contract.rs`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Bell {
    /// Something can cover the agent's empty prompt and take its keys while
    /// the prompt stays on show, so no read of the screen can tell: a panel
    /// an extension draws over Pi's screen. Such an agent is rung only in a
    /// pane whose own hook said it tells when that happens
    /// (`HookStatusReport::tells_cover`); in any other its letters ride the
    /// next prompt, as those of an agent with no bell.
    pub covered_unseen: bool,
    /// The line ends with `hide inbox`, for an agent whose bell turn can
    /// arrive with neither the letter nor Hide's guidance.
    pub names_inbox: bool,
    /// The agent's transcript repeats the glyph its composer begins with
    /// (`composer.marker`) before the line, as Claude Code's `❯ 🦉 …`; Pi and
    /// omp draw the owl first.
    pub echoes_glyph: bool,
    /// What ends the line in that transcript, so the web shell dims it and
    /// nothing after it: the words wrap onto rows indented as far as the owl,
    /// and these are what a row of the agent's own output may begin with at
    /// that indent, Claude Code's `⏺` and `⎿`, Codex's `•` and `└`, Grok's `◆`.
    /// The agent's prompt glyphs are chrome too and are not repeated here.
    pub chrome: &'static [char],
}

/// A submission hook may observe a prompt even when its output is discarded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PromptHook {
    pub dialect: HookDialect,
    pub context: bool,
}

/// The oldest version of an agent's CLI that Hide's integration (its hook,
/// plugin or extension) was proven on, and where that proof is recorded. It is
/// one version per agent, the oldest proven on every system Hide runs on
/// (macOS, Linux and Windows), never the oldest proven on any one of them, and
/// never a minimum per system. Proven means run: a reading of the agent's
/// source is not a run and sets no minimum. The kit puts the integration in place only for
/// a CLI that answers this version or a newer one (docs/agent-hooks.md, The
/// oldest version of each agent).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MinimumVersion {
    /// `x.y.z`, compared part by part with what the CLI's `--version` answers.
    pub version: &'static str,
    /// Repository-relative guide section or captured fixture holding the proof.
    pub evidence: &'static str,
}

/// One way the vendor's documentation installs the agent's CLI, how Hide
/// tells a copy installed that way from where its program is, and the one
/// command that updates that copy (docs/agent-hooks.md, Updating an agent
/// that is too old). A copy no route recognises gets the agent's install
/// page instead of a guessed command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UpdateRoute {
    pub method: InstallMethod,
    /// The systems the command is documented for.
    pub systems: Systems,
    pub command: &'static str,
    /// The vendor's page the command is from, and, for a package manager's
    /// own upgrade of a package the vendor names, that manager's page too.
    pub source: &'static str,
}

/// How a copy of a CLI got onto the machine, as its program's path shows it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstallMethod {
    /// npm's global folder, holding this package: nvm's, fnm's and
    /// Homebrew's Node, any npm prefix, Volta, and `%AppData%\npm`.
    Npm(&'static str),
    /// bun's global folder, holding this package.
    Bun(&'static str),
    /// A Homebrew formula or cask of this name: the program resolves into
    /// `Cellar/<name>` or `Caskroom/<name>`.
    Homebrew(&'static str),
    /// A WinGet package of this id: the program resolves into
    /// `WinGet/Packages/<id>_<source>`.
    WinGet(&'static str),
    /// The vendor's own installer: the program is, or resolves into, one of
    /// these paths under the home folder, written with `/`.
    Installer(&'static [&'static str]),
}

/// One way Hide hands an agent a brief or a letter (`docs/delivery.md`, The
/// input ladder). An agent's ladder ([`AgentAdapter::input`]) names the rungs
/// it has in the order Hide tries them; the last is always [`Self::Typed`],
/// today's typing, so an agent without a channel of its own keeps today's
/// behavior. The Hide extension kind (a script of Hide's in the agent's own
/// extension folder that takes input, measured for Pi and omp) is not
/// declared until an agent uses it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputRung {
    /// The agent's own way in.
    AgentApi(AgentApi),
    /// Typed into the agent's screen through the engine's `agent.prompt`; the
    /// agent's own record (its prompt hook or session file) confirms it.
    Typed,
}

/// The agent's own ways in that Hide uses, each measured on the real CLI
/// (`docs/delivery.md`, The input ladder).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgentApi {
    /// A spawn's brief as the start's prompt argument
    /// ([`Launch::prompt_form`]), which the CLI holds through its own
    /// start screens and submits after them: Codex 0.166.0 through "Hooks
    /// need review", Claude Code 2.1.316 through its folder trust question
    /// (measured 2026-11-01), Grok 1.0.70 through its folder trust question
    /// and omp 18.7.0 through its first-run setup and update notice
    /// (measured 2026-11-02); Claude Code 2.1.332 and Codex 0.172.0 still hold it through their
    /// folder trust question (measured 2026-11-29). A CLI that runs it
    /// behind a start screen holds nothing, and its first input is typed
    /// once that screen is answered: agy 1.5.19 runs `-i` behind its folder
    /// trust question, so its conversation keeps no folder (measured
    /// 2026-11-29). Pi 1.0.4 holds it too, but reads a prompt that starts
    /// with `@` as a file to attach and exits when there is none, so it does
    /// not declare it. Only a fresh start's first input takes it.
    LaunchPrompt,
}

impl InputRung {
    /// The rung's name in the journey contract and a log line.
    pub const fn name(self) -> &'static str {
        match self {
            Self::AgentApi(AgentApi::LaunchPrompt) => "launch_prompt",
            Self::Typed => "typed",
        }
    }
}

/// The ladder of an agent with no way in of its own.
pub const TYPED_ONLY: &[InputRung] = &[InputRung::Typed];

impl AgentAdapter {
    /// Whether a fresh start of the agent carries its brief as the start's
    /// prompt argument ([`AgentApi::LaunchPrompt`]).
    pub fn launch_prompt(&self) -> bool {
        self.input
            .contains(&InputRung::AgentApi(AgentApi::LaunchPrompt))
    }
}

/// Independent gates; adding prompt intake never grants bell or shell denial.
#[derive(Clone, Copy, Debug)]
pub struct AgentAdapter {
    pub key: AgentId,
    /// The agent's identity is its built-in definition file's
    /// (`agents/<id>.toml`, [`definition::Builtin`]): `id`, `label` (the
    /// file's `name`), `aliases` and `executables` are that file's values,
    /// never written here, and so are its account's folders (`[account]`,
    /// read through [`resolve`]).
    pub id: &'static str,
    /// That file's constants, for the facts read from it by their own names.
    pub definition: &'static definition::Builtin,
    pub label: &'static str,
    pub picker_label: &'static str,
    pub sidebar_label: Option<&'static str>,
    pub aliases: &'static [&'static str],
    pub executables: &'static [&'static str],
    /// Every supported agent declares one; only an agent outside
    /// [`ADAPTERS`], for which Hide installs nothing, has none.
    pub minimum: Option<MinimumVersion>,
    pub skill_location: SkillLocation,
    /// Other skill folders the agent reads besides its own, as measured in
    /// an isolated HOME (docs/agent-hooks.md, What the kit puts down): Grok
    /// and omp also read `~/.claude/skills`, so a skill there reaches them
    /// too (PRD skill-mcp-manager, the Claude cell's note).
    pub skill_also_reads: &'static [SkillLocation],
    pub hook: HookInstall,
    pub guidance: Capability<ContextRoute>,
    /// The agent kind the engine reports the agent's panes as.
    pub engine_kind: &'static str,
    /// How Hide AI runs the agent for background features, or why it does
    /// not: `hide-ai`'s registry lists exactly the agents that declare one.
    pub ai: Capability<AiProvider>,
    pub default_on: bool,
    pub prompt_hook: Option<PromptHook>,
    /// The dialect in which the agent's `PreToolUse` hook refuses a call:
    /// the guardrails, the plan record, the global-instruction guard and the
    /// opener guard answer in it; `None` for an agent whose hook refuses
    /// nothing.
    pub guard: Option<HookDialect>,
    pub subagent_counts: Option<HookDialect>,
    /// Automatic model-context injection, not the Memory store or extraction.
    pub memory: Capability<ContextRoute>,
    /// The bell a letter rings for the agent at its empty prompt, or none.
    pub bell: Option<Bell>,
    /// Every screen a letter's bell can meet, each with the door the journey
    /// opens it through and what a survey found (`docs/VERIFICATION.md#agent-scenes`).
    /// `bell` is still declared by hand: it follows the findings once the
    /// surveys have closed them ([`scene::SceneDeclaration::bell_from_findings`]).
    pub scenes: scene::SceneDeclaration,
    pub turn_end_letters: Option<HookDialect>,
    /// The dialect whose hook, plugin or extension hands letters over at a
    /// tool event while the agent works (PRD letters-to-busy-agents D-02),
    /// A kind with this path may only be belled at rest.
    pub tool_letters: Option<HookDialect>,
    pub session: Option<SessionFormat>,
    pub conversation: Option<SessionFormat>,
    pub titles: Capability<SessionFormat>,
    pub thread: Capability<ThreadReading>,
    /// Where the agent draws its composer and what an empty one shows, so
    /// a letter held on a possible draft can be released when the screen
    /// says the composer holds nothing (`docs/delivery.md`, Reading the
    /// composer).
    pub composer: Capability<composer::Composer>,
    /// How Hide hands the agent a brief or a letter, rung by rung
    /// ([`InputRung`]); every agent declares one, ending with `Typed`.
    pub input: &'static [InputRung],
    /// How Hide starts the agent and, with it, puts it to sleep, wakes it and
    /// forks it (`[launch]`): an agent Hide starts does all four, and one
    /// outside [`ADAPTERS`] none.
    pub start: Option<Launch>,
    /// Safety declaration for keyless journeys only; never changes a real login HOME.
    pub fake_home: journey::FakeHome,
    pub usage: usage::UsageDeclaration,
    pub doc_url: &'static str,
    pub install_url: &'static str,
    /// Each documented way of installing the CLI that Hide can tell from
    /// the program's path, with its update command; empty for an agent
    /// outside [`ADAPTERS`].
    pub updates: &'static [UpdateRoute],
    pub logo_id: &'static str,
}

impl AgentAdapter {
    /// The agent's `[account]`, from its built-in definition, read without
    /// its screen rules ([`definition::builtin_account`]).
    pub fn account_rule(&self) -> Option<&'static definition::AccountRule> {
        definition::builtin_account(self.id)
    }

    /// Whether a profile of the agent can hold an account of its own: the
    /// definition tells its accounts apart by a folder or a name.
    pub fn keeps_profile_accounts(&self) -> bool {
        self.account_rule()
            .is_some_and(|rule| rule.by != definition::By::None)
    }

    /// The shape of the agent's MCP file ([`AccountPath::Mcp`]), `None`
    /// for an agent Hide writes no MCP server for.
    pub fn mcp_format(&self) -> Option<McpFormat> {
        self.account_rule()?.mcp_format
    }

    /// Where `path` is below the home for the default profile, as `~/…`:
    /// how an agent's own documents name the place (`~/.codex/AGENTS.md`).
    pub fn spelled_below_home(&self, path: AccountPath) -> Option<String> {
        default_folder(self.account_rule()?, path, Os::current())
            .map(|parts| format!("~/{}", parts.join("/")))
    }

    /// [`resolve`] for this agent's built-in definition.
    pub fn resolve(&self, profile: &Profile, node: &NodeEnv) -> Result<Account, Refusal> {
        resolve_rule(self.id, self.account_rule(), profile, node)
    }

    /// The account the agent's built-in default profile runs in under `home`
    /// for a node that honours none of the agent's variables: the places Hide
    /// installs into, and those it reads at their default place.
    pub fn account_in(&self, home: &std::path::Path) -> Account {
        self.resolve(
            &Profile::builtin_default(self.id),
            &NodeEnv::new(Some(home.to_path_buf())),
        )
        .expect("a default profile under a known home names no variable to refuse")
    }

    /// [`Self::account_in`]'s place for `path`, which the agent declares.
    pub fn place_in(&self, home: &std::path::Path, path: AccountPath) -> std::path::PathBuf {
        self.account_in(home)
            .path(path)
            .unwrap_or_else(|| panic!("{} declares no {path:?} place", self.id))
            .to_path_buf()
    }
}

/// The adapter whose hooks, session reader and behavior an agent of `kind`
/// runs on: a copy's (`based_on`) is its base's ([`runtime_kind`]). What
/// names an agent asks [`builtin_adapter`] instead, and what starts one
/// [`start_adapter`].
pub fn adapter(value: &str) -> Option<&'static AgentAdapter> {
    builtin_adapter(runtime_kind(value))
}

/// The built-in agent `value` names itself, never a copy's base: what names
/// or keys the agent asks this; what starts it asks [`start_adapter`]. Kind spellings,
/// canonical ids and case variants share this one boundary.
pub fn builtin_adapter(value: &str) -> Option<&'static AgentAdapter> {
    let value = value.trim();
    ADAPTERS.iter().find(|row| {
        row.id.eq_ignore_ascii_case(value)
            || row
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(value))
    })
}

/// The format of the folder trust file `kind`'s built-in definition
/// declares (`[account.paths] folder_trust_format`), the one place that says
/// whether the agent asks before it works in a folder it has not been told to
/// trust and where it keeps that trust; `None` for a kind whose definition
/// declares no such file (docs/agent-hooks.md, Folder trust for the folders
/// Hide starts agents in).
pub fn folder_trust_format(kind: &str) -> Option<TrustFormat> {
    definition::find(definition::builtins(), kind)?
        .account
        .as_ref()?
        .folder_trust_format
}

/// Known identities use the kind's spelling; an unknown captured kind stays
/// byte-for-byte intact, without granting it any adapter capability.
pub fn canonical_kind(value: &str) -> &str {
    builtin_adapter(value).map_or(value, |row| row.engine_kind)
}

/// The kind a start of the agent `value` names, in any of its spellings: a
/// built-in agent's engine kind, or the id of a copy Hide starts
/// ([`started_copy`]); `None` for an agent Hide does not start.
pub fn start_kind(value: &str) -> Option<String> {
    match builtin_adapter(value) {
        Some(row) => row.start.map(|_| row.engine_kind.to_owned()),
        None => started_copy(value).map(|(id, _)| id),
    }
}

const fn start_count() -> usize {
    let mut count = 0;
    let mut index = 0;
    while index < ADAPTERS.len() {
        if ADAPTERS[index].start.is_some() {
            count += 1;
        }
        index += 1;
    }
    count
}

const fn start_kinds() -> [&'static str; start_count()] {
    let mut result = [""; start_count()];
    let mut source = 0;
    let mut destination = 0;
    while source < ADAPTERS.len() {
        if ADAPTERS[source].start.is_some() {
            result[destination] = ADAPTERS[source].engine_kind;
            destination += 1;
        }
        source += 1;
    }
    result
}

pub const START_KINDS: [&str; start_count()] = start_kinds();

#[derive(
    Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "KitFeatureId")]
pub enum Feature {
    Skill,
    Guidance,
    Letters,
    Bell,
    Memory,
    Sleep,
    Fork,
    Start,
    Titles,
}

impl Feature {
    pub const ALL: [Self; 9] = [
        Self::Skill,
        Self::Guidance,
        Self::Letters,
        Self::Bell,
        Self::Memory,
        Self::Sleep,
        Self::Fork,
        Self::Start,
        Self::Titles,
    ];
}

impl AgentAdapter {
    /// The reasoning efforts the agent takes: the one menu a start, a
    /// restart and Hide AI offer ([`Launch::efforts`]); empty for an agent
    /// Hide does not start.
    pub const fn efforts(&self) -> &'static [&'static str] {
        match self.start {
            Some(launch) => launch.efforts,
            None => &[],
        }
    }

    pub const fn supports(&self, feature: Feature) -> bool {
        match feature {
            Feature::Skill => true,
            Feature::Guidance => self.guidance.is_some(),
            Feature::Letters => matches!(self.prompt_hook, Some(PromptHook { context: true, .. })),
            Feature::Bell => self.bell.is_some(),
            Feature::Memory => self.memory.is_some(),
            Feature::Sleep | Feature::Fork | Feature::Start => self.start.is_some(),
            // A label reader alone is not the session features offered by
            // Settings: titles count once the conversation is read.
            Feature::Titles => self.conversation.is_some(),
        }
    }

    pub const fn basic(&self) -> bool {
        !matches!(self.prompt_hook, Some(PromptHook { context: true, .. })) || self.guard.is_none()
    }
}
