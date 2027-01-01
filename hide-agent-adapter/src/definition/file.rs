//! An agent definition file as written (schema 1): the fields every file
//! may carry and the checks each field passes. The build script reads the
//! built-in files through [`read`] too (`build.rs`), so a built-in file that
//! fails a check here fails the build, and the operator's files are held to
//! the same checks at run time (`super::read_file`). Only the screen rules
//! are compiled outside, by the reader that links `hide_screen_rules`.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The schema this build reads.
pub const SCHEMA: u32 = 1;
/// The most words a line typed into a pane's shell holds, its program
/// included, and the most bytes its words hold: the resume command
/// limits of the resume command check, which the engine's start line
/// keeps. A definition's words are checked against them here and the line a
/// start or resume types against them in the core's own engine (`engine/own/shell_line.rs`, `check_resume`).
pub const LINE_WORDS: usize = 64;
pub const LINE_BYTES: usize = 8 * 1024;
/// The most words a start or a resume adds after the program's name.
const MAX_WORDS: usize = LINE_WORDS - 1;
const SESSION: &str = "{session}";
/// Where the value of a `[launch]` option goes.
const VALUE: &str = "{}";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    pub schema: u32,
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    /// A built-in agent's id this file copies; user files only.
    #[serde(default)]
    pub based_on: Option<String>,
    #[serde(default)]
    pub executables: Option<Vec<String>>,
    #[serde(default)]
    pub packages: Option<Vec<String>>,
    #[serde(default)]
    pub aliases: Option<Vec<String>>,
    /// The agent's own folder for hooks and sessions, under the account's
    /// home: `~/` and the folders below it.
    #[serde(default)]
    pub home: Option<String>,
    #[serde(default)]
    pub hooks: Option<Hooks>,
    /// The reasoning efforts the agent takes, in its own order: the one list
    /// its start (`[launch] effort`) and a running session (`[switch]
    /// effort`) offer. The built-in files' alone, like the six below.
    #[serde(default)]
    pub efforts: Option<Vec<String>>,
    /// Its records write the effort, one of `efforts`, at the end of the
    /// model's name after a dash (`gemini-4-neon-high`).
    #[serde(default)]
    pub effort_in_model: bool,
    /// For an agent that titles no session itself: the command whose name for
    /// the session its records keep, whoever gave it, so that name reads as
    /// the agent's title and never as one the operator chose.
    #[serde(default)]
    pub title_command: Option<String>,
    /// The provider the public price table lists the agent's models under,
    /// for an agent whose records hold no cost of their own.
    #[serde(default)]
    pub price_provider: Option<String>,
    /// How Hide starts, forks, quits and first types to the agent
    /// ([`LaunchFile`]).
    #[serde(default)]
    pub launch: Option<LaunchFile>,
    /// The agent's own search over its conversation ([`FindFile`]).
    #[serde(default)]
    pub find: Option<FindFile>,
    /// What typed text needs around it ([`Input`]).
    #[serde(default)]
    pub input: Option<Input>,
    #[serde(default)]
    pub start: Option<Start>,
    #[serde(default)]
    pub resume: Option<Resume>,
    /// How the agent's own program speaks ACP ([`Acp`]), which makes it one
    /// of Hide Bot's agents.
    #[serde(default)]
    pub acp: Option<Acp>,
    /// Where the agent keeps an account's folders and which variables move
    /// them ([`AccountRule`]).
    #[serde(default)]
    pub account: Option<AccountFile>,
    /// The screen rules, read by `hide_screen_rules`; kept as a table here
    /// so the build script needs no rule grammar.
    #[serde(default)]
    pub screen: Option<toml::Table>,
    /// The keys that answer the agent's own question and approval screens
    /// ([`Answer`]); the built-in files' alone.
    #[serde(default)]
    pub answer: Option<Answer>,
    /// What Desk keeps out of the agent's own commands ([`Desk`]); the
    /// built-in files' alone.
    #[serde(default)]
    pub desk: Option<Desk>,
    /// How a running session changes its model and its effort ([`Switch`]);
    /// the built-in files' alone.
    #[serde(default)]
    pub switch: Option<Switch>,
    /// The keys that interrupt the agent's turn ([`Interrupt`]); the
    /// built-in files' alone.
    #[serde(default)]
    pub interrupt: Option<Interrupt>,
    /// What the agent's session file proves ([`Session`]); the built-in
    /// files' alone.
    #[serde(default)]
    pub session: Option<Session>,
    /// That one background process runs the agent's conversations
    /// ([`Shared`]); the built-in files' alone.
    #[serde(default)]
    pub shared: Option<SharedFile>,
    /// How the operator signs the agent in ([`SignIn`]); the built-in files'
    /// alone.
    #[serde(default)]
    pub sign_in: Option<SignIn>,
    /// The agent's picture, a PNG or JPEG file named relative to the
    /// definition's folder; the operator's files alone, since a built-in
    /// agent's mark ships with Hide. Read by the folder's reader, which
    /// falls back to the neutral mark when it cannot use it.
    #[serde(default)]
    pub logo: Option<String>,
}

/// How the operator signs the agent in (`[sign_in]`): the line run in a
/// terminal, the agent's own sign-in as it ships, which Desk shows when an
/// agent needs one and a settings copy lists for an agent signed out.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SignIn {
    pub run: String,
    /// Whether the first run waits for Hide's read of the sign-in and shows
    /// it; for an agent it does not, the first run only says that it is
    /// installed.
    pub checked: bool,
}

/// The longest `[sign_in] run` line.
pub const MAX_SIGN_IN_CHARS: usize = 128;

fn check_sign_in(name: &str, sign_in: &SignIn) -> Result<(), String> {
    let run = &sign_in.run;
    if run.trim().is_empty()
        || run.trim() != run
        || run.chars().count() > MAX_SIGN_IN_CHARS
        || run.chars().any(char::is_control)
    {
        return Err(format!(
            "{name}: sign_in.run is 1 to {MAX_SIGN_IN_CHARS} printable characters with no space around them"
        ));
    }
    Ok(())
}

/// How Hide starts, forks, quits and first types to an agent (`[launch]`): an
/// agent whose file has this table is one Hide starts, puts to sleep, wakes
/// and forks. In the words of a start `{}` stands for the value, in a fork's
/// `{session}` for the conversation. Every field is
/// written out, so a new agent's file answers each question.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LaunchFile {
    /// How the CLI takes a model: its option's words, or one word `NAME={}`,
    /// a variable of that one start, for a CLI with no such option whose model
    /// Hide's own script in it chooses (`hide_agent_adapter::Launch::start_variables`).
    pub model: Vec<String>,
    /// How the CLI takes one of the file's `efforts`, in either form of
    /// `model`; empty for a CLI Hide starts with its own default only.
    pub effort: Vec<String>,
    /// The options that start the agent without asking before each tool call,
    /// each as its words with the option's name first: the words its `--help`
    /// names for that, then any option the CLI needs so that it does not stop
    /// to confirm them. `false` for a CLI that asks no permission question.
    pub full_access: OrFalse<Vec<Vec<String>>>,
    /// The option that gives a start its first interactive prompt, every
    /// spelling the CLI takes, the one Hide types first; the prompt is the one
    /// word after it, or the rest of the same word after an option that ends
    /// with `=`, so a prompt that starts with `-` is never an option.
    pub prompt: Vec<String>,
    /// The variable that names the file of a start's first prompt instead, in
    /// a start that hands `model` or `effort` over as variables: Hide's script
    /// that makes such a conversation sends its prompt too, and a CLI that had
    /// it on its command line as well would send it again.
    #[serde(default)]
    pub prompt_file: Option<String>,
    /// The words that open a conversation as a new one; for a CLI that has
    /// none, the words of the file's resume, or no word where one of
    /// `fork_typed` takes the conversation; or one variable,
    /// `HIDE_<NAME>={session}`, for a CLI whose start Hide's script in it
    /// opens on the copy.
    pub fork: Vec<String>,
    /// The CLI's own commands that make the fork, for a CLI with no option
    /// for one: Hide types them in this order, each once the agent rests
    /// (`hide-core/src/fork/typed.rs`). The last makes the new conversation;
    /// one before it takes the source conversation, `{session}`, in a pane
    /// opened with none, for a CLI that opens one conversation in one place.
    #[serde(default)]
    pub fork_typed: Vec<String>,
    /// The key that makes the idle agent quit on its own, as the operator
    /// quits it, or `false` for an agent that is put to sleep by closing its
    /// pane. A sleep in the agent's pane presses it first, so the agent puts
    /// back the terminal modes it set (bracketed paste, its keyboard protocol,
    /// the alternate screen, mouse reports) before the shell takes the
    /// terminal again, and ends it only when it does not quit. No signal does
    /// that: Codex CLI 0.165.0 ended by SIGHUP, SIGINT or SIGTERM leaves every
    /// mode on (measured 2026-10-29), and a Windows prompt reads a bracketed
    /// paste left on as keys. Ctrl+D is never the key, because a shell that
    /// already holds the terminal ends on it.
    pub quit: OrFalse<QuitFile>,
    /// An agent that has reported no conversation yet can still sleep, waking
    /// as a new one in the same pane.
    pub sleeps_without_session: bool,
    /// The agent, resumed, tells Hide which session it runs. For one that
    /// does not, whoever started the resume says it.
    pub resume_reports_session: bool,
    /// A typed first prompt waits until the agent reported its session to Hide
    /// (docs/delivery.md, Input an agent did not take).
    pub brief_after_session: bool,
    /// A turn the agent starts after its brief was typed is its record of
    /// taking the brief.
    pub turn_takes_brief: bool,
    /// The agent's own prompt hook carries the prompt it took, so its digest
    /// is the agent's record of typed input; any other agent records it as the
    /// person's message in its session file.
    pub prompt_hook_records: bool,
    /// The systems on which the agent takes a multi-line paste as one paste,
    /// never sending it partway: what the agent journey's `composer` cell
    /// measured.
    pub one_paste: Systems,
}

/// A value, or `false` for an agent that has none.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(untagged)]
pub enum OrFalse<T> {
    Off(bool),
    Value(T),
}

impl<T> OrFalse<T> {
    fn value(&self) -> Option<&T> {
        match self {
            Self::Off(_) => None,
            Self::Value(value) => Some(value),
        }
    }

    pub fn into_value(self) -> Option<T> {
        match self {
            Self::Off(_) => None,
            Self::Value(value) => Some(value),
        }
    }
}

/// `[launch] quit`: the key, spelled as the engine's key input takes it, and
/// what the agent shows while it waits for that key a second time, the only
/// sign that a press did not start its quit. A second press is never sent
/// without it: one that reaches an agent already quitting is left for its
/// shell to read, in the keyboard protocol the agent turned on
/// (with-hide/hide-private#37).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct QuitFile {
    pub key: String,
    pub again: String,
}

/// The keys an agent is quit with.
pub const QUIT_KEY_NAMES: [&str; 1] = ["ctrl+c"];

/// The systems a fact of an agent holds on.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Systems {
    Every,
    #[serde(rename = "macos_and_linux")]
    MacOsAndLinux,
    Windows,
}

impl Systems {
    /// Whether the system this code was built for is one of them.
    pub const fn include_this_one(self) -> bool {
        self.include(cfg!(windows))
    }

    /// Whether a machine that runs Windows, or one that does not, is one.
    pub const fn include(self, windows: bool) -> bool {
        match self {
            Self::Every => true,
            Self::MacOsAndLinux => !windows,
            Self::Windows => windows,
        }
    }
}

/// The agent's own search over its conversation (`[find]`), for one that keeps
/// its conversation inside itself, where the engine holds no history to search
/// (`hide-core/src/agent_find.rs`). The keys are the engine's names, and every
/// one is a mode switch in the agent: none submits, interrupts or edits what
/// the operator typed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FindFile {
    /// The keys that open the search from the agent's prompt.
    pub open: Vec<String>,
    /// Set when the opening keys toggle a view the operator may still be in,
    /// so a second press would close it again.
    #[serde(default)]
    pub already_open: Option<AlreadyOpenFile>,
}

/// The agent's search view as its screen shows it: the agent reports its mode
/// nowhere else, so its own footer is the only witness.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AlreadyOpenFile {
    /// Text only that view draws on screen.
    pub footer: String,
    /// The keys that start a new search from inside that view.
    pub keys: Vec<String>,
}

fn check_find(name: &str, find: &FindFile) -> Result<(), String> {
    let view = find.already_open.as_ref();
    let keys = |keys: &[String]| !keys.is_empty() && keys.iter().all(|key| !key.trim().is_empty());
    if !keys(&find.open)
        || view.is_some_and(|view| view.footer.trim().is_empty() || !keys(&view.keys))
    {
        return Err(format!(
            "{name}: find names the keys that open the search, and for a view already open its footer and keys"
        ));
    }
    Ok(())
}

/// What the text Hide types for an agent needs around it (`[input]`), before
/// the gap and the keys after it; absent for an agent that needs nothing.
/// Only Hide's own text gets either: the operator's keys are never changed.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// A terminal's report that focus came back goes before the text.
    #[serde(default)]
    pub focus_report: bool,
    /// The systems on which an arrow right follows the text, which ends the
    /// burst the agent reads it as.
    #[serde(default)]
    pub arrow_after: Option<Systems>,
}

/// The words of `[launch]` hold to the rules of a definition's own start and
/// resume words, and each names the value it takes exactly where it does.
fn check_launch(name: &str, launch: &LaunchFile, efforts: &[String]) -> Result<(), String> {
    let words = |field: &str, words: &[String], values: usize| -> Result<(), String> {
        check_words(name, &format!("launch.{field}"), words, 0)?;
        let found: usize = words.iter().map(|word| word.matches(VALUE).count()).sum();
        if found != values {
            return Err(format!(
                "{name}: launch.{field} names {VALUE} {found} times, not {values}"
            ));
        }
        Ok(())
    };
    let options = |field: &str, options: &[String]| -> Result<(), String> {
        words(field, options, 0)?;
        match options.iter().find(|option| !option.starts_with('-')) {
            Some(bad) => Err(format!("{name}: launch.{field} {bad:?} is not an option")),
            None => Ok(()),
        }
    };
    words("model", &launch.model, 1)?;
    words(
        "effort",
        &launch.effort,
        usize::from(!launch.effort.is_empty()),
    )?;
    if !launch.effort.is_empty() && efforts.is_empty() {
        return Err(format!("{name}: launch.effort needs efforts"));
    }
    // A variable is all a choice is handed over by: beside an option of the
    // same choice one of the two would go unread.
    for (field, words) in [("model", &launch.model), ("effort", &launch.effort)] {
        let variable = words.iter().any(|word| is_start_variable(word, VALUE));
        let option = words.first().is_some_and(|word| word.starts_with('-'));
        if !words.is_empty() && (variable == option || (variable && words.len() > 1)) {
            return Err(format!(
                "{name}: launch.{field} is an option's words or one variable, NAME={VALUE}"
            ));
        }
    }
    if matches!(launch.full_access, OrFalse::Off(true)) || matches!(launch.quit, OrFalse::Off(true))
    {
        return Err(format!(
            "{name}: launch.full_access and launch.quit are what they say, or false for none"
        ));
    }
    if let Some(access) = launch.full_access.value() {
        if access.is_empty() {
            return Err(format!(
                "{name}: launch.full_access is empty; false says none"
            ));
        }
        for option in access {
            words("full_access", option, 0)?;
            options("full_access", option.get(..1).unwrap_or_default())?;
            if option.is_empty() {
                return Err(format!("{name}: launch.full_access holds an empty option"));
            }
        }
    }
    options("prompt", &launch.prompt)?;
    if launch.prompt.is_empty() {
        return Err(format!("{name}: launch.prompt is empty"));
    }
    if let Some(variable) = &launch.prompt_file
        && (!is_start_variable(&format!("{variable}={VALUE}"), VALUE)
            || !launch
                .model
                .iter()
                .any(|word| is_start_variable(word, VALUE)))
    {
        return Err(format!(
            "{name}: launch.prompt_file is a variable, HIDE_<NAME>, beside a model that is one"
        ));
    }
    let opens = launch.fork_typed.len() > 1;
    check_words(name, "launch.fork", &launch.fork, usize::from(!opens))?;
    if launch
        .fork
        .iter()
        .any(|word| is_start_variable(word, SESSION))
        && (launch.fork.len() > 1 || !launch.fork_typed.is_empty())
    {
        return Err(format!(
            "{name}: launch.fork is words or one variable, NAME={SESSION}, which needs no fork_typed"
        ));
    }
    match launch.fork_typed.as_slice() {
        [] => {}
        [make] => check_command(name, "launch.fork_typed", make)?,
        [open, make] => {
            let taken = open
                .strip_suffix(SESSION)
                .and_then(|open| open.strip_suffix(' '));
            check_command(
                name,
                "launch.fork_typed",
                taken.ok_or_else(|| {
                    format!("{name}: launch.fork_typed {open:?} does not end with {SESSION}")
                })?,
            )?;
            check_command(name, "launch.fork_typed", make)?;
            if !launch.resume_reports_session {
                return Err(format!(
                    "{name}: launch.fork_typed takes a conversation the agent does not report"
                ));
            }
        }
        _ => {
            return Err(format!(
                "{name}: launch.fork_typed holds more than two commands"
            ));
        }
    }
    if let Some(quit) = launch.quit.value()
        && (!QUIT_KEY_NAMES.contains(&quit.key.as_str()) || quit.again.trim().is_empty())
    {
        return Err(format!(
            "{name}: launch.quit names a key of {} and what the agent shows while it waits for it again",
            QUIT_KEY_NAMES.join(", ")
        ));
    }
    Ok(())
}

/// Whether a word of a start hands its `value` over as a variable: `NAME={}`
/// or `NAME={session}`, with a name of `HIDE_`, which no CLI reads for itself.
pub(crate) fn is_start_variable(word: &str, value: &str) -> bool {
    word.strip_suffix(value)
        .and_then(|word| word.strip_suffix('='))
        .and_then(|name| name.strip_prefix("HIDE_"))
        .is_some_and(|rest| {
            !rest.is_empty()
                && rest
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte == b'_')
        })
}

/// A command of the agent's own as it is typed: a slash and one word.
fn check_command(name: &str, field: &str, command: &str) -> Result<(), String> {
    let word = command.strip_prefix('/').unwrap_or_default();
    if word.is_empty() || !is_typable_word(word) || word.contains(char::is_whitespace) {
        return Err(format!("{name}: {field} {command:?} is not one /command"));
    }
    Ok(())
}

/// What the agent's session records say and how they are read (`[session]`).
/// The first six are written out for every agent whose sessions Hide reads;
/// the rest are left out where they are false.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Session {
    /// The records are a file of JSON lines, which a reader follows from
    /// where it stopped.
    pub jsonl: bool,
    /// The records say where each turn starts and ends.
    pub turns: bool,
    /// The records say which tool calls failed (`hide_session::tools`).
    pub tool_failures: bool,
    /// The native reader proves the session's owner and checkout before a
    /// transcript can authorize a read or a lifecycle effect (wake, fork,
    /// resume), and a reported id alone grants none of them.
    pub native_proof: bool,
    /// What the reported reference a native proof takes names.
    pub proof_reference: ProofReference,
    /// Hide's integration reports the session as its session file's path
    /// rather than the id its resume names, so a resume id is not the session
    /// such an agent reports.
    pub reports_path: bool,
    /// The agent's screen keeps reading `working` while it waits for the
    /// operator's plan approval or answer, and the records say what it waits
    /// for as the session is now: such a wait outranks the status.
    #[serde(default)]
    pub waits_while_working: bool,
    /// The agent has a `/goal` command, which its records keep as a message
    /// of the operator's.
    #[serde(default)]
    pub goal_command: bool,
    /// The session records prove which background tasks still run and when
    /// a new process began, so a turn that rests with one running waits on
    /// it (PRD agent-blocked-state B18, D-26). Claude Code's and agy's do;
    /// Codex writes a command only when it ends, so its records never prove
    /// one runs.
    #[serde(default)]
    pub wake_devices: bool,
    /// The session records say where background work the agent started
    /// ended (a command, a subagent, a monitor), so its conversation draws
    /// one line there (`hide_session::thread`, `_meta.hide.background_end`).
    /// An agent whose records prove its devices proves their ends too, so
    /// `wake_devices` needs this.
    #[serde(default)]
    pub background_ends: bool,
    /// The session records say where each piece of work the agent runs in the
    /// background started, and what cannot be followed is counted
    /// (`ThreadPage::may_hide_work`), so records that name none running prove
    /// that nothing runs. Declared only for an agent whose tools were checked
    /// for it; Codex's records hold a command only once it ended.
    #[serde(default)]
    pub background_known: bool,
    /// What a conversation is on disk, when it is files of its own that the
    /// agent's resume finds by id in an account's folder, so Hide can carry
    /// it to another account of the agent (`hide_session::session_carry`).
    /// Left out where it cannot.
    #[serde(default)]
    pub carries: Option<Carries>,
}

/// What Hide copies to carry a conversation to another account
/// (`[session] carries`).
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Carries {
    /// The conversation's file.
    File,
    /// The file, and the folder beside it named as the file is.
    FileAndFolder,
    /// The folder the conversation's file is in, named by its id.
    Folder,
}

/// What a session's reported reference names (`[session] proof_reference`).
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ProofReference {
    /// The session file's path.
    Path,
    /// The conversation's id, whose records the reader finds by it.
    Id,
}

impl ProofReference {
    pub const fn kind(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Id => "id",
        }
    }
}

/// The keys that interrupt a turn the agent is working on (`[interrupt]`),
/// as the operator presses them in its terminal: what a session input's ■
/// types, only while the agent works, so a key that would also answer a
/// question or a permission never reaches one (PRD desk-queue D-08, D-24).
/// An agent that takes a second press to interrupt names the key twice.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Interrupt {
    /// The keys in order, each a name in [`INTERRUPT_KEY_NAMES`].
    pub keys: Vec<String>,
}

/// The most keys an `[interrupt]` table presses.
pub const MAX_INTERRUPT_KEYS: usize = 4;
/// The keys a turn is stopped with: Esc, or Ctrl+C for an agent whose Esc
/// does not stop a turn (Grok's).
pub const INTERRUPT_KEY_NAMES: [&str; 2] = ["esc", "ctrl-c"];

/// An agent whose conversations all run in one background process of its
/// account (`[shared]`), so its hooks and the commands it runs descend from
/// that process and from no pane's shell. What Hide puts inside the agent
/// says, from the program in front of a pane, which conversation the pane
/// shows, and names the conversation it asks for from the shared process
/// (`hide_host::shared_process`, ADR 0009). Which process it is says the file
/// that process keeps, `[account.paths] process`, so an agent names both or
/// neither. An agent that leaves the table
/// out speaks for a pane only from under that pane's shell. `build.rs` writes
/// it out as the constant [`super::Shared`].
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SharedFile {
    /// The Python module the agent's programs run (`python -m <module>`, or
    /// code handed to `-c` that imports it), for an agent whose client and
    /// shared process are a runtime under no name of its `executables`. A
    /// program is taken for the agent's by one or the other, read from the
    /// arguments the system started it with.
    #[serde(default)]
    pub module: Option<String>,
}

fn check_shared(name: &str, shared: &SharedFile) -> Result<(), String> {
    if let Some(module) = &shared.module
        && !module.split('.').all(|part| {
            !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
    {
        return Err(format!("{name}: shared.module is a Python module's name"));
    }
    Ok(())
}

fn check_interrupt(name: &str, interrupt: &Interrupt) -> Result<(), String> {
    if interrupt.keys.is_empty()
        || interrupt.keys.len() > MAX_INTERRUPT_KEYS
        || !interrupt
            .keys
            .iter()
            .all(|key| INTERRUPT_KEY_NAMES.contains(&key.as_str()))
    {
        return Err(format!(
            "{name}: interrupt.keys holds 1 to {MAX_INTERRUPT_KEYS} of {}",
            INTERRUPT_KEY_NAMES.join(", ")
        ));
    }
    Ok(())
}

/// How a running session of the agent changes its model and its reasoning
/// effort (`[switch]`): the line typed into its prompt, as the operator
/// would type it in the terminal, with `{model}` and `{effort}` standing for
/// the values (docs/ARCHITECTURE.md, A session's model and effort). A slot
/// with no line is one the agent changes only through a menu of its own,
/// which Hide does not drive; a session input shows that slot and cannot
/// change it.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    /// The line that changes the model; it names `{model}`.
    #[serde(default)]
    pub model: Option<String>,
    /// The line that changes the effort; it names `{effort}`, and `{model}`
    /// too for an agent whose command takes both (Grok's `/model`).
    #[serde(default)]
    pub effort: Option<String>,
    /// The efforts `effort` takes, in the agent's order: the file's own
    /// `efforts`, empty without an effort line.
    #[serde(skip)]
    pub efforts: Vec<String>,
    /// A model change puts the effort back to the new model's own default
    /// (Codex's `/model`).
    #[serde(default)]
    pub model_resets_effort: bool,
}

/// The most bytes in a `[switch]` line, and the most efforts a file lists.
pub const MAX_SWITCH_LINE_BYTES: usize = 128;
pub const MAX_EFFORTS: usize = 16;

/// The placeholders a `[switch]` line may name.
const SWITCH_MODEL: &str = "{model}";
const SWITCH_EFFORT: &str = "{effort}";

/// Whether `effort` can stand in a file's `efforts`: lower-case letters,
/// digits and `-`, at most 16 bytes.
pub fn switch_effort_is_valid(effort: &str) -> bool {
    (1..=16).contains(&effort.len())
        && effort
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn check_switch(name: &str, switch: &Switch) -> Result<(), String> {
    let line = |field: &str, line: &str, needs: &str| -> Result<(), String> {
        let rest = line.replace(SWITCH_MODEL, "").replace(SWITCH_EFFORT, "");
        if line.len() > MAX_SWITCH_LINE_BYTES
            || line.chars().any(char::is_control)
            || !line.contains(needs)
            || rest.contains(['{', '}'])
        {
            return Err(format!(
                "{name}: switch.{field} {line:?} is not one line of at most {MAX_SWITCH_LINE_BYTES} bytes naming {needs}"
            ));
        }
        Ok(())
    };
    if let Some(model) = &switch.model {
        line("model", model, SWITCH_MODEL)?;
        if model.contains(SWITCH_EFFORT) {
            return Err(format!(
                "{name}: switch.model {model:?} names {SWITCH_EFFORT}"
            ));
        }
    }
    if let Some(effort) = &switch.effort {
        line("effort", effort, SWITCH_EFFORT)?;
    }
    if switch.effort.is_some() && switch.efforts.is_empty() {
        return Err(format!("{name}: switch.effort needs efforts"));
    }
    if switch.model_resets_effort && switch.model.is_none() {
        return Err(format!(
            "{name}: switch.model_resets_effort needs switch.model"
        ));
    }
    Ok(())
}

fn check_efforts(name: &str, efforts: &[String], taken: bool) -> Result<(), String> {
    if efforts.is_empty() || efforts.len() > MAX_EFFORTS {
        return Err(format!("{name}: efforts lists 1 to {MAX_EFFORTS} efforts"));
    }
    if let Some(bad) = efforts
        .iter()
        .find(|effort| !switch_effort_is_valid(effort))
    {
        return Err(format!(
            "{name}: efforts {bad:?} is not 1 to 16 lowercase letters, digits and dashes"
        ));
    }
    if !taken {
        return Err(format!(
            "{name}: efforts is for a file whose launch.effort or switch.effort takes one"
        ));
    }
    Ok(())
}

/// What Desk, which talks to the agent over ACP, keeps out of the commands
/// the agent lists (`[desk]`): a command that would sign the agent out of
/// the login Desk shares with the operator's terminal, move Desk's session
/// elsewhere or change settings Desk does not show.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Desk {
    /// Each a command as the operator types it after `/`, its name and, for a
    /// command that is harmful only with one argument, that argument
    /// (`session delete`): a one-word entry leaves the command out of Desk's
    /// list, and a message that starts with any entry's words is never sent.
    #[serde(default)]
    pub left_out: Vec<String>,
    /// Each a command's name, as the operator types it after `/`, that starts
    /// the agent's session over (mission-163): in a bot's conversation a
    /// message whose first word is one of these, and one the agent listed,
    /// never goes, and its notice points to `새 주제로 시작`; anywhere else it
    /// goes as any command does. Filled only from what an agent was seen to
    /// list (docs/ARCHITECTURE.md, Desk's commands).
    #[serde(default)]
    pub restart: Vec<String>,
}

/// The most entries a `[desk] left_out` holds, and the most bytes in one.
pub const MAX_LEFT_OUT: usize = 32;
pub const MAX_LEFT_OUT_BYTES: usize = 64;

fn check_desk(name: &str, desk: &Desk) -> Result<(), String> {
    if desk.left_out.len() > MAX_LEFT_OUT {
        return Err(format!(
            "{name}: desk.left_out holds more than {MAX_LEFT_OUT} commands"
        ));
    }
    let word = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_:.".contains(c))
    };
    if let Some(bad) = desk.left_out.iter().find(|entry| {
        entry.len() > MAX_LEFT_OUT_BYTES
            || entry.split(' ').count() > 2
            || !entry.split(' ').all(word)
    }) {
        return Err(format!(
            "{name}: desk.left_out {bad:?} is not a command name, and at most one argument, without the slash"
        ));
    }
    if desk.restart.len() > MAX_LEFT_OUT {
        return Err(format!(
            "{name}: desk.restart holds more than {MAX_LEFT_OUT} commands"
        ));
    }
    if let Some(bad) = desk
        .restart
        .iter()
        .find(|entry| entry.len() > MAX_LEFT_OUT_BYTES || !word(entry))
    {
        return Err(format!(
            "{name}: desk.restart {bad:?} is not a command name without the slash"
        ));
    }
    Ok(())
}

/// The keys that answer an agent's own screens from a screen that is not its
/// terminal (`[answer]`), by the kind of ask: each choice is the keys that
/// pick it, typed as key presses and never pasted, since a pasted choice is
/// read as text and the Enter after it picks whatever the screen has
/// highlighted (docs/ARCHITECTURE.md, The mobile companion). A kind with no
/// table is shown and answered in the terminal. Each key is a key name
/// ([`KEY_NAMES`]) or one printable ASCII character.
///
/// Keys other than `esc` and a character move from, or pick, the row the
/// screen has highlighted, so they are typed only where the core can see
/// that row: the screen draws `marker` before the highlighted row, and a
/// kind's `row` is a row's text after it, with [`ROW_NUMBER`] for its place
/// (`{n}.`) or, in a question, [`ROW_LABEL`] for its choice's label. Such a
/// kind moves with `down` and picks with `enter` alone; one whose keys need
/// the highlight and that has no `row` is answered in the terminal.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    #[serde(default)]
    pub marker: Option<String>,
    #[serde(default)]
    pub question: Option<QuestionKeys>,
    #[serde(default)]
    pub plan_approval: Option<PlanKeys>,
    #[serde(default)]
    pub permission: Option<PermissionKeys>,
}

/// A question of one choice: its screen opens on the first choice, `down`
/// moves one choice down and `pick` picks the one it stands on.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct QuestionKeys {
    pub down: String,
    pub pick: String,
    #[serde(default)]
    pub row: Option<String>,
}

/// A plan waiting for approval: approve it, or keep planning (the operator
/// says what to change in a reply after it).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlanKeys {
    pub approve: Vec<String>,
    pub keep_planning: Vec<String>,
    #[serde(default)]
    pub row: Option<String>,
    /// The words of the row `approve` picks, after its place, when the menu
    /// offers more than one way to approve: the screen must show them on that
    /// row as the pick is typed, so a menu whose rows moved or read otherwise
    /// is answered in the terminal and never picks a row that widens what the
    /// agent may do (Claude Code's first row switches it to auto mode).
    #[serde(default)]
    pub approve_label: Option<String>,
}

/// A tool call waiting for permission: allow it once, allow it from now on
/// where the agent offers that, or refuse it (the operator says what to do
/// instead in a reply after it). A permission is answered from another
/// screen only when it names the command it waits on and the agent's screen
/// shows that command as the keys are typed (`command`). With `by_hook` the
/// agent records a call only once it is allowed (Codex), so its session names
/// no call while the operator is asked: its permission request hook names the
/// command instead (`hide_agent_hooks::report::HookAsked`), which the card
/// shows and the screen must show too, as for any other command. A permission
/// whose hook named none is answered as it stands.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PermissionKeys {
    pub allow: Vec<String>,
    #[serde(default)]
    pub allow_always: Option<Vec<String>>,
    pub deny: Vec<String>,
    #[serde(default)]
    pub row: Option<String>,
    #[serde(default)]
    pub by_hook: bool,
    /// Where the agent's approval dialog draws the command, which a
    /// permission that names one is checked against; a table with a `row`
    /// needs it.
    #[serde(default)]
    pub command: Option<CommandSlot>,
}

/// The place of a one-line command in an agent's approval dialog: under the
/// dialog's `title`, the first line that begins with `separator`, the
/// command on the line after it, and that same separator line again after
/// the command (Claude Code draws a note between the title and the first
/// separator). `title` is a line's whole text past its indent. A dialog
/// that marks no end under its command has no such place: a command of
/// more lines could not be told from one.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CommandSlot {
    pub title: String,
    /// The line that opens and closes a command drawn between two of them
    /// (Claude Code's `╌` rules); exactly one of this and `prompt`.
    #[serde(default)]
    pub separator: Option<String>,
    /// What a command's own line begins with, the line after it blank
    /// (Codex's `$ `); exactly one of this and `separator`.
    #[serde(default)]
    pub prompt: Option<String>,
}

/// The key names an `[answer]` table may name, as the core's own engine
/// presses them.
pub const KEY_NAMES: [&str; 7] = ["enter", "esc", "tab", "up", "down", "left", "right"];
/// The most keys one choice types.
pub const MAX_ANSWER_KEYS: usize = 8;
/// What a `row` names a row's place by, from 1.
pub const ROW_NUMBER: &str = "{n}";
/// What a question's `row` names its choice's label by.
pub const ROW_LABEL: &str = "{label}";
/// The longest `marker` or `row`, in bytes.
const MAX_ROW_BYTES: usize = 64;

/// One kind of ask's table as `check_answer` reads it: its name, the row
/// its keys count rows by, and each choice's keys by the field that names
/// them.
type KindKeys<'a> = (&'a str, Option<&'a String>, Vec<(&'a str, Vec<&'a String>)>);

fn check_answer(name: &str, answer: &Answer) -> Result<(), String> {
    let key = |key: &String| {
        KEY_NAMES.contains(&key.as_str())
            || (key.len() == 1 && key.bytes().all(|byte| byte.is_ascii_graphic()))
    };
    // Each kind's keys, and the row its keys count rows by.
    let mut kinds: Vec<KindKeys<'_>> = Vec::new();
    if let Some(question) = &answer.question {
        kinds.push((
            "question",
            question.row.as_ref(),
            vec![("question", vec![&question.down, &question.pick])],
        ));
    }
    if let Some(plan) = &answer.plan_approval {
        kinds.push((
            "plan_approval",
            plan.row.as_ref(),
            vec![
                ("plan_approval.approve", plan.approve.iter().collect()),
                (
                    "plan_approval.keep_planning",
                    plan.keep_planning.iter().collect(),
                ),
            ],
        ));
    }
    if let Some(permission) = &answer.permission {
        let mut lists = vec![("permission.allow", permission.allow.iter().collect())];
        if let Some(always) = &permission.allow_always {
            lists.push(("permission.allow_always", always.iter().collect()));
        }
        lists.push(("permission.deny", permission.deny.iter().collect()));
        kinds.push(("permission", permission.row.as_ref(), lists));
    }
    let text = |value: &str| {
        !value.trim().is_empty()
            && value.len() <= MAX_ROW_BYTES
            && !value.chars().any(char::is_control)
    };
    if let Some(marker) = &answer.marker
        && !text(marker)
    {
        return Err(format!(
            "{name}: answer.marker is 1 to {MAX_ROW_BYTES} bytes of text"
        ));
    }
    if let Some(permission) = &answer.permission {
        match &permission.command {
            Some(slot)
                if !text(&slot.title)
                    || slot.separator.is_some() == slot.prompt.is_some()
                    || !slot
                        .separator
                        .iter()
                        .chain(&slot.prompt)
                        .all(|line| text(line)) =>
            {
                return Err(format!(
                    "{name}: answer.permission.command names its title and one of separator or prompt in 1 to {MAX_ROW_BYTES} bytes of text"
                ));
            }
            None if permission.row.is_some() => {
                return Err(format!(
                    "{name}: answer.permission.command says where the dialog draws the command, which a permission with a row checks before its keys"
                ));
            }
            _ => {}
        }
    }
    if let Some(plan) = &answer.plan_approval
        && let Some(label) = &plan.approve_label
        && (!text(label) || plan.row.is_none() || answer.marker.is_none())
    {
        return Err(format!(
            "{name}: answer.plan_approval.approve_label is 1 to {MAX_ROW_BYTES} bytes of text, on a kind with a marker and a row"
        ));
    }
    for (kind, row, lists) in kinds {
        if let Some(row) = row {
            if answer.marker.is_none() {
                return Err(format!("{name}: answer.{kind}.row needs answer.marker"));
            }
            let places = row.matches(ROW_NUMBER).count() + row.matches(ROW_LABEL).count();
            if !text(row) || places != 1 || (kind != "question" && row.contains(ROW_LABEL)) {
                return Err(format!(
                    "{name}: answer.{kind}.row is 1 to {MAX_ROW_BYTES} bytes of text naming its \
                     row once, by {ROW_NUMBER} or, in a question's, {ROW_LABEL}"
                ));
            }
        }
        for (field, keys) in lists {
            if keys.is_empty() || keys.len() > MAX_ANSWER_KEYS {
                return Err(format!(
                    "{name}: answer.{field} holds 1 to {MAX_ANSWER_KEYS} keys"
                ));
            }
            if let Some(bad) = keys.iter().find(|candidate| !key(candidate)) {
                return Err(format!(
                    "{name}: answer.{field} key {bad:?} is not a key name or one printable character"
                ));
            }
            // A row is counted by the downs typed before the pick.
            if row.is_some()
                && let Some(bad) = keys.iter().find(|candidate| {
                    KEY_NAMES.contains(&candidate.as_str())
                        && !matches!(candidate.as_str(), "down" | "enter" | "esc")
                })
            {
                return Err(format!(
                    "{name}: answer.{field} key {bad:?} moves the highlight in a way its row cannot follow; \
                     a kind with a row moves with down and picks with enter"
                ));
            }
        }
    }
    Ok(())
}

/// Which of Hide's own code reads the agent's hooks, sessions and thread:
/// a dialect, never data. A new value comes only with the code for it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Hooks {
    Claude,
    Codex,
    Grok,
    Pi,
    Omp,
    Agy,
    Hermes,
    OpenCode,
    /// No hook, no session reader: the state is read from the screen.
    None,
}

impl Hooks {
    /// Whether the dialect's hook reports a turn that waits on the operator
    /// (docs/agent-hooks.md, The turn the hook reports): Claude Code's and
    /// Codex's `PermissionRequest`. Any other
    /// hook's working turn says nothing of a wait, so the screen's blocked
    /// prompt says it.
    pub const fn reports_waits(self) -> bool {
        matches!(self, Self::Claude | Self::Codex)
    }

    /// Whether the agent's screen, its terminal title included, reads
    /// blocked for as long as anything it asks the operator is open, while
    /// its hook and its session file can leave one open that is not (Codex
    /// 0.179.0): its `PermissionRequest` comes before the automatic reviewer
    /// that may answer it with no dialog, and a question the operator skips
    /// leaves no record. For such an agent the screen says whether a wait of
    /// its running turn still stands (docs/agent-hooks.md, The turn the hook
    /// reports).
    pub const fn asks_on_screen(self) -> bool {
        matches!(self, Self::Codex)
    }

    /// Whether the dialect's hook says when a wait it reported ends, answered
    /// or dismissed, as Hide's extension does for a dialog or a panel of
    /// Pi's (`ui_prompt_end`) and a question of omp's own, and its plugin
    /// for a window over OpenCode's prompt. Such a wait may stand over a turn that already
    /// finished, so neither the session file nor the screen under it ends it:
    /// only the hook does (docs/agent-hooks.md, The turn the hook reports).
    pub const fn ends_waits(self) -> bool {
        matches!(self, Self::Pi | Self::Omp | Self::OpenCode)
    }
}

/// The shape of an agent's MCP file (`[account.paths] mcp_format`): which
/// of Hide's MCP converters (`hide_agent_hooks::mcp`) reads and writes it,
/// and with it which transports the agent takes. A dialect, never data: a
/// new value comes only with the converter for it, and an agent whose file
/// has another agent's shape names that agent's (omp's is Claude Code's).
#[derive(
    Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize,
)]
#[serde(rename_all = "lowercase")]
pub enum McpFormat {
    /// `mcpServers` in JSON, each server's `type` naming its transport.
    Claude,
    /// `[mcp_servers]` in TOML, Streamable HTTP its only remote transport.
    Codex,
    /// `[mcp_servers]` in TOML, a remote server's `type` naming its transport.
    Grok,
    /// `mcpServers` in JSON with no `type`, Streamable HTTP its only remote
    /// transport.
    Pi,
    /// `mcpServers` in JSON, a remote server at `serverUrl`.
    Agy,
}

/// The format of an agent's folder trust file (`[account.paths]
/// folder_trust_format`): which of Hide's trust writers
/// (`hide_agent_hooks::folder_trust`) records a folder in it. Like
/// [`McpFormat`], a dialect, never data: a new value comes only with the
/// writer for it, and an agent whose file has another agent's format names
/// that agent's. A definition that names one is an agent Hide records the
/// trust of before it starts it in a folder Hide keeps; one whose
/// `folder_trust` is `false` never asks.
#[derive(
    Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize,
)]
#[serde(rename_all = "lowercase")]
pub enum TrustFormat {
    /// `projects["<folder>"].hasTrustDialogAccepted` in JSON, under Claude
    /// Code's own lock on the file.
    Claude,
    /// `[projects."<folder>"] trust_level`, written by Codex's own
    /// app-server.
    Codex,
    /// One entry of `trustedWorkspaces` in JSON.
    Agy,
    /// `[folders."<folder>"] trusted` in TOML, naming the repository's main
    /// checkout, under Grok's own lock.
    Grok,
    /// `"<folder>": true` in JSON, under Pi's own lock.
    Pi,
    /// `"<folder>": "TRUST_FOLDER"` in JSON, under Qwen Code's own lock.
    Qwen,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// Words after the program's name on every start; a spawn's native
    /// arguments follow them.
    #[serde(default)]
    pub args: Option<Vec<String>>,
    /// The id of the `[screen]` rule, an idle one, that shows the program
    /// ready for its first input: a start is typed into only once the screen
    /// has matched it (`docs/ARCHITECTURE.md`, Agents on the core's own
    /// engine). For an agent that reads keys and draws its input before it
    /// takes a line.
    #[serde(default)]
    pub ready: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resume {
    /// The words that resume a known session, with one `{session}`.
    #[serde(default)]
    pub session: Option<Vec<String>>,
    /// The words that open the folder's last conversation when no session
    /// is known.
    #[serde(default)]
    pub last: Option<Vec<String>>,
    /// What a resume adds for a conversation Hide carried here from another
    /// account of the agent (`hide agent switch`). Left out for an agent that
    /// opens such a conversation as any other.
    #[serde(default)]
    pub carried: Option<Carried>,
}

/// One option and the JSON object it takes, written here as a table; an
/// object a start already gives that option is joined with it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Carried {
    pub option: String,
    pub json: toml::Table,
}

/// How the agent's own program speaks the Agent Client Protocol on its
/// standard input and output (`[acp]`), which is how Hide Bot talks to it
/// (docs/adr/0032-desk.md, Desk's agents): a file that names it adds the
/// agent to Hide Bot's beside the built-in ones, in the built-in files and
/// the operator's alike.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Acp {
    /// The program and the words after it, as the operator would type them
    /// in a terminal (`["hermes", "acp"]`): the program by its name, found
    /// on the account's `PATH`, never typed into a shell.
    pub run: Vec<String>,
}

/// `[acp] run` names its program as a start does, a plain command name, and
/// holds the words after it to a start's limits.
fn check_acp(name: &str, acp: &Acp) -> Result<(), String> {
    let Some((program, words)) = acp.run.split_first() else {
        return Err(format!("{name}: acp.run is empty"));
    };
    if program.len() > 64 || !is_plain_command(program) {
        return Err(format!(
            "{name}: acp.run starts with {program:?}, which is not a plain command name"
        ));
    }
    check_words(name, "acp.run", words, 0)
}

/// Which files a definition comes from: what each may say differs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    /// `agents/*.toml` in this crate.
    Builtin,
    /// The operator's folder.
    User,
}

/// A file parsed and every field it carries checked, on its own, before it
/// is set beside the others; the screen rules are still a table.
#[derive(Debug)]
pub struct Fields {
    pub id: String,
    pub name: Option<String>,
    pub based_on: Option<String>,
    pub executables: Option<Vec<String>>,
    pub packages: Option<Vec<String>>,
    pub aliases: Option<Vec<String>>,
    /// The agent's own folder under the account's home, as its parts.
    pub home: Option<Vec<String>>,
    pub hooks: Option<Hooks>,
    pub efforts: Vec<String>,
    pub effort_in_model: bool,
    pub title_command: Option<String>,
    pub price_provider: Option<String>,
    pub launch: Option<LaunchFile>,
    pub find: Option<FindFile>,
    pub input: Input,
    pub start_args: Option<Vec<String>>,
    pub start_ready: Option<String>,
    pub resume_session: Option<Vec<String>>,
    pub resume_last: Option<Vec<String>>,
    pub resume_carried: Option<Carried>,
    /// `[acp] run`: the program and the words after it.
    pub acp_run: Option<Vec<String>>,
    pub account: Option<AccountRule>,
    pub screen: Option<toml::Table>,
    pub answer: Option<Answer>,
    pub desk: Option<Desk>,
    pub switch: Option<Switch>,
    pub interrupt: Option<Interrupt>,
    pub session: Option<Session>,
    pub shared: Option<SharedFile>,
    pub sign_in: Option<SignIn>,
    /// `logo`: the picture's path as written, relative to the folder.
    pub logo: Option<String>,
}

/// What only a built-in agent's file may say: each was measured or checked on
/// the agent's own screens before it shipped.
const BUILTIN_ONLY: [&str; 14] = [
    "answer",
    "desk",
    "switch",
    "interrupt",
    "session",
    "shared",
    "sign_in",
    "efforts",
    "effort_in_model",
    "title_command",
    "price_provider",
    "launch",
    "input",
    "find",
];

/// Refuses an operator's file that says one of [`BUILTIN_ONLY`], whole or
/// not, before its fields are read, so a table with a field left out is told
/// that it may not stand there and not that it lacks one. A file of another
/// schema or that is no TOML is left to the reading that says so.
fn refuse_builtin_only(name: &str, text: &str) -> Result<(), String> {
    let Ok(table) = text.parse::<toml::Table>() else {
        return Ok(());
    };
    if table.get("schema").and_then(toml::Value::as_integer) != Some(i64::from(SCHEMA)) {
        return Ok(());
    }
    match BUILTIN_ONLY
        .iter()
        .find(|field| table.contains_key(**field))
    {
        Some(field) => Err(format!("{name}: {field} is for the built-in agents' files")),
        None => Ok(()),
    }
}

/// What to correct in a file of `name` whose `text` is not one: the line, and
/// what the parser found there, with the fields the operator may write where
/// it met one it does not know.
fn unread(name: &str, text: &str, error: &toml::de::Error) -> String {
    let mut found = error
        .message()
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    // The file's own fields, not a table's: they start with `schema`.
    if found.contains("expected one of `schema`, ") {
        for field in BUILTIN_ONLY {
            found = found.replace(&format!(", `{field}`"), "");
        }
    }
    let line = error
        .span()
        .and_then(|span| text.get(..span.start))
        .map(|before| format!("line {}: ", before.matches('\n').count() + 1))
        .unwrap_or_default();
    format!("{name}: not a definition file: {line}{found}")
}

/// Parse one file and check every field it carries: the one reading of a
/// definition, for built-in files and the operator's alike. A refusal is one
/// line that starts with the file's `name`.
pub fn read(name: &str, text: &str, origin: Origin) -> Result<Fields, String> {
    if origin == Origin::User {
        refuse_builtin_only(name, text)?;
    }
    let mut file: File = toml::from_str(text).map_err(|error| unread(name, text, &error))?;
    if file.schema != SCHEMA {
        return Err(format!(
            "{name}: schema {} is not one this Hide reads (it reads {SCHEMA})",
            file.schema
        ));
    }
    if !id_is_valid(&file.id) {
        return Err(format!(
            "{name}: id {:?} is not 1 to 32 lowercase letters, digits and dashes",
            file.id
        ));
    }
    if origin == Origin::Builtin && file.based_on.is_some() {
        return Err(format!("{name}: based_on is for the operator's files"));
    }
    if let Some(answer) = &file.answer {
        check_answer(name, answer)?;
    }
    if let Some(desk) = &file.desk {
        check_desk(name, desk)?;
    }
    if let Some(efforts) = &file.efforts {
        let taken = file
            .launch
            .as_ref()
            .is_some_and(|launch| !launch.effort.is_empty())
            || file
                .switch
                .as_ref()
                .is_some_and(|switch| switch.effort.is_some());
        check_efforts(name, efforts, taken)?;
    }
    let efforts = file.efforts.unwrap_or_default();
    if file.effort_in_model && efforts.is_empty() {
        return Err(format!("{name}: effort_in_model needs efforts"));
    }
    if let Some(switch) = &mut file.switch {
        if switch.effort.is_some() {
            switch.efforts.clone_from(&efforts);
        }
        check_switch(name, switch)?;
    }
    if let Some(launch) = &file.launch {
        check_launch(name, launch, &efforts)?;
    }
    if let Some(find) = &file.find {
        check_find(name, find)?;
    }
    if let Some(command) = &file.title_command {
        check_command(name, "title_command", command)?;
    }
    if let Some(provider) = &file.price_provider
        && !id_is_valid(provider)
    {
        return Err(format!(
            "{name}: price_provider {provider:?} is not a provider's id"
        ));
    }
    if let Some(interrupt) = &file.interrupt {
        check_interrupt(name, interrupt)?;
    }
    if let Some(shared) = &file.shared {
        check_shared(name, shared)?;
    }
    if let Some(sign_in) = &file.sign_in {
        check_sign_in(name, sign_in)?;
    }
    if origin == Origin::Builtin && file.logo.is_some() {
        return Err(format!("{name}: logo is for the operator's files"));
    }
    if file
        .session
        .is_some_and(|session| session.wake_devices && !session.background_ends)
    {
        return Err(format!(
            "{name}: session.wake_devices proves the ends it waits on, so it needs session.background_ends"
        ));
    }
    if let Some(display) = &file.name
        && (display.trim().is_empty()
            || display.chars().count() > 64
            || display.chars().any(char::is_control))
    {
        return Err(format!("{name}: name must be 1 to 64 printable characters"));
    }
    if let Some(executables) = &file.executables {
        check_executables(name, executables)?;
    }
    if let Some(packages) = &file.packages {
        if packages.len() > 16 {
            return Err(format!("{name}: packages holds more than 16 names"));
        }
        if let Some(package) = packages.iter().find(|package| !valid_package(package)) {
            return Err(format!(
                "{name}: package {package:?} is not a full npm package name"
            ));
        }
    }
    if let Some(aliases) = &file.aliases
        && let Some(alias) = aliases.iter().find(|alias| !valid_alias(alias))
    {
        return Err(format!(
            "{name}: alias {alias:?} is not 1 to 32 lowercase letters, digits, dashes and underscores"
        ));
    }
    let home = file
        .home
        .as_deref()
        .map(|home| home_parts(name, home))
        .transpose()?;
    let start = file.start.unwrap_or_default();
    if let Some(args) = &start.args {
        check_words(name, "start.args", args, 0)?;
    }
    let resume = file.resume.unwrap_or_default();
    if let Some(words) = &resume.session {
        check_words(name, "resume.session", words, 1)?;
    }
    if let Some(words) = &resume.last {
        check_words(name, "resume.last", words, 0)?;
    }
    if let Some(carried) = &resume.carried {
        let option = std::slice::from_ref(&carried.option);
        check_words(name, "resume.carried.option", option, 0)?;
    }
    if let Some(acp) = &file.acp {
        check_acp(name, acp)?;
    }
    let account = file
        .account
        .map(|account| account_rule(name, account))
        .transpose()?;
    let process = account
        .as_ref()
        .is_some_and(|rule| *rule.path(AccountPath::Process) != PathRule::Absent);
    if process != file.shared.is_some() {
        return Err(format!(
            "{name}: shared and account.paths.process say one thing together, and one of them is missing"
        ));
    }
    Ok(Fields {
        id: file.id,
        name: file.name,
        based_on: file.based_on,
        executables: file.executables,
        packages: file.packages,
        aliases: file.aliases,
        home,
        hooks: file.hooks,
        efforts,
        effort_in_model: file.effort_in_model,
        title_command: file.title_command,
        price_provider: file.price_provider,
        launch: file.launch,
        find: file.find,
        input: file.input.unwrap_or_default(),
        start_args: start.args,
        start_ready: start.ready,
        resume_session: resume.session,
        resume_last: resume.last,
        resume_carried: resume.carried,
        acp_run: file.acp.map(|acp| acp.run),
        account,
        screen: file.screen,
        answer: file.answer,
        desk: file.desk,
        switch: file.switch,
        interrupt: file.interrupt,
        session: file.session,
        shared: file.shared,
        sign_in: file.sign_in,
        logo: file.logo,
    })
}

/// A field a definition of its own must carry: a built-in file, or an
/// operator's file for a new agent.
pub fn required<T>(name: &str, field: &str, value: Option<T>) -> Result<T, String> {
    value.ok_or_else(|| format!("{name}: {field} is missing"))
}

/// The longest id an agent definition may have.
pub const MAX_ID_BYTES: usize = 32;

/// Whether `id` can name an agent definition: lower-case letters, digits
/// and `-`, not starting with `-`, at most [`MAX_ID_BYTES`]. Every agent kind
/// Hide records is one, so a reader elsewhere (the peer link) checks a kind
/// by this rule.
pub fn id_is_valid(id: &str) -> bool {
    (1..=MAX_ID_BYTES).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !id.starts_with('-')
}

fn valid_alias(alias: &str) -> bool {
    (1..=32).contains(&alias.len())
        && alias.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
        })
}

/// Full registry names, optionally scoped, never paths or version ranges.
fn valid_package(package: &str) -> bool {
    fn part(value: &str) -> bool {
        !value.is_empty()
            && !value.starts_with(['.', '_'])
            && value.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-._~".contains(&byte)
            })
    }
    if package.len() > 214 {
        return false;
    }
    match package.strip_prefix('@') {
        Some(scoped) => scoped
            .split_once('/')
            .is_some_and(|(scope, name)| part(scope) && part(name)),
        None => part(package),
    }
}

/// Programs are compared by their file's name, so none is a path or holds a
/// space; the first is what a start types into the pane's shell, so it is a
/// plain command name, as the resume check
/// holds it.
fn check_executables(name: &str, executables: &[String]) -> Result<(), String> {
    let Some(first) = executables.first() else {
        return Err(format!("{name}: executables is empty"));
    };
    if let Some(bad) = executables.iter().find(|executable| {
        executable.is_empty()
            || executable.len() > 64
            || executable.contains(['/', '\\'])
            || executable
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
    }) {
        return Err(format!("{name}: program {bad:?} is not a file name"));
    }
    if !is_plain_command(first) {
        return Err(format!(
            "{name}: the first program {first:?} is started by name and must be a plain command name"
        ));
    }
    Ok(())
}

/// Words a start or a resume types after the program: the resume
/// command rules (no control character,
/// no apostrophe, 64 words and 8 KiB with the program), and `{session}` exactly where the field takes it.
fn check_words(name: &str, field: &str, words: &[String], sessions: usize) -> Result<(), String> {
    if words.len() > MAX_WORDS || words.iter().map(String::len).sum::<usize>() > LINE_BYTES {
        return Err(format!(
            "{name}: {field} holds more than {MAX_WORDS} words or {LINE_BYTES} bytes"
        ));
    }
    if !words.iter().all(|word| is_typable_word(word)) {
        return Err(format!(
            "{name}: {field} holds an apostrophe or a control character"
        ));
    }
    let found = words
        .iter()
        .map(|word| word.matches(SESSION).count())
        .sum::<usize>();
    if found != sessions {
        return Err(if sessions == 0 {
            format!("{name}: {field} cannot name {SESSION}")
        } else {
            format!("{name}: {field} names {SESSION} {found} times, not once")
        });
    }
    Ok(())
}

fn home_parts(name: &str, home: &str) -> Result<Vec<String>, String> {
    let parts: Option<Vec<String>> = home
        .strip_prefix("~/")
        .map(|rest| rest.strip_suffix('/').unwrap_or(rest))
        .map(|rest| rest.split('/').map(str::to_owned).collect());
    match parts {
        Some(parts)
            if parts.iter().all(|part| {
                !part.is_empty() && part != "." && part != ".." && !part.contains('\\')
            }) =>
        {
            Ok(parts)
        }
        _ => Err(format!(
            "{name}: home {home:?} is not a folder under the home folder, written ~/<folder>"
        )),
    }
}

/// Whether `program` can be typed as a command by its name in every shell a
/// pane runs: letters, digits, `_`, `-` and `.`, not starting with `-`
/// (shells disagree on how to run a quoted path).
pub fn is_plain_command(program: &str) -> bool {
    !program.is_empty()
        && !program.starts_with('-')
        && program
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

/// Whether `word` can be typed into a pane's shell inside the quotes every
/// shell's start line puts it in: no control character and no apostrophe.
pub fn is_typable_word(word: &str) -> bool {
    !word.contains('\'') && !word.chars().any(char::is_control)
}

/// The `[account]` of a definition file alone: its `[account]` tables, cut
/// from the file by [`account_section`], read through the same checks as
/// [`read`] does. For an asker that cannot wait for the whole file.
pub fn read_account(name: &str, text: &str) -> Result<Option<AccountRule>, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Only {
        #[serde(default)]
        account: Option<AccountFile>,
    }
    let section = account_section(text);
    let only: Only = toml::from_str(&section).map_err(|error| unread(name, &section, &error))?;
    only.account
        .map(|account| account_rule(name, account))
        .transpose()
}

/// The lines of a definition file's `[account]` and `[account.*]` tables.
pub fn account_section(text: &str) -> String {
    let mut inside = false;
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            inside = trimmed.starts_with("[account]") || trimmed.starts_with("[account.");
        }
        if inside {
            section.push_str(line);
            section.push('\n');
        }
    }
    section
}

/// How an agent tells one account from another: a folder its variables
/// name, a name of its own (omp's `OMP_PROFILE`), or not at all.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    Folder,
    Name,
    None,
}

/// What an account's folders are for, the one closed list every caller
/// asks [`AccountRule`] by; a definition names each one, `false` when the
/// agent has no such place.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum AccountPath {
    /// The file Hide's hooks go into.
    Hooks,
    /// The file the agent keeps its approval of hooks in.
    HookTrust,
    /// The folder Hide's plugin or extension file goes into.
    Plugins,
    /// The folder Hide's skill goes into; `"shared"` for the folder every
    /// agent reads (`~/.agents/skills`), which no profile owns.
    Skills,
    /// The file the agent keeps its trust of folders in.
    FolderTrust,
    /// Where the agent keeps its sessions.
    Sessions,
    /// The file that holds the account's sign-in.
    Login,
    /// The agent's own folder, whose presence says the agent is set up.
    State,
    /// What a usage read opens beside the sessions.
    Usage,
    /// The file the agent reads its MCP servers from, in the shape its
    /// [`McpFormat`] names, which Hide writes its own servers into
    /// (`hide_agent_hooks::mcp`).
    Mcp,
    /// The file the one background process of the account's conversations
    /// keeps while it runs (`[shared]`): JSON whose `pid` is its own.
    Process,
}

impl AccountPath {
    pub const ALL: [Self; 11] = [
        Self::Hooks,
        Self::HookTrust,
        Self::Plugins,
        Self::Skills,
        Self::FolderTrust,
        Self::Sessions,
        Self::Login,
        Self::State,
        Self::Usage,
        Self::Mcp,
        Self::Process,
    ];

    /// The key a definition writes under `[account.paths]`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Hooks => "hooks",
            Self::HookTrust => "hook_trust",
            Self::Plugins => "plugins",
            Self::Skills => "skills",
            Self::FolderTrust => "folder_trust",
            Self::Sessions => "sessions",
            Self::Login => "login",
            Self::State => "state",
            Self::Usage => "usage",
            Self::Mcp => "mcp",
            Self::Process => "process",
        }
    }
}

/// Where a template starts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Base {
    /// The account's home folder, `~`.
    Home,
    /// The profile's account folder, `{account}`.
    Account,
    /// The value of one of the definition's account variables, `{NAME}`.
    Var(String),
}

/// A place written in a definition: where it starts and the folder names
/// below it, each a plain name or `{account}` (an account named by name,
/// set into a folder).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Template {
    pub base: Base,
    pub parts: Vec<String>,
}

/// The `{account}` part of a [`Template`].
pub const ACCOUNT_PART: &str = "{account}";

/// One variable that moves an account's folder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccountVar {
    pub name: String,
    /// Where the agent puts the folder when the variable is unset: what the
    /// built-in default profile reads, never set into its environment.
    /// `None` for a variable whose absence is the agent's default.
    pub default: Option<Template>,
    /// [`Self::default`] on Windows, for an agent that keeps its folder in
    /// another place there (Hermes, in the local application data).
    pub windows_default: Option<Template>,
    /// The value a profile sets, from its account.
    pub profile: Template,
    /// Set to [`Self::default`] below a home a node makes for itself
    /// (`hide_host::serve::agent_home_variables`), rather than left to the
    /// account's environment: Codex on Windows reads the account's profile
    /// folder from Windows, not from the home it is given.
    pub isolated_home: bool,
}

/// One feature's place.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PathRule {
    /// The agent has no such place (`false`).
    Absent,
    /// The folder every agent reads, which no profile owns (`"shared"`).
    Shared,
    /// One template for every profile.
    Same(Template),
    /// A template for the built-in default profile and one for the others.
    Split {
        default: Template,
        profile: Template,
    },
}

/// A definition's `[account]`: how its accounts are told apart, the
/// variables that move them, each feature's place and the variables that
/// would move a place behind the account's back. `hide_agent_adapter::resolve`
/// reads it; nothing else names an agent's folders.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccountRule {
    pub by: By,
    /// Why an agent of `by = "none"` has no profile of its own account.
    pub reason: Option<String>,
    pub vars: Vec<AccountVar>,
    /// Every feature of [`AccountPath::ALL`], in that order.
    pub paths: Vec<(AccountPath, PathRule)>,
    /// The shape of the file at [`AccountPath::Mcp`]; `Some` exactly when
    /// the agent has that file.
    pub mcp_format: Option<McpFormat>,
    /// The format of the file at [`AccountPath::FolderTrust`]; `Some`
    /// exactly when the agent has that file.
    pub folder_trust_format: Option<TrustFormat>,
    /// Variables a profile's own environment may not set.
    pub forbid: Vec<String>,
    /// Variables every start in an account of its own sets to one value
    /// (`[account.set]`), such as the one that keeps its sign-in in the
    /// account's folder.
    pub set: Vec<(String, String)>,
    /// Arguments every run in an account of its own starts with, for an agent
    /// no variable moves: a word may end in `{account}`, the account's folder.
    pub arguments: Vec<String>,
    pub login: Option<LoginRule>,
    pub sign_in: Option<SignInRule>,
    pub new_account: Option<NewAccountRule>,
    pub shared: Option<SharedRule>,
}

/// What of the operator's own making another account of the agent may share
/// with the default one (`[account.shared]`), by its name in the account's
/// own folder (the `state` place). A settings file is none: it holds Hide's
/// hooks and the account's own choices.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SharedRule {
    /// Files and folders shared whole.
    pub whole: Vec<String>,
    /// Folders whose entries are shared one by one, since the agent or Hide
    /// keeps some of its own there.
    pub each: Vec<String>,
}

/// How the agent signs a new account in by itself, without its own screen
/// (`[account.sign_in]`): it opens its page in the browser and waits.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SignInRule {
    /// Its arguments that sign in, at the machine the operator sits at, with
    /// a page that comes back to it. None for an agent whose page never does:
    /// it signs in as `elsewhere` everywhere.
    #[serde(default)]
    pub run: Option<Vec<String>>,
    /// Variables a terminal of the operator's may set that would keep the
    /// sign-in somewhere other than the account's folder: it runs without
    /// them.
    #[serde(default)]
    pub without: Vec<String>,
    /// It hands its page to the program `BROWSER` names, and the page it
    /// prints is another one, which wants a code pasted back. Without this
    /// the page it prints is the one it opens.
    #[serde(default)]
    pub browser_variable: bool,
    pub elsewhere: ElsewhereRule,
    pub who: WhoRule,
}

/// How it signs an account in on a machine the operator does not sit at,
/// where the page cannot come back to it: it prints the page, and a code goes
/// between the two.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ElsewhereRule {
    pub run: Vec<String>,
    /// The page gives the code, which it reads from its input: what stands
    /// inside a whole one. Without this it prints the code the page asks for.
    #[serde(default)]
    pub pasted_code_has: Option<String>,
}

impl ElsewhereRule {
    /// Whether `code` is one the page gives, whole.
    pub fn takes(&self, code: &str) -> bool {
        let inside = |has: &str| code.split_once(has);
        code.len() <= MAX_PASTED_CODE_BYTES
            && code.chars().all(|c| c.is_ascii_graphic())
            && self
                .pasted_code_has
                .as_deref()
                .and_then(inside)
                .is_some_and(|(before, after)| !before.is_empty() && !after.is_empty())
    }
}

const MAX_PASTED_CODE_BYTES: usize = 4096;

/// Where a signed-in account says whose it is. Two sign-ins are one account,
/// with one usage limit, when every value of `id` is the same.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WhoRule {
    /// JSON pointers into the account's `login` file, to what together tells
    /// two accounts apart: the first is always there, and an account may lack
    /// the others. With an initial `/*/`, which all of them and `name` have or
    /// none, they are read in the first value of the file's object that has
    /// the first.
    pub id: Vec<String>,
    /// The pointer to what the operator knows it by, an email.
    pub name: String,
    /// The pointer to a signed token (JWT) in the file, whose claims the
    /// other pointers read under `/claims`.
    #[serde(default)]
    pub claims: Option<String>,
}

/// How an agent that signs in on its own screen alone begins a new account
/// (`[account.new]`): Hide makes the account's place, and the agent opened
/// there signs it in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NewAccountRule {
    /// The folder of the agent's own that its accounts belong below, for one
    /// that would set itself up anew anywhere else; Hide keeps the others'.
    pub below: Option<Template>,
    /// What the operator types on its screen to sign in, for an agent that
    /// does not ask by itself.
    pub types: Option<String>,
    /// Where an account says the port its own server listens on, since two
    /// accounts at once cannot have one.
    pub port: Option<PortRule>,
}

/// The number at the top level of a JSON file of the account.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PortRule {
    pub file: Template,
    pub key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NewAccountFile {
    #[serde(default)]
    below: Option<String>,
    #[serde(default)]
    types: Option<String>,
    #[serde(default)]
    port: Option<PortFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PortFile {
    file: String,
    key: String,
}

/// Nonblank credential values that say this account has signed in.
/// `/*/` visits each provider or scope in a JSON object.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoginRule {
    pub at: AccountPath,
    pub any: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LoginFile {
    at: String,
    any: Vec<String>,
}

impl AccountRule {
    pub fn path(&self, feature: AccountPath) -> &PathRule {
        &self
            .paths
            .iter()
            .find(|(each, _)| *each == feature)
            .expect("an account rule names every feature")
            .1
    }

    pub fn var(&self, name: &str) -> Option<&AccountVar> {
        self.vars.iter().find(|var| var.name == name)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountFile {
    by: By,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    vars: BTreeMap<String, VarFile>,
    paths: PathsFile,
    #[serde(default)]
    forbid: Option<ForbidFile>,
    #[serde(default)]
    login: Option<LoginFile>,
    #[serde(default)]
    sign_in: Option<SignInRule>,
    #[serde(default)]
    new: Option<NewAccountFile>,
    #[serde(default)]
    shared: Option<SharedRule>,
    #[serde(default)]
    set: BTreeMap<String, String>,
    #[serde(default)]
    arguments: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VarFile {
    #[serde(default)]
    default: Option<String>,
    #[serde(default)]
    windows_default: Option<String>,
    profile: String,
    #[serde(default)]
    isolated_home: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ForbidFile {
    vars: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PathsFile {
    hooks: PathFile,
    hook_trust: PathFile,
    plugins: PathFile,
    skills: PathFile,
    folder_trust: PathFile,
    sessions: PathFile,
    login: PathFile,
    state: PathFile,
    usage: PathFile,
    mcp: PathFile,
    /// Left out by the agents whose conversations share no process.
    #[serde(default)]
    process: Option<PathFile>,
    #[serde(default)]
    mcp_format: Option<McpFormat>,
    #[serde(default)]
    folder_trust_format: Option<TrustFormat>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum PathFile {
    Off(bool),
    Text(String),
    Split { default: String, profile: String },
}

/// The most variables an account rule names, and the longest reason.
const MAX_ACCOUNT_VARS: usize = 8;
const MAX_REASON_CHARS: usize = 200;

fn account_rule(name: &str, file: AccountFile) -> Result<AccountRule, String> {
    let fail = |what: String| format!("{name}: account{what}");
    match (file.by, &file.reason) {
        (By::None, None) => return Err(fail(": by = \"none\" says why in reason".into())),
        (By::None, Some(reason))
            if reason.trim().is_empty()
                || reason.chars().count() > MAX_REASON_CHARS
                || reason.chars().any(char::is_control) =>
        {
            return Err(fail(format!(
                ".reason must be 1 to {MAX_REASON_CHARS} printable characters"
            )));
        }
        (By::Folder | By::Name, Some(_)) => {
            return Err(fail(".reason is for by = \"none\" only".into()));
        }
        _ => {}
    }
    if file.vars.len() > MAX_ACCOUNT_VARS {
        return Err(fail(format!(".vars names more than {MAX_ACCOUNT_VARS}")));
    }
    if file.by == By::None && !file.vars.is_empty() {
        return Err(fail(
            ".vars is empty for by = \"none\": no variable moves the account".into(),
        ));
    }
    if file.by != By::None && file.vars.is_empty() {
        return Err(fail(
            ".vars names the variable that moves the account".into(),
        ));
    }
    let declared: Vec<(String, bool)> = file
        .vars
        .iter()
        .map(|(var, spec)| (var.clone(), spec.default.is_some()))
        .collect();
    let mut vars = Vec::with_capacity(file.vars.len());
    for (var, spec) in file.vars {
        if !valid_variable(&var) || reserved_variable(&var) {
            return Err(fail(format!(
                ".vars: {var:?} is not an agent's own variable name"
            )));
        }
        let at = format!(".vars.{var}");
        let below_home = |key: &str, written: Option<&str>| {
            let default = written
                .map(|text| template(text, &[], Side::Default, file.by))
                .transpose()
                .map_err(|why| fail(format!("{at}.{key} {why}")))?;
            if default
                .as_ref()
                .is_some_and(|default| default.base != Base::Home)
            {
                return Err(fail(format!("{at}.{key} starts at ~")));
            }
            Ok(default)
        };
        let default = below_home("default", spec.default.as_deref())?;
        let windows_default = below_home("windows_default", spec.windows_default.as_deref())?;
        if windows_default.is_some() && default.is_none() {
            return Err(fail(format!(
                "{at}.windows_default needs the default of the other systems"
            )));
        }
        if spec.isolated_home && default.is_none() {
            return Err(fail(format!(
                "{at}.isolated_home needs a default to set below the home"
            )));
        }
        // A folder account's variable is its folder or a folder in it; a
        // named account's is its name.
        let profile = match file.by {
            By::Name if spec.profile == ACCOUNT_PART => Template {
                base: Base::Account,
                parts: Vec::new(),
            },
            By::Name => return Err(fail(format!("{at}.profile is {ACCOUNT_PART}, the name"))),
            _ => template(&spec.profile, &[], Side::Profile, file.by)
                .map_err(|why| fail(format!("{at}.profile {why}")))?,
        };
        if profile.base != Base::Account {
            return Err(fail(format!("{at}.profile starts at {ACCOUNT_PART}")));
        }
        vars.push(AccountVar {
            name: var,
            default,
            windows_default,
            profile,
            isolated_home: spec.isolated_home,
        });
    }
    let forbid = file.forbid.map(|forbid| forbid.vars).unwrap_or_default();
    if let Some(bad) = forbid
        .iter()
        .find(|var| !valid_variable(var) || declared.iter().any(|(declared, _)| declared == *var))
    {
        return Err(fail(format!(
            ".forbid: {bad:?} is not a variable name apart from .vars"
        )));
    }
    let PathsFile {
        hooks,
        hook_trust,
        plugins,
        skills,
        folder_trust,
        sessions,
        login,
        state,
        usage,
        mcp,
        process,
        mcp_format,
        folder_trust_format,
    } = file.paths;
    let written = [
        hooks,
        hook_trust,
        plugins,
        skills,
        folder_trust,
        sessions,
        login,
        state,
        usage,
        mcp,
        process.unwrap_or(PathFile::Off(false)),
    ];
    let mut paths = Vec::with_capacity(written.len());
    for (feature, written) in AccountPath::ALL.into_iter().zip(written) {
        let at = format!(".paths.{}", feature.key());
        let rule = match written {
            PathFile::Off(false) => PathRule::Absent,
            PathFile::Off(true) => {
                return Err(fail(format!("{at} is a place, or false for none")));
            }
            PathFile::Text(text) if text == "shared" => {
                if feature != AccountPath::Skills {
                    return Err(fail(format!("{at} cannot be shared")));
                }
                PathRule::Shared
            }
            PathFile::Text(text) => PathRule::Same(
                template(&text, &declared, Side::Default, file.by)
                    .map_err(|why| fail(format!("{at} {why}")))?,
            ),
            PathFile::Split { default, profile } => {
                if file.by == By::None {
                    return Err(fail(format!(
                        "{at} has no profile side: by = \"none\" has no profile"
                    )));
                }
                PathRule::Split {
                    default: template(&default, &declared, Side::Default, file.by)
                        .map_err(|why| fail(format!("{at}.default {why}")))?,
                    profile: template(&profile, &declared, Side::Profile, file.by)
                        .map_err(|why| fail(format!("{at}.profile {why}")))?,
                }
            }
        };
        paths.push((feature, rule));
    }
    // The format says how the file is read and written, so a file comes
    // with one and no file has one.
    let has_mcp = !matches!(
        paths
            .iter()
            .find(|(feature, _)| *feature == AccountPath::Mcp),
        Some((_, PathRule::Absent))
    );
    // Likewise the trust file's format says which writer records a folder.
    let has_folder_trust = !matches!(
        paths
            .iter()
            .find(|(feature, _)| *feature == AccountPath::FolderTrust),
        Some((_, PathRule::Absent))
    );
    match (has_folder_trust, folder_trust_format) {
        (true, None) => {
            return Err(fail(
                ".paths.folder_trust_format names the format of .paths.folder_trust".into(),
            ));
        }
        (false, Some(_)) => {
            return Err(fail(
                ".paths.folder_trust_format is for an agent whose .paths.folder_trust is a file"
                    .into(),
            ));
        }
        _ => {}
    }
    match (has_mcp, mcp_format) {
        (true, None) => {
            return Err(fail(
                ".paths.mcp_format names the shape of .paths.mcp".into(),
            ));
        }
        (false, Some(_)) => {
            return Err(fail(
                ".paths.mcp_format is for an agent whose .paths.mcp is a file".into(),
            ));
        }
        _ => {}
    }
    let login = file.login.map(|login| {
        let at = match login.at.as_str() {
            "login" => AccountPath::Login,
            "usage" => AccountPath::Usage,
            _ => return Err(fail(".login.at must name login or usage".into())),
        };
        if matches!(paths.iter().find(|(feature, _)| *feature == at), Some((_, PathRule::Absent))) {
            return Err(fail(".login.at names an absent account path".into()));
        }
        if login.any.is_empty() || login.any.len() > 16 || login.any.iter().any(|pointer| {
            !is_pointer(pointer) || pointer.strip_prefix("/*/").unwrap_or(pointer).contains('*')
        }) {
            return Err(fail(".login.any needs 1 to 16 JSON pointers, at most 8 parts and 256 bytes each; only an initial /*/ may be a wildcard".into()));
        }
        Ok(LoginRule { at, any: login.any })
    }).transpose()?;
    if let Some(sign_in) = &file.sign_in {
        check_account_sign_in(sign_in).map_err(|why| fail(format!(".sign_in{why}")))?;
        let keeps_login = |(feature, rule): &(AccountPath, PathRule)| {
            *feature == AccountPath::Login && !matches!(rule, PathRule::Absent)
        };
        if file.by != By::Folder || !paths.iter().any(keeps_login) {
            return Err(fail(
                ".sign_in is for an agent whose account is a folder with a login file".into(),
            ));
        }
    }
    let new_account = file.new.map(|new| {
        let in_place = |at: &str, text: &str| {
            template(text, &declared, Side::Default, file.by)
                .map_err(|why| fail(format!(".new.{at} {why}")))
        };
        if file.by == By::None || file.sign_in.is_some() {
            return Err(fail(".new is for an agent that keeps accounts and signs one in on its own screen alone".into()));
        }
        if new.types.as_ref().is_some_and(|typed| !typed.starts_with('/') || typed.chars().any(|c| c.is_whitespace() || c.is_control())) {
            return Err(fail(".new.types is one slash command".into()));
        }
        Ok(NewAccountRule {
            below: new.below.map(|text| in_place("below", &text)).transpose()?,
            types: new.types,
            port: new.port.map(|port| {
                Ok::<_, String>(PortRule { file: in_place("port.file", &port.file)?, key: port.key })
            }).transpose()?,
        })
    }).transpose()?;
    if let Some(SharedRule { whole, each }) = &file.shared {
        let plain = |name: &String| {
            name.starts_with(|c: char| c.is_ascii_alphanumeric())
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        };
        if file.by != By::Folder || !whole.iter().chain(each).all(plain) {
            return Err(fail(
                ".shared names files and folders of an account that is a folder".into(),
            ));
        }
    }
    if file.by != By::Folder && !(file.set.is_empty() && file.arguments.is_empty()) {
        return Err(fail(
            ".set and .arguments are for an account that is a folder".into(),
        ));
    }
    for (name, value) in &file.set {
        let known = vars.iter().any(|var: &AccountVar| var.name == *name);
        if known || !valid_variable(name) || reserved_variable(name) || value.is_empty() {
            return Err(fail(format!(
                ".set: {name:?} is not another variable of the agent's own with a value"
            )));
        }
    }
    for word in &file.arguments {
        let plain = word.strip_suffix(ACCOUNT_PART).unwrap_or(word);
        let ok = plain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '='));
        if word.is_empty() || !ok {
            return Err(fail(format!(
                ".arguments: {word:?} is not a plain word, or one that ends in {ACCOUNT_PART}"
            )));
        }
    }
    Ok(AccountRule {
        by: file.by,
        set: file.set.into_iter().collect(),
        arguments: file.arguments,
        reason: file.reason,
        vars,
        paths,
        mcp_format,
        folder_trust_format,
        forbid,
        login,
        sign_in: file.sign_in,
        new_account,
        shared: file.shared,
    })
}

/// Whether `pointer` is a JSON pointer a definition may name: at most eight
/// parts and 256 bytes.
fn is_pointer(pointer: &str) -> bool {
    pointer.starts_with('/')
        && pointer.len() <= 256
        && pointer.split('/').count() <= 9
        && !pointer.chars().any(char::is_control)
        && pointer
            .split('~')
            .skip(1)
            .all(|part| part.starts_with(['0', '1']))
}

fn check_account_sign_in(rule: &SignInRule) -> Result<(), String> {
    let plain = |word: &String| {
        !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let here = rule.run.iter().map(|run| ("", run));
    for (at, run) in here.chain([(".elsewhere", &rule.elsewhere.run)]) {
        if run.is_empty() || run.len() > 8 || !run.iter().all(plain) {
            return Err(format!("{at}.run is 1 to 8 plain arguments"));
        }
    }
    if rule.elsewhere.pasted_code_has.as_deref() == Some("") {
        return Err(".elsewhere.pasted_code_has is empty".into());
    }
    if !rule.without.iter().all(|name| valid_variable(name)) {
        return Err(".without names variables".into());
    }
    let WhoRule { id, name, claims } = &rule.who;
    let mut pointers = id.iter().chain(claims).chain([name]);
    if id.is_empty() || id.len() > 4 || !pointers.all(|pointer| is_pointer(pointer)) {
        return Err(".who names 1 to 4 JSON pointers in id, one in name and one in claims".into());
    }
    let mut read = id
        .iter()
        .chain([name])
        .map(|pointer| pointer.starts_with("/*/"));
    if read
        .next()
        .is_some_and(|first| read.any(|other| other != first))
    {
        return Err(".who reads id and name in one place: all of them under /*/ or none".into());
    }
    Ok(())
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Side {
    /// What the built-in default profile reads: no account.
    Default,
    /// What another profile reads: its account.
    Profile,
}

/// Read one place: `~`, `{account}` or `{NAME}` (a declared variable), then
/// `/` and folder names. `declared` is each variable with whether it has a
/// default; the variables' own templates name none.
fn template(
    text: &str,
    declared: &[(String, bool)],
    side: Side,
    by: By,
) -> Result<Template, String> {
    let mut words = text.split('/');
    let head = words.next().unwrap_or_default();
    let base = if head == "~" {
        Base::Home
    } else if head == ACCOUNT_PART {
        if side == Side::Default || by != By::Folder {
            return Err(format!(
                "{text:?} starts at {ACCOUNT_PART}, which only a folder account's profile has"
            ));
        }
        Base::Account
    } else if let Some(var) = head
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    {
        match declared.iter().find(|(name, _)| name == var) {
            None => return Err(format!("{text:?} names {head}, which .vars does not")),
            Some((_, false)) if side == Side::Default => {
                return Err(format!(
                    "{text:?} names {head}, which has no default for the default profile"
                ));
            }
            Some(_) => Base::Var(var.to_owned()),
        }
    } else {
        return Err(format!(
            "{text:?} does not start at ~, {ACCOUNT_PART} or a variable of .vars"
        ));
    };
    let parts: Vec<String> = words.map(str::to_owned).collect();
    for part in &parts {
        if part == ACCOUNT_PART {
            if side == Side::Default || by != By::Name {
                return Err(format!(
                    "{text:?} sets {ACCOUNT_PART} into a folder, which only a named account's profile does"
                ));
            }
            continue;
        }
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.contains(['\\', '{', '}', ':'])
            || part.chars().any(char::is_control)
        {
            return Err(format!("{text:?} holds a folder name that is not plain"));
        }
    }
    Ok(Template { base, parts })
}

/// An environment variable's name as a definition or a profile writes it:
/// a letter or `_`, then letters, digits and `_`, at most 256 bytes.
pub fn valid_variable(name: &str) -> bool {
    (1..=256).contains(&name.len())
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// A variable no definition or profile moves: the home itself and Hide's own.
pub fn reserved_variable(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper == "HOME" || upper == "USERPROFILE" || upper.starts_with("HIDE_")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `build.rs` reads every built-in file through `read`, so a refusal
    /// here is the build failing on that file.
    #[test]
    fn a_built_in_file_whose_home_leaves_the_home_folder_is_refused_by_the_read_the_build_runs() {
        let text = "schema = 1\nid = \"x\"\nname = \"X\"\nexecutables = [\"x\"]\nhome = \"~/../x\"\nhooks = \"none\"\n";
        let error = read("x.toml", text, Origin::Builtin).unwrap_err();
        assert_eq!(
            error,
            "x.toml: home \"~/../x\" is not a folder under the home folder, written ~/<folder>"
        );
        let fine = text.replace("~/../x", "~/.x");
        assert_eq!(
            read("x.toml", &fine, Origin::Builtin).unwrap().home,
            Some(vec![".x".to_owned()])
        );
    }

    /// A row the core cannot find on the screen is refused at the build:
    /// one with no marker to find it by, one that does not name its place,
    /// a choice's label outside a question, keys that move the highlight
    /// in a way its row count cannot follow, a plan's approving row named
    /// by words on a screen with no row to read them on, or a permission
    /// that does not say where its dialog draws the command.
    #[test]
    fn an_answer_row_the_core_cannot_follow_is_refused_by_the_read_the_build_runs() {
        let file = |answer: &str| {
            format!(
                "schema = 1\nid = \"x\"\nname = \"X\"\nexecutables = [\"x\"]\nhooks = \"none\"\n[answer]\n{answer}"
            )
        };
        let read_answer = |answer: &str| read("x.toml", &file(answer), Origin::Builtin);
        assert_eq!(
            read_answer("question = { down = \"down\", pick = \"enter\", row = \"{n}.\" }\n")
                .unwrap_err(),
            "x.toml: answer.question.row needs answer.marker"
        );
        for refused in [
            "marker = \"❯\"\nquestion = { down = \"down\", pick = \"enter\", row = \"1.\" }\n",
            "marker = \"❯\"\npermission = { allow = [\"enter\"], deny = [\"esc\"], row = \"{label}\" }\n",
            "marker = \"❯\"\npermission = { allow = [\"enter\"], allow_always = [\"right\", \"enter\"], deny = [\"esc\"], row = \"{n}.\" }\n",
            "marker = \"❯\"\nplan_approval = { approve = [\"down\", \"enter\"], keep_planning = [\"esc\"], approve_label = \"Yes\" }\n",
            "marker = \"❯\"\npermission = { allow = [\"enter\"], deny = [\"esc\"], row = \"{n}.\" }\n",
            "marker = \"❯\"\npermission = { allow = [\"enter\"], deny = [\"esc\"], row = \"{n}.\", command = { title = \" \", separator = \"╌\" } }\n",
            "marker = \"❯\"\npermission = { allow = [\"enter\"], deny = [\"esc\"], row = \"{n}.\", command = { title = \"Run\", separator = \"╌\", prompt = \"$ \" } }\n",
            "marker = \"❯\"\npermission = { allow = [\"enter\"], deny = [\"esc\"], row = \"{n}.\", by_hook = true }\n",
            "marker = \"❯\"\npermission = { allow = [\"enter\"], deny = [\"esc\"], row = \"{n}.\", command = { title = \"Bash command\" } }\n",
            "marker = \"❯\"\npermission = { allow = [\"enter\"], deny = [\"esc\"], row = \"{n}.\", command = { title = \"Bash command\", separator = \" \" } }\n",
            "plan_approval = { approve = [\"a\"], keep_planning = [\"s\"], approve_label = \"Yes\" }\n",
            "marker = \"❯\"\nplan_approval = { approve = [\"down\", \"enter\"], keep_planning = [\"esc\"], row = \"{n}.\", approve_label = \" \" }\n",
        ] {
            assert!(read_answer(refused).is_err(), "{refused}");
        }
        let answer = read_answer(
            "marker = \"❯\"\nquestion = { down = \"down\", pick = \"enter\", row = \"○ {label}\" }\n",
        )
        .unwrap()
        .answer
        .unwrap();
        assert_eq!(answer.marker.as_deref(), Some("❯"));
    }

    /// An agent whose records prove the devices its wait is on proves their
    /// ends too, so a built-in file that says `wake_devices` without
    /// `background_ends` is refused at the build.
    #[test]
    fn a_session_that_proves_devices_without_their_ends_is_refused_by_the_read_the_build_runs() {
        let file = |session: &str| {
            format!(
                "schema = 1\nid = \"x\"\nname = \"X\"\nexecutables = [\"x\"]\nhooks = \"none\"\n[session]\njsonl = true\nturns = true\ntool_failures = true\nnative_proof = false\nproof_reference = \"path\"\nreports_path = false\n{session}"
            )
        };
        assert_eq!(
            read("x.toml", &file("wake_devices = true\n"), Origin::Builtin).unwrap_err(),
            "x.toml: session.wake_devices proves the ends it waits on, so it needs session.background_ends"
        );
        for fine in [
            "wake_devices = true\nbackground_ends = true\n",
            "background_ends = true\n",
            "",
        ] {
            assert!(
                read("x.toml", &file(fine), Origin::Builtin).is_ok(),
                "{fine}"
            );
        }
    }

    /// `[desk] left_out` names commands as typed after `/`, at most a name
    /// and one argument, and only a built-in file may set it.
    #[test]
    fn a_desk_table_names_commands_and_is_the_built_in_files_alone() {
        let file = |desk: &str| {
            format!(
                "schema = 1\nid = \"x\"\nname = \"X\"\nexecutables = [\"x\"]\nhooks = \"none\"\n[desk]\n{desk}"
            )
        };
        let desk = read(
            "x.toml",
            &file("left_out = [\"logout\", \"session delete\"]\n"),
            Origin::Builtin,
        )
        .unwrap()
        .desk
        .unwrap();
        assert_eq!(desk.left_out, ["logout", "session delete"]);
        let restart = read(
            "x.toml",
            &file("restart = [\"clear\", \"new\"]\n"),
            Origin::Builtin,
        )
        .unwrap()
        .desk
        .unwrap();
        assert_eq!(restart.restart, ["clear", "new"]);
        for refused in [
            "restart = [\"/clear\"]\n",
            "restart = [\"session new\"]\n",
            "left_out = [\"/logout\"]\n",
            "left_out = [\"\"]\n",
            "left_out = [\"a b c\"]\n",
            "left_out = [\"Logout\"]\n",
            "left_out = [\"a  b\"]\n",
            "ask = true\n",
        ] {
            assert!(
                read("x.toml", &file(refused), Origin::Builtin).is_err(),
                "{refused}"
            );
        }
        assert_eq!(
            read("x.toml", &file("left_out = [\"logout\"]\n"), Origin::User).unwrap_err(),
            "x.toml: desk is for the built-in agents' files"
        );
    }

    /// `[switch]` is one line per slot naming its value, an effort line
    /// takes the file's efforts, and only a built-in file may set it.
    #[test]
    fn a_switch_table_names_one_line_per_slot_and_is_the_built_in_files_alone() {
        let file = |efforts: &str, switch: &str| {
            format!(
                "schema = 1\nid = \"x\"\nname = \"X\"\nexecutables = [\"x\"]\nhooks = \"none\"\n{efforts}[switch]\n{switch}"
            )
        };
        const EFFORTS: &str = "efforts = [\"low\", \"x-high\"]\n";
        let switch = read(
            "x.toml",
            &file(
                EFFORTS,
                "model = \"/model {model}\"\neffort = \"/model {model} {effort}\"\n",
            ),
            Origin::Builtin,
        )
        .unwrap()
        .switch
        .unwrap();
        assert_eq!(switch.efforts, ["low", "x-high"]);
        for (efforts, refused) in [
            ("effort_in_model = true\n", "model = \"/model {model}\"\n"),
            ("", "model = \"/model\"\n"),
            ("", "model = \"/model {model} {effort}\"\n"),
            ("", "model = \"/model {name}\"\n"),
            ("", "model = \"/model {model}\\n\"\n"),
            ("", "effort = \"/effort {effort}\"\n"),
            (EFFORTS, "model = \"/model {model}\"\n"),
            ("", "efforts = [\"low\"]\n"),
            ("efforts = [\"Low\"]\n", "effort = \"/effort {effort}\"\n"),
            (EFFORTS, "effort = \"/effort\"\n"),
            ("", "model_resets_effort = true\n"),
            ("", "ask = true\n"),
        ] {
            assert!(
                read("x.toml", &file(efforts, refused), Origin::Builtin).is_err(),
                "{efforts}{refused}"
            );
        }
        assert_eq!(
            read(
                "x.toml",
                "schema = 1\nid = \"x\"\n[switch]\nmodel = \"/model {model}\"\n",
                Origin::User
            )
            .unwrap_err(),
            "x.toml: switch is for the built-in agents' files"
        );
    }

    /// The tables that say how Hide starts an agent and reads its sessions
    /// are written whole: a field left out, misspelled or in the wrong form
    /// fails the read the build runs, and none is an operator's to set.
    #[test]
    fn a_launch_or_a_session_table_is_whole_or_fails_the_read_the_build_runs() {
        const LAUNCH: &str = "[launch]\nmodel = [\"--model\", \"{}\"]\neffort = []\nfull_access = [[\"--yes\"]]\nprompt = [\"--\"]\nfork = [\"--fork\", \"{session}\"]\nquit = { key = \"ctrl+c\", again = \"again\" }\nsleeps_without_session = false\nresume_reports_session = true\nbrief_after_session = false\nturn_takes_brief = false\nprompt_hook_records = false\none_paste = \"every\"\n";
        const SESSION: &str = "[session]\njsonl = true\nturns = true\ntool_failures = true\nnative_proof = true\nproof_reference = \"id\"\nreports_path = false\n";
        let builtin = |rest: &str| {
            let head =
                "schema = 1\nid = \"x\"\nname = \"X\"\nexecutables = [\"x\"]\nhooks = \"none\"\n";
            read("x.toml", &format!("{head}{rest}"), Origin::Builtin)
        };
        for whole in [LAUNCH, SESSION] {
            builtin(whole).unwrap();
            for line in whole.lines().skip(1) {
                let field = line.split(' ').next().unwrap();
                let without = whole.replace(&format!("{line}\n"), "");
                assert!(builtin(&without).is_err(), "{field} left out");
                let misspelled = whole.replace(line, &format!("x{line}"));
                assert!(builtin(&misspelled).is_err(), "{field} misspelled");
            }
        }
        for (right, wrong) in [
            ("[\"--model\", \"{}\"]", "[\"--model\"]"),
            ("effort = []", "effort = [\"--effort\", \"{}\"]"),
            ("[[\"--yes\"]]", "true"),
            ("[[\"--yes\"]]", "[[\"yes\"]]"),
            ("[[\"--yes\"]]", "[]"),
            ("[\"--\"]", "[]"),
            ("\"{session}\"", "\"session\""),
            ("ctrl+c", "ctrl+d"),
            ("\"every\"", "\"macos\""),
            // A choice goes by an option or by one variable of Hide's.
            (
                "[\"--model\", \"{}\"]",
                "[\"--model\", \"HIDE_X_MODEL={}\"]",
            ),
            (
                "[\"--model\", \"{}\"]",
                "[\"HIDE_X_MODEL={}\", \"--model\"]",
            ),
            ("[\"--model\", \"{}\"]", "[\"X_MODEL={}\"]"),
            ("[\"--model\", \"{}\"]", "[\"HIDE_X_MODEL\"]"),
        ] {
            let text = LAUNCH.replacen(right, wrong, 1);
            assert_ne!(text, LAUNCH, "{right}");
            assert!(builtin(&text).is_err(), "{wrong}");
        }
        let variable = LAUNCH.replace("[\"--model\", \"{}\"]", "[\"HIDE_X_MODEL={}\"]");
        assert_eq!(
            builtin(&variable).unwrap().launch.unwrap().model,
            ["HIDE_X_MODEL={}"]
        );
        // Its prompt then goes by a file one more variable names.
        let file = |text: &str, name: &str| {
            builtin(&text.replace("fork =", &format!("prompt_file = \"{name}\"\nfork =")))
        };
        file(&variable, "HIDE_X_PROMPT_FILE").unwrap();
        assert!(file(&variable, "X_PROMPT_FILE").is_err());
        assert!(file(LAUNCH, "HIDE_X_PROMPT_FILE").is_err());
        // A fork by typed commands: one makes it, and one before that takes
        // the conversation the words did not open.
        let typed = |fork: &str, commands: &str, reports: bool| {
            builtin(
                &LAUNCH
                    .replace(
                        "fork = [\"--fork\", \"{session}\"]",
                        &format!("fork = {fork}\nfork_typed = {commands}"),
                    )
                    .replace(
                        "reports_session = true",
                        &format!("reports_session = {reports}"),
                    ),
            )
        };
        let resumed = "[\"--resume\", \"{session}\"]";
        let takes = "[\"/resume {session}\", \"/branch\"]";
        typed(resumed, "[\"/fork\"]", false).unwrap();
        typed("[]", takes, true).unwrap();
        // Or a start opens on the copy, by one variable of Hide's.
        let named = "[\"HIDE_X_FORK={session}\"]";
        typed(named, "[]", false).unwrap();
        for (fork, commands, reports) in [
            ("[]", "[\"/fork\"]", true),
            (named, "[\"/fork\"]", true),
            ("[\"HIDE_X_FORK={session}\", \"--new\"]", "[]", true),
            (resumed, takes, true),
            ("[]", takes, false),
            ("[]", "[\"/resume\", \"/branch\"]", true),
            ("[]", "[\"/resume {session}\", \"branch\"]", true),
            ("[]", "[\"/a {session}\", \"/b {session}\", \"/c\"]", true),
        ] {
            assert!(typed(fork, commands, reports).is_err(), "{fork} {commands}");
        }
        assert!(builtin(&SESSION.replace("\"id\"", "\"file\"")).is_err());
        assert!(builtin("[input]\narrow_after = \"linux\"\n").is_err());
        assert!(builtin("[find]\nopen = [\"f3\"]\n").is_ok());
        assert!(builtin("[find]\nopen = []\n").is_err());
        assert!(builtin("[find]\nopen = [\"/\"]\nalready_open = { keys = [\"/\"] }\n").is_err());
        for table in [
            LAUNCH,
            // Not whole, and still told where it may not stand.
            "[launch]\nmodel = []\n",
            "[session]\nwake_devices = true\n",
            "[sign_in]\nrun = \"x\"\n",
            "[find]\nopen = [\"f3\"]\n",
            "[input]\nfocus_report = true\n",
            "efforts = [\"low\"]\n",
            "effort_in_model = true\n",
            "title_command = \"/name\"\n",
            "price_provider = \"openai\"\n",
        ] {
            let field = table
                .trim_start_matches('[')
                .split([']', ' '])
                .next()
                .unwrap();
            assert_eq!(
                read(
                    "x.toml",
                    &format!("schema = 1\nid = \"x\"\n{table}"),
                    Origin::User
                )
                .unwrap_err(),
                format!("x.toml: {field} is for the built-in agents' files")
            );
        }
    }

    /// `[shared]` says how the process is known and the account's `process`
    /// which file names it, one never without the other, and only a built-in
    /// file may set the table.
    #[test]
    fn a_shared_table_comes_with_the_file_of_its_process_and_is_the_built_in_files_alone() {
        let written = |process: &str, shared: &str| {
            let places = ["hooks", "hook_trust", "plugins", "skills", "folder_trust"]
                .into_iter()
                .chain(["sessions", "login", "state", "usage", "mcp"])
                .map(|place| format!("{place} = false\n"))
                .collect::<String>();
            format!(
                "schema = 1\nid = \"x\"\nname = \"X\"\nexecutables = [\"x\"]\nhooks = \"none\"\n{shared}\
                 [account]\nby = \"folder\"\n\
                 [account.vars]\nX_HOME = {{ default = \"~/.x\", profile = \"{{account}}\" }}\n\
                 [account.paths]\n{places}{process}"
            )
        };
        let place = "process = \"{X_HOME}/run/server.lock\"\n";
        let file = |shared: &str| written(place, &format!("[shared]\n{shared}"));
        let good = "module = 'x_cli.main'\n";
        let shared = read("x.toml", &file(good), Origin::Builtin)
            .unwrap()
            .shared
            .unwrap();
        assert_eq!(shared.module.as_deref(), Some("x_cli.main"));
        assert!(read("x.toml", &file(""), Origin::Builtin).is_ok());
        assert!(read("x.toml", &written("", ""), Origin::Builtin).is_ok());
        for refused in [
            file("module = 'x; import os'\n"),
            file("module = ''\n"),
            written(place, ""),
            written("", "[shared]\n"),
        ] {
            assert!(
                read("x.toml", &refused, Origin::Builtin).is_err(),
                "{refused}"
            );
        }
        assert_eq!(
            read("x.toml", &file(good), Origin::User).unwrap_err(),
            "x.toml: shared is for the built-in agents' files"
        );
    }

    /// `[interrupt]` names one to four engine keys, and only a built-in file
    /// may set it.
    #[test]
    fn an_interrupt_table_names_engine_keys_and_is_the_built_in_files_alone() {
        let file = |interrupt: &str| {
            format!(
                "schema = 1\nid = \"x\"\nname = \"X\"\nexecutables = [\"x\"]\nhooks = \"none\"\n[interrupt]\n{interrupt}"
            )
        };
        let interrupt = read(
            "x.toml",
            &file("keys = [\"esc\", \"esc\"]\n"),
            Origin::Builtin,
        )
        .unwrap()
        .interrupt
        .unwrap();
        assert_eq!(interrupt.keys, ["esc", "esc"]);
        assert!(read("x.toml", &file("keys = [\"ctrl-c\"]\n"), Origin::Builtin).is_ok());
        for refused in [
            "keys = []\n",
            "keys = [\"escape\"]\n",
            "keys = [\"enter\"]\n",
            "keys = [\"x\"]\n",
            "keys = [\"esc\", \"esc\", \"esc\", \"esc\", \"esc\"]\n",
            "keys = [\"esc\"]\nnow = true\n",
        ] {
            assert!(
                read("x.toml", &file(refused), Origin::Builtin).is_err(),
                "{refused}"
            );
        }
        assert_eq!(
            read("x.toml", &file("keys = [\"esc\"]\n"), Origin::User).unwrap_err(),
            "x.toml: interrupt is for the built-in agents' files"
        );
    }
}
