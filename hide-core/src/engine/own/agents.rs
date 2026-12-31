//! The agents the core's own engine runs (PRD engine-bundle-3-core-owns
//! D-16, D-17, D-18): which agent a pane runs, under what name and session,
//! and the state its screen shows.
//!
//! A pane runs an agent the engine started in it (a spawn, a wake, a fork, a
//! resume), or one the operator typed into its shell, which the engine knows
//! by the program in the pane's foreground matched against the agent
//! definitions' `executables`. The pane's holder says what runs there and
//! what the screen rules read, whenever it changes ([`PaneFacts`]); the
//! engine never reads a screen on a timer. The agent ends when its program
//! leaves the foreground.
//!
//! An explicit program lifecycle report naming the recognized agent takes
//! priority over screen inference: idle after startup work is not done.
//! Without one, the state is what the screen rules read: working, waiting on the operator
//! (blocked), or at rest, and at rest after working is a finished turn
//! (`done`, with the sequence it finished at). A screen no rule matches is
//! at rest. The core lays the agent's
//! hook and session file over this ([`crate::agent_state`]), so the screen
//! fills only what they do not report (D-18). An agent whose screen cannot be
//! read, with no rules or a holder that cannot run them, is `unknown`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use hide_agent_adapter::definition::{Asks, Catalog, Definition, Screen, Source};
use hide_agent_hooks::hook_request::ExecProcess;
use hide_node_link::holders::{
    ForegroundProgram, HolderError, PaneFacts, ProgramState, RuleSet, ScreenRead, ScreenRules,
    ScreenState,
};

use super::shell_line::stripped_title;
use crate::engine::answers::{PaneSessionKind, Readiness};
use crate::session_sync::NotResumed;

/// How long a start the engine typed may take to show its program in the
/// pane's foreground before it is taken as a start that did not happen, and
/// to settle before it ends unsettled: the deadline of a start,
/// counted from the start ([`Live::started`]) and moved by nothing.
pub(super) const START_DEADLINE: std::time::Duration = crate::agent_start::AGENT_START_DEADLINE;

/// How long after its start an agent the engine started is first taken as
/// taking input: Herdr's `AGENT_START_SETTLE_DELAY`. A program in the
/// foreground has not drawn its screen yet, and a screen no rule matches
/// reads at rest, so a start read sooner would be typed into a program that
/// has not asked for input. The time alone does not say the program reads
/// keys yet: a start whose program still leaves the terminal editing lines
/// is pending until its deadline ([`Live::line_editing`]). Counted from
/// [`Live::settles_from`], which the start's program taking the keys and an
/// answered question restart; the deadline is a clock of its own.
pub(super) const START_SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

/// The agent definitions the engine starts and recognizes agents by: the
/// built-in ones until the core hands in a read of the operator's folder
/// (`Engine::set_agent_definitions`).
pub(super) struct Definitions(Mutex<Arc<Catalog>>);

impl Definitions {
    pub(super) fn new(catalog: Arc<Catalog>) -> Self {
        Self(Mutex::new(catalog))
    }

    pub(super) fn get(&self) -> Arc<Catalog> {
        Arc::clone(&self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn set(&self, catalog: Arc<Catalog>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = catalog;
    }
}

/// The definition a caller's kind names: its id or one of its other
/// spellings (`claude`).
pub(super) fn definition<'c>(catalog: &'c Catalog, kind: &str) -> Option<&'c Definition> {
    hide_agent_adapter::definition::find(&catalog.definitions, kind)
}

/// The definition of `program`, by the one reading of a program's name.
fn recognized<'c>(catalog: &'c Catalog, program: &ForegroundProgram) -> Option<&'c Definition> {
    hide_agent_adapter::definition::run_as(
        &catalog.definitions,
        &program.name,
        program.package.as_deref(),
    )
}

/// The name the core knows an agent kind by: the adapter's engine kind for
/// an agent with Hide's own features (`claude`), the definition's id for any
/// other.
pub(super) fn kind_name(definition: &Definition) -> String {
    std::iter::once(&definition.id)
        .chain(&definition.aliases)
        .find_map(|name| hide_agent_adapter::builtin_adapter(name))
        .map_or_else(
            || definition.id.clone(),
            |adapter| adapter.engine_kind.to_owned(),
        )
}

/// Whether an agent kept under `held` (its definition's id) is the one a
/// report of the `reported` agent speaks for: that agent itself, or a copy
/// of it (`based_on`), which runs on its hooks.
pub(super) fn speaks_for(catalog: &Catalog, held: &str, reported: &str) -> bool {
    held == reported || definition(catalog, held).is_some_and(|held| held.runtime_id() == reported)
}

/// The definition of the program in `facts`' foreground, when one names it.
pub(super) fn foreground_definition<'c>(
    catalog: &'c Catalog,
    facts: &PaneFacts,
) -> Option<&'c Definition> {
    recognized(catalog, facts.foreground.as_ref()?)
}

/// The rule sets for `definition`'s screen, the operator's first and then
/// the built-in one it replaced (D-20), each as its holder reads it; `None`
/// for an agent with no screen rules.
pub(super) fn screen_rules(definition: &Definition) -> Option<ScreenRules> {
    let mut sets = Vec::new();
    let mut push = |rules: &hide_screen_rules::Rules, source: &Source| {
        let source = match source {
            Source::Builtin => "built-in".to_owned(),
            Source::User(file) => file.clone(),
        };
        match serde_json::to_string(rules.manifest()) {
            Ok(manifest) => sets.push(RuleSet {
                source,
                version: rules.version().to_string(),
                min_engine_version: rules.min_engine_version(),
                manifest,
            }),
            // A manifest serializes to what it read; a set that does not is
            // left out, and the holder reads with the next one.
            Err(error) => crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "agent.rules_not_serialized",
                "agent": definition.id,
                "source": source,
                "error": error.to_string(),
            })),
        }
    };
    for screen in screen_definitions(definition) {
        push(&screen.rules, &screen.source);
    }
    (!sets.is_empty()).then(|| ScreenRules {
        agent: definition.id.clone(),
        sets,
    })
}

/// The built-in rules stand behind the operator's for an older holder.
fn screen_definitions(definition: &Definition) -> impl Iterator<Item = &Screen> {
    let fallback = definition.screen.as_ref().and_then(|screen| {
        if screen.source == Source::Builtin {
            return None;
        }
        let base = definition.based_on.as_deref().unwrap_or(&definition.id);
        hide_agent_adapter::definition::builtin(base)?
            .screen
            .as_ref()
    });
    definition.screen.iter().chain(fallback)
}

/// The holder names the rule it matched. Where both rule sets give that id
/// a meaning, only infer a blocker if neither declares a visible prompt.
fn inferred_screen_blocker(screen: &ScreenRead, definition: Option<&Definition>) -> bool {
    let ScreenRead::Read {
        state: ScreenState::Blocked,
        rule: Some(id),
    } = screen
    else {
        return false;
    };
    let mut matching = definition
        .into_iter()
        .flat_map(screen_definitions)
        .flat_map(|screen| screen.rules.rules())
        .filter(|rule| rule.id == *id && rule.state == Some(hide_screen_rules::State::Blocked));
    matching.next().is_some_and(|rule| !rule.visible_blocker)
        && matching.all(|rule| !rule.visible_blocker)
}

/// The words a start or resume of `definition` types: its program, then
/// `--no-daemon` when `definition` runs on Codex with the shared daemon
/// (`codex_launch::start_arguments`, following `based_on` through
/// `definition.runtime_id()`), then its `[start]` arguments and the caller's,
/// the program named as [`named_by_file`] says. Every start and restore
/// passes through here so no Codex path can omit `--no-daemon`.
pub(super) fn start_argv(
    definition: &Definition,
    file: Option<&crate::engine::StartProgram>,
    codex_daemon: crate::codex_launch::CodexDaemon,
    args: Vec<String>,
) -> Result<Vec<String>, String> {
    let program = definition
        .executables
        .first()
        .ok_or_else(|| format!("the {} definition names no program", definition.id))?;
    let args = crate::codex_launch::start_arguments(
        definition.runtime_id(),
        codex_daemon,
        definition.start_args.iter().cloned().chain(args).collect(),
    )?;
    Ok(named_by_file(
        std::iter::once(program.clone()).chain(args).collect(),
        file,
    ))
}

/// `argv`, a start's words, with what `definition` adds when they resume a
/// conversation in `carried` (`[resume.carried]`), before any `--`. An option
/// the start already gives a JSON object keeps it, joined with this one,
/// since a CLI may read only the last of two; one given anything else, such
/// as a file the operator named in their own options, is left as it is, and
/// the agent then asks as it would without Hide.
pub(super) fn with_carried(
    definition: &Definition,
    mut argv: Vec<String>,
    carried: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    type Object = serde_json::Map<String, serde_json::Value>;
    let Some(hide_agent_adapter::definition::Carried { option, json }) = &definition.resume_carried
    else {
        return argv;
    };
    if !resumed_in(definition, &argv).is_some_and(|session| carried.contains(&session)) {
        return argv;
    }
    let Ok(serde_json::Value::Object(adds)) = serde_json::to_value(json) else {
        return argv;
    };
    let end = argv
        .iter()
        .position(|word| word == "--")
        .unwrap_or(argv.len());
    let Some(at) = argv[..end].iter().rposition(|word| word == option) else {
        let value = serde_json::Value::Object(adds).to_string();
        argv.insert(end, value);
        argv.insert(end, option.clone());
        return argv;
    };
    let Some(mut given) = argv
        .get(at + 1)
        .and_then(|value| serde_json::from_str::<Object>(value).ok())
    else {
        return argv;
    };
    for (key, value) in adds {
        match (given.get_mut(&key), value) {
            (Some(serde_json::Value::Object(held)), serde_json::Value::Object(value)) => {
                held.extend(value);
            }
            (_, value) => {
                given.insert(key, value);
            }
        }
    }
    argv[at + 1] = serde_json::Value::Object(given).to_string();
    argv
}

/// `argv` with its program, its first word, replaced by the file `file`
/// names and the words before its arguments, when the node read that file
/// for this program's name (`AgentLaunch::program`,
/// `start_prompt::start_program`); else `argv` as it is, the program named
/// by its name. On Windows PowerShell finds npm's `.ps1` by the name, and
/// Windows PowerShell 5.1 drops the quotes inside an argument it hands on.
pub(super) fn named_by_file(
    argv: Vec<String>,
    file: Option<&crate::engine::StartProgram>,
) -> Vec<String> {
    match (argv.split_first(), file) {
        (Some((program, args)), Some(file)) if file.name.eq_ignore_ascii_case(program) => {
            std::iter::once(file.program.clone())
                .chain(file.leading.iter().cloned())
                .chain(args.iter().cloned())
                .collect()
        }
        _ => argv,
    }
}

/// The arguments a resume of `definition` passes to its program: its
/// `[resume] session` with `session` in place, or its `[resume] last` when
/// the session is not known; `None` when it resumes neither way. Callers
/// turn these into a command line through [`start_argv`] so `[start]` and
/// Codex `--no-daemon` rules apply uniformly.
pub(super) fn resume_args(definition: &Definition, session: Option<&str>) -> Option<Vec<String>> {
    match (session, &definition.resume_session, &definition.resume_last) {
        (Some(session), Some(template), _) => Some(
            template
                .iter()
                .map(|word| word.replace("{session}", session))
                .collect(),
        ),
        (_, _, Some(last)) => Some(last.clone()),
        _ => None,
    }
}

#[cfg(test)]
fn resume_argv(definition: &Definition, session: Option<&str>) -> Option<Vec<String>> {
    let args = resume_args(definition, session)?;
    start_argv(
        definition,
        None,
        crate::codex_launch::CodexDaemon::Unsupported,
        args,
    )
    .ok()
}

/// The session a program's arguments resume, by `definition`'s `[resume]
/// session` selector, before any `--`.
/// The session a start the engine types runs, before its agent says: the
/// one its resume names, so a woken agent names the conversation it resumed
/// at once. Not when an agent whose integration reports its session as a
/// file's path (Pi, omp) resumes by id: an id recorded for a woken omp read
/// as another conversation than the path its registration held, so the
/// registration was refused (`identity_changed`, journey 871294628), and
/// such a session waits for the agent's own report. Resumed by that file's
/// path (Pi's `--session <path>`), the path is the session it reports.
pub(super) fn started_session(definition: &Definition, argv: &[String]) -> Option<String> {
    let session = resumed_in(definition, argv)?;
    let format = hide_agent_adapter::builtin_adapter(definition.runtime_id())
        .and_then(|adapter| adapter.session);
    let reports_path = format.is_some_and(hide_agent_adapter::SessionFormat::reports_session_path);
    // A Windows device's path comes in its own spelling.
    let names_path = hide_platform::path::is_wire_absolute(&session.replace('\\', "/"));
    (!reports_path || names_path).then_some(session)
}

pub(super) fn resumed_in(definition: &Definition, argv: &[String]) -> Option<String> {
    let template = definition.resume_session.as_ref()?;
    let at = template.iter().position(|word| word == "{session}")?;
    let selector = &template[..at];
    let args: Vec<&String> = argv
        .iter()
        .skip(1)
        .take_while(|arg| arg.as_str() != "--")
        .collect();
    // A fork's selector names its source, not the running conversation.
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "--fork" | "--fork-session" | "fork"))
    {
        return None;
    }
    args.windows(selector.len() + 1)
        .find(|window| {
            window[..selector.len()]
                .iter()
                .zip(selector)
                .all(|(arg, word)| *arg == word)
        })
        .map(|window| window[selector.len()].clone())
        .filter(|session| {
            !session.is_empty()
                && session.len() <= 4096
                && !session.starts_with('-')
                && !session.chars().any(char::is_control)
        })
}

/// How a session reference is named: an id Hide's readers take, or else the
/// path of its file.
pub(super) fn session_kind(session: &str) -> PaneSessionKind {
    if hide_session::valid_native_id(session) {
        PaneSessionKind::Id
    } else {
        PaneSessionKind::Path
    }
}

/// The agent a pane runs, or ran when its session was saved.
#[derive(Clone, Debug, Default)]
pub(super) struct PaneAgent {
    /// The definition's id.
    pub(super) kind: String,
    /// The name it was started under, when the engine started it.
    pub(super) name: Option<String>,
    /// Its session, an id or a session file's path, once known.
    pub(super) session: Option<String>,
    /// What it does now; kept in memory only.
    pub(super) live: Live,
}

/// Which run of an agent a pane holds: one number for each record the engine
/// makes of an agent, the same through every state that run passes and never
/// given to another while this process lives. Its state sequence cannot say
/// that, since an agent also changes state while it quits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Run(pub(super) u64);

impl Default for Run {
    fn default() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        Self(MADE.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

/// What an agent does now.
#[derive(Clone, Debug, Default)]
pub(super) struct Live {
    pub(super) run: Run,
    /// When the engine typed its start, until the start settled
    /// ([`PaneAgent::launch_pending`]): the start's deadline runs from here
    /// and nothing moves it, so a program that keeps restarting its settle
    /// still ends its start at [`START_DEADLINE`]: the deadline is kept apart from
    /// the settle, so a restarting settle cannot hold a start open.
    pub(super) started: Option<Instant>,
    /// When the start's settle began ([`START_SETTLE`]): at the start, and
    /// again when its program takes the terminal's keys or its screen's
    /// question is answered, since the program draws its next screen after
    /// either. Kept past the deadline, so a program that took the keys a
    /// moment before it still has its settle before it takes input
    /// ([`PaneAgent::takes_input`]); cleared with [`Self::started`].
    pub(super) settles_from: Option<Instant>,
    /// The start whose not-yet-delivered metadata can still be withdrawn.
    /// Foreground or session evidence invalidates it, even at the same value.
    pub(super) start_claim: Option<Arc<()>>,
    /// A listed name the same attempt can still restore on non-delivery.
    pub(super) start_previous_name: Option<String>,
    /// The start is a restore's resume of an agent that ended with its
    /// holder. A resume the program does not take (its session is gone, it
    /// exits) leaves the pane a shell like one never typed, so it is named
    /// the same way once its start ends without the agent running
    /// ([`PaneAgent::resume_missed`]).
    pub(super) resumed: bool,
    /// Its program is in the pane's foreground.
    pub(super) shown: bool,
    /// Its program's process, as the pane's foreground first named it while
    /// the agent showed: what is looked for once the shell takes the
    /// terminal back ([`Left`]). `None` until a foreground named it (an
    /// agent known by its hook while the system could not say what held the
    /// terminal).
    pub(super) pid: Option<u32>,
    /// The terminal edits lines, as its holder last read it: the program has
    /// not turned that off to read keys, so what is typed waits in the
    /// terminal's line and the Enter that submits it reaches the program as
    /// a line break. Pi 1.0.4 started on a CI runner took more than
    /// [`START_SETTLE`] after its start line to do so, and a brief typed at
    /// that mark sat in its editor, never submitted (nightly 41789009557).
    /// A Windows holder reads it from the pane's console through a helper
    /// (`hide-holder/src/console_input.rs`). `None` where the holder cannot
    /// say (a holder or node built before it could, or a console its helper
    /// could not read), which leaves a start to the settle alone and is
    /// recorded when it settles ([`Applied::settled_unread`]); never read as
    /// reading keys.
    pub(super) line_editing: Option<bool>,
    /// The holder could not say what holds the terminal, so who the agent
    /// is stays as it was and it takes no input until it can: read as the
    /// shell holding it, it would have ended the agent and its session.
    pub(super) foreground_unread: bool,
    /// Its definition declares no screen rules (omp), so its screen never
    /// reads at rest and a start cannot wait for that: it settles on what
    /// the holder can say, its program shown and reading keys, and the
    /// settle. Waiting for a rest that never comes held every omp start
    /// pending to its 120 s deadline (journey 871294628).
    pub(super) rest_unread: bool,
    /// Whether this start's program has shown the screen its definition
    /// names ready for a first input (`Definition::start_ready`): an agent
    /// that reads keys and draws its composer before it can take a line
    /// refuses the Enter that submits one until then, so a brief typed at
    /// the settle would be refused.
    pub(super) ready: StartReady,
    /// What the screen rule its screen last matched asks, as its definition
    /// says (`[[rules]] asks`): the agent's folder trust question, its
    /// sign-in screen or another stop only a person ends; none for any other
    /// screen. Taken from the rule the holder's read already matched, so the
    /// screen is not evaluated again, and kept through a read the holder
    /// could not make. The agent's projection carries it, for the row that
    /// says why the agent stopped.
    pub(super) asks: Option<Asks>,
    /// The conversation it was started to resume has taken no turn here yet
    /// ([`PaneAgent::turn_taken`]), so the notice of a used-up usage limit on
    /// its screen is the one it stopped at before: Codex CLI 0.180.0 draws it
    /// again as the last block (seen 2026-12-29). In another account, or
    /// after the reset, that stops nothing; read as a stop, it held the row
    /// in Needs You and kept every letter from the agent.
    pub(super) unturned: bool,
    pub(super) status: Status,
    /// Blocked by a fallback rule without a visible prompt or a program report.
    pub(super) inferred_blocker: bool,
    /// One more each time its state or blocker evidence changed.
    pub(super) seq: u64,
    /// The sequence its current stop finished work at, while it rests after
    /// working.
    pub(super) completion: Option<u64>,
    /// The processes from the sender of the last hook report of its session
    /// up to the pane's shell, as the kernel named them; none until a report
    /// came with them. What a report of another session is judged by
    /// ([`runs_inside`]).
    pub(super) reporter: Option<Vec<ExecProcess>>,
}

impl PaneAgent {
    /// An agent the engine starts now.
    pub(super) fn started(kind: &str, name: Option<&str>, session: Option<String>) -> Self {
        let unturned = session.is_some();
        Self {
            kind: kind.to_owned(),
            name: name.map(str::to_owned),
            session,
            live: {
                let now = Instant::now();
                Live {
                    started: Some(now),
                    settles_from: Some(now),
                    unturned,
                    ..Live::default()
                }
            },
        }
    }

    /// The agent takes a turn of its own, as its screen or its hook says: a
    /// notice its screen shows from now on is this run's.
    pub(super) fn turn_taken(&mut self) {
        self.live.unturned = false;
    }

    /// An agent of `kind` the pane shows running: a program a definition
    /// names in its foreground, or one whose own integration reported its
    /// session from the pane ([`program_may_run`]).
    pub(super) fn shown(kind: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            live: Live {
                shown: true,
                ..Live::default()
            },
            ..Self::default()
        }
    }

    /// An agent a restore resumes now: a start like [`Self::started`], whose
    /// failure to take is named ([`Self::resume_missed`]).
    pub(super) fn resumed(kind: &str, name: Option<&str>, session: Option<String>) -> Self {
        let mut agent = Self::started(kind, name, session);
        agent.live.resumed = true;
        agent
    }

    /// Whether the agent a restore resumed has had its start end without it
    /// running: its deadline passed with no program shown, or its program
    /// left the foreground before the start settled (`ended`, the pane's
    /// facts just ended the agent, which ends a start at once whatever the
    /// clock says). One that ran past its settle and then ended is an
    /// ordinary agent ending in its pane, which leaves the pane its shell's
    /// alone ([`Left`]), and the core ends its registration as any such. The start's deadline and settle ([`Self::starting`],
    /// [`Live::started`]) decide this, as they decide every start.
    pub(super) fn resume_missed(&self, now: Instant, ended: bool) -> bool {
        self.live.resumed && self.live.started.is_some() && (ended || !self.listed(now))
    }

    /// This agent, which a restore resumed and whose resume was missed
    /// ([`Self::resume_missed`]), as the agent `pane` did not resume.
    pub(super) fn not_resumed(&self, pane: &str) -> NotResumed {
        NotResumed {
            pane_id: pane.to_owned(),
            agent: self.kind.clone(),
            session: self.session.clone(),
            why: if self.live.shown {
                "its program ended before the resume's start settled".to_owned()
            } else {
                "no program showed within the start's deadline after its resume was typed"
                    .to_owned()
            },
        }
    }

    /// Marks the agent's program shown; whether that changed anything.
    fn show(&mut self) -> bool {
        let changed = !self.live.shown;
        self.live.shown = true;
        self.live.start_claim = None;
        self.live.start_previous_name = None;
        changed
    }

    /// Records `program` as the agent's process, the first the pane's
    /// foreground named while it showed: a program the agent runs in the
    /// foreground later (an editor, a wrapper's child) is not the agent.
    fn shown_as(&mut self, program: Option<&ForegroundProgram>) {
        if self.live.pid.is_none() {
            self.live.pid = program.map(|program| program.pid);
        }
    }

    /// Whether the agent runs or is starting: an agent the save names that
    /// no program has shown for since the daemon started is not listed.
    pub(super) fn listed(&self, now: Instant) -> bool {
        self.live.shown || self.starting(now)
    }

    /// Whether the engine typed its start and its program has not shown yet,
    /// within the start's deadline.
    pub(super) fn starting(&self, now: Instant) -> bool {
        !self.live.shown
            && self
                .live
                .started
                .is_some_and(|started| now.duration_since(started) < START_DEADLINE)
    }

    /// Whether the start the engine typed is still pending
    /// (`launch_pending`): until its settle passed and the agent's program
    /// shows and its screen is at rest ([`Self::settled`]). A screen that asks a question (Claude Code's
    /// folder trust) keeps the start pending past its deadline, since what
    /// is typed there answers the question; anything else ends it at the
    /// deadline, however its settle was restarted.
    pub(super) fn launch_pending(&self, now: Instant) -> bool {
        let Some(started) = self.live.started else {
            return false;
        };
        !self.settled(now)
            && ((self.live.shown && self.live.status == Status::Blocked)
                || now.duration_since(started) < START_DEADLINE)
    }

    /// The next moment this agent's pending start can end with nothing the
    /// holder reports changing: its settle, then its deadline. `None` once it
    /// is not pending. Past the settle a start still pending waits on what
    /// the holder reports next (its program reading keys, its screen
    /// resting), which is a change of its own.
    pub(super) fn start_changes_at(&self, now: Instant) -> Option<Instant> {
        let started = self.live.started?;
        if !self.launch_pending(now) {
            return None;
        }
        let deadline = started + START_DEADLINE;
        self.live
            .settles_from
            .map(|from| (from + START_SETTLE).min(deadline))
            .into_iter()
            .chain([deadline])
            .find(|at| *at > now)
    }

    /// Whether the agent's program reads what is typed to it: it shows, the
    /// holder can say what holds the terminal, and the program does not
    /// leave it editing lines. This is not whether its start is pending: a
    /// start ends at its deadline, while a program that never turns line
    /// editing off reads no keys however long ago it started.
    pub(super) fn interactive(&self) -> bool {
        self.live.shown && !self.live.foreground_unread && self.live.line_editing != Some(true)
    }

    /// Whether what is typed to the agent at `now` reaches it: the one
    /// answer every caller asks before it types (a letter, a prompt, a
    /// fork's `/fork`, through [`Self::readiness`]). Its program reads keys
    /// ([`Self::interactive`]), the start the engine typed, if any, is no
    /// longer pending, and the settle since its program last took the keys
    /// or its question was answered has passed, which outlasts the start's
    /// deadline: a retried letter is never typed into a line it still edits,
    /// nor into a screen it is still drawing.
    pub(super) fn takes_input(&self, now: Instant) -> bool {
        self.interactive() && self.settle_passed(now) && !self.launch_pending(now)
    }

    /// What a letter reads of whether the agent takes input at `now`
    /// ([`Self::takes_input`]): launching while its start is pending, ready
    /// when it takes input, and not ready otherwise.
    pub(super) fn readiness(&self, now: Instant) -> Readiness {
        if self.launch_pending(now) {
            Readiness::Launching
        } else if self.takes_input(now) {
            Readiness::Ready
        } else {
            Readiness::NotReady
        }
    }

    /// Whether the settle the start began, or last began again, has passed
    /// by `now`; true for an agent with no start of the engine's.
    fn settle_passed(&self, now: Instant) -> bool {
        self.live
            .settles_from
            .is_none_or(|from| now.duration_since(from) >= START_SETTLE)
    }

    /// Whether the agent's start has settled by `now`: its program reads
    /// keys ([`Self::interactive`]), has shown the screen its definition
    /// names ready, if it names one ([`Live::ready`]), its screen rests, or
    /// cannot be read at rest ([`Live::rest_unread`]), and its settle has
    /// passed ([`Live::settles_from`]).
    fn settled(&self, now: Instant) -> bool {
        self.interactive()
            && self.live.ready != StartReady::Waiting
            && (matches!(self.live.status, Status::Idle | Status::Done) || self.live.rest_unread)
            && self.settle_passed(now)
    }
}

/// Whether a start's program has shown its ready screen ([`Live::ready`]).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum StartReady {
    /// Its definition names no ready screen.
    #[default]
    Unnamed,
    /// Not shown, or shown only before the screen read anything else.
    Waiting,
    /// The screen reads ready, but has read nothing else since the program
    /// showed, so it may still be the last run's screen (a woken agent's
    /// pane shows it until the program draws): taken as ready while it
    /// reads so, and waited for again once it reads anything else.
    Showing,
    /// Shown after the screen read something else since the program
    /// showed; it stays shown however the screen reads next.
    Shown,
}

/// An agent's state, as `agent_status` names it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Status {
    #[default]
    Unknown,
    Idle,
    Working,
    Blocked,
    Done,
}

impl Status {
    /// The screen as the core's turn module takes it, where the engine's
    /// answer leaves it.
    pub(super) fn screen(self) -> crate::agent_state::agent_turn::Screen {
        crate::agent_state::agent_turn::Screen::reported(Some(self.as_str().to_owned()))
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::Done => "done",
        }
    }
}

/// What a pane's holder last said of it, kept in memory only.
#[derive(Clone, Debug, Default)]
pub(super) struct PaneLive {
    pub(super) facts: PaneFacts,
    /// The holder has said something since the pane was started or found.
    pub(super) heard: bool,
    /// The last requested decision: outer None is undecided, Some(None)
    /// explicitly removes rules. A new engine must send its first decision
    /// even for a shell whose holder kept the previous agent's rules.
    pub(super) rules_sent: Option<Option<String>>,
    /// The start with a profile typed here, until its waiter ends it
    /// (`super::attempt`): kept apart from the pane's agent, so recognizing
    /// that agent never ends it.
    pub(super) attempt: Option<super::attempt::Attempt>,
    /// The agent that gave the terminal back to the shell while its process
    /// may still run, until a look at that process says it ended.
    pub(super) left: Option<Left>,
}

/// An agent that showed in a pane and gave its terminal back to the pane's
/// shell: its program ended, or the shell stopped it (Ctrl+Z) or runs it in
/// the background, which the terminal's foreground alone cannot tell
/// apart. Until a look at its process ([`Applied::ask_left`]) says it ended,
/// the pane may still run the agent, so the core ends no registration of it
/// (`ProjectedPane::no_agent`). An agent that shows in the pane again
/// (`fg`) takes its place; it goes with the pane, and is never saved.
#[derive(Clone, Debug)]
pub(super) struct Left {
    pub(super) pid: u32,
    /// The shell's prompt marks when it was last looked for: each new
    /// prompt looks again, so a stopped job ended later (`kill %1`) is seen
    /// at the prompt after.
    prompts: u64,
    /// A look is under way; another waits for the next prompt.
    pub(super) asking: bool,
    /// The looks this prompt made that the node could not answer.
    unanswered: u32,
    /// The node refused the look for good ([`LeftAnswer::Refused`]): no
    /// prompt asks it again, and the pane holds the agent until one shows
    /// there or the pane goes.
    refused: bool,
}

/// What the node answered a look at the process of an agent that left.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LeftAnswer {
    /// Whether the process still runs under the pane's shell.
    Runs(bool),
    /// The node did not answer now (not reached, busy at either end of the
    /// link, not connected, the pane's program still starting, or any
    /// refusal not known to last): asked again a little later, at most
    /// [`LEFT_TRIES`] times a prompt.
    Unanswered,
    /// The node refused the look for good: one that does not know it (an
    /// older node answers `invalid_request` or `unsupported`, a holder too
    /// old `unsupported_holder`), a pane it no longer has or whose program
    /// ended. Asking again would answer the same.
    Refused,
}

impl LeftAnswer {
    /// The answer a node's reply to the look is.
    pub(super) fn of(
        reply: &Result<Option<hide_node_link::holders::HolderProcess>, HolderError>,
    ) -> Self {
        match reply {
            Ok(process) => Self::Runs(process.is_some()),
            Err(HolderError::NoPane { .. }) => Self::Refused,
            Err(HolderError::Refused { code, .. })
                if [
                    hide_node_link::ErrorCode::InvalidRequest.as_str(),
                    hide_node_link::ErrorCode::Unsupported.as_str(),
                    hide_node_link::holders::UNSUPPORTED_HOLDER,
                    hide_node_link::holders::PANE_NOT_RUNNING,
                ]
                .contains(&code.as_str()) =>
            {
                Self::Refused
            }
            Err(HolderError::Refused { .. } | HolderError::Unreachable { .. }) => Self::Unanswered,
        }
    }
}

/// What a look at the process of an agent that left came to
/// ([`PaneLive::left_answered`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LeftLook {
    /// It ended: the pane runs no agent now.
    Gone,
    /// It still runs, or the node could not say [`LEFT_TRIES`] times: the
    /// pane holds it until the shell's next prompt looks again.
    Kept,
    /// The node could not say: look again after this wait
    /// ([`left_retry_wait`] of this prompt's unanswered looks).
    Retry(std::time::Duration),
    /// Look again now: the shell drew a new prompt while the look was under
    /// way.
    Again,
}

/// The most looks one prompt makes at the process of an agent that left
/// while the node does not answer, each bounded by the node's ask wait
/// (15 s) and the next after [`left_retry_wait`]: 21 s of waits, and at most
/// about 80 s with a node that never answers, so a node that answers again
/// soon after a failed look still ends the pane's agent with no key typed
/// there.
pub(super) const LEFT_TRIES: u32 = 4;

/// How long the look after `unanswered` unanswered ones waits: 1, 4, then
/// 16 seconds.
fn left_retry_wait(unanswered: u32) -> std::time::Duration {
    std::time::Duration::from_secs(4u64.saturating_pow(unanswered.saturating_sub(1)))
}

impl PaneLive {
    /// What a look at the process of the agent that left (`pid`) answered:
    /// it runs no more, so the pane runs nothing of it; it still runs under
    /// the pane's shell, looked at again at once when the shell drew a
    /// prompt while the look was under way; the node did not answer, looked
    /// at again up to [`LEFT_TRIES`] times; the node refused for good, kept
    /// with no look again. An answer about another process than the one
    /// that left now changes nothing.
    pub(super) fn left_answered(&mut self, pid: u32, answer: LeftAnswer) -> LeftLook {
        let prompts = self.facts.prompts;
        let shell = self.facts.shell_foreground;
        let Some(left) = self.left.as_mut().filter(|left| left.pid == pid) else {
            return LeftLook::Kept;
        };
        let look = match answer {
            LeftAnswer::Runs(false) => {
                self.left = None;
                return LeftLook::Gone;
            }
            LeftAnswer::Refused => {
                left.refused = true;
                LeftLook::Kept
            }
            LeftAnswer::Unanswered => {
                left.unanswered += 1;
                if left.unanswered < LEFT_TRIES {
                    LeftLook::Retry(left_retry_wait(left.unanswered))
                } else {
                    LeftLook::Kept
                }
            }
            LeftAnswer::Runs(true) if shell && prompts != left.prompts => {
                left.prompts = prompts;
                left.unanswered = 0;
                LeftLook::Again
            }
            LeftAnswer::Runs(true) => LeftLook::Kept,
        };
        left.asking = matches!(look, LeftLook::Again | LeftLook::Retry(_));
        look
    }

    /// The agent whose rules the holder should have, when that is not the
    /// one it was given; recorded as given.
    pub(super) fn rules_due(&mut self, agent: Option<&PaneAgent>) -> Option<Option<String>> {
        let due = agent.map(|agent| agent.kind.clone());
        (self.rules_sent.as_ref() != Some(&due)).then(|| {
            self.rules_sent = Some(due.clone());
            due
        })
    }
}

/// What applying a pane's facts changed.
#[derive(Debug, Default)]
pub(super) struct Applied {
    /// The session as a snapshot projects it moved.
    pub(super) changed: bool,
    /// An agent's session was named, which is saved before anyone hears of
    /// it ([`super::store::SaveSignal::changed_now`]).
    pub(super) session_named: bool,
    /// The pane's holder is due another agent's rules (or none).
    pub(super) rules_for: Option<Option<String>>,
    /// A start of this agent kind settled while the holder could not say
    /// whether its program reads keys, so on the settle's time alone: a
    /// holder or node built before it could, or a Windows console its
    /// helper could not read (`hide-holder/src/console_input.rs`).
    pub(super) settled_unread: Option<String>,
    /// The agent a restore resumed, which these facts ended before its start
    /// settled ([`PaneAgent::resume_missed`]); the pane is a shell now.
    pub(super) resume_missed: Option<PaneAgent>,
    /// A hook report named another session from inside the pane's agent
    /// ([`runs_inside`]), which the agent keeps its own session past.
    pub(super) ran_inside: bool,
    /// The process of the agent that gave the terminal back to the shell
    /// ([`Left`]), to be looked for now: these facts ended the agent, or
    /// the shell drew a new prompt while it may still run.
    pub(super) ask_left: Option<u32>,
    /// A hook report named a session from a runtime that is neither the
    /// pane's agent nor its base; the agent of the pane, as its definition
    /// names it. The report names no session of the pane's agent.
    pub(super) other_runtime: Option<String>,
}

/// Whether a hook report whose sender has `lineage` comes from a program the
/// agent ran whose own hook's sender had `owner`, each the processes from a
/// sender up to the pane's shell. The deepest process the two share is the
/// agent itself while it runs: its own hooks, whichever session they name
/// (a `/clear`, a resume, a new session of the same process), sit as deep
/// below it as the earlier one did, and an agent it ran (`claude -p` from
/// its tool's shell) sits deeper, below that program. Once the agent has
/// ended the shared process is above where it ran, and an agent started in
/// its place sits as deep as it did.
pub(super) fn runs_inside(owner: &[ExecProcess], lineage: &[ExecProcess]) -> bool {
    owner
        .iter()
        .enumerate()
        .find_map(|(depth, process)| {
            lineage
                .iter()
                .position(|other| other == process)
                .map(|at| at > depth)
        })
        .unwrap_or(false)
}

/// Whether `facts` leave room for an agent the pane's foreground does not
/// name: a program other than the pane's own holds its terminal, or the
/// system could not say what does. An agent's own integration reporting its
/// session from the pane then speaks for that program, as the start of an
/// agent the engine typed does (with-hide/hide-private#696): an agent typed
/// into the shell is otherwise known only by its program's name, which a
/// wrapper, an unreadable argument list (a native Claude Code's process is
/// named by its version) or an unread terminal leaves unknown. While the
/// shell holds the terminal no program of its runs there yet.
pub(super) fn program_may_run(facts: &PaneFacts) -> bool {
    facts.foreground.is_some() || facts.foreground_unread
}

/// Lays `facts` on a pane whose folder is `cwd` and whose agent is `agent`:
/// the folder it reports, the agent its foreground runs, and the state its
/// screen shows, as of `now`. `seq` is the engine's count of state changes.
pub(super) fn apply(
    catalog: &Catalog,
    cwd: &mut String,
    agent: &mut Option<PaneAgent>,
    live: &mut PaneLive,
    facts: &PaneFacts,
    seq: &mut u64,
    now: Instant,
) -> Applied {
    let mut applied = Applied::default();
    let before = live.facts.clone();
    // Whether the agent's program showed before these facts: only then
    // were the last ones read of it.
    let shown_before = agent.as_ref().is_some_and(|current| current.live.shown);
    live.heard = true;
    live.facts = facts.clone();
    applied.changed = before.shell_foreground != facts.shell_foreground;
    if let Some(reported) = facts.cwd.as_ref().filter(|reported| *reported != cwd) {
        cwd.clone_from(reported);
        applied.changed = true;
    }
    // The title is compared, and projected, without the activity glyph an
    // agent turns in front of it every frame (Claude Code's spinner): a turning glyph alone is no change of the
    // session.
    if stripped(&before) != stripped(facts) {
        applied.changed = true;
    }
    let program = facts.foreground.as_ref();
    let foreground = program.and_then(|program| recognized(catalog, program));
    let attempting = live
        .attempt
        .as_ref()
        .is_some_and(super::attempt::Attempt::pending);
    match (agent.as_mut(), program, foreground) {
        // The system could not say what holds the terminal: the agent stays
        // who it is until the holder reads its terminal again.
        _ if facts.foreground_unread => {}
        // The program of the agent the pane runs is in the foreground, or a
        // program no definition names where that agent was started or ran:
        // the agent itself, run by a wrapper or a runtime under another
        // name (`node …/cli.js`).
        (Some(current), _, Some(definition)) if definition.id == current.kind => {
            applied.changed |= current.show();
            current.shown_as(program);
        }
        // While a start with a profile is undecided, the program a
        // definition does not name may be its executor (`hide agent exec`)
        // alone: it shows once the attempt has ended
        // (`OwnEngine::finish_attempt` lays the pane's facts again).
        (Some(_), Some(_), None) if attempting => {}
        (Some(current), Some(_), None) => {
            applied.changed |= current.show();
            current.shown_as(program);
        }
        // Another agent's program: the operator typed it, or the start that
        // was typed ran something else.
        (_, _, Some(definition)) => {
            let mut shown = PaneAgent::shown(&definition.id);
            shown.shown_as(program);
            *agent = Some(shown);
            applied.changed = true;
        }
        // Nothing is in the foreground but the shell: an agent that showed
        // has ended, and one still starting waits until its deadline.
        (Some(current), None, None) => {
            if current.live.shown || !current.starting(now) {
                applied.resume_missed = current.resume_missed(now, true).then(|| current.clone());
                // Ended or stopped: only a look at its process tells.
                if let Some(pid) = current.live.pid.filter(|_| current.live.shown) {
                    live.left = Some(Left {
                        pid,
                        prompts: facts.prompts,
                        asking: true,
                        unanswered: 0,
                        refused: false,
                    });
                    applied.ask_left = Some(pid);
                }
                *agent = None;
                applied.changed = true;
            }
        }
        (None, _, None) => {}
    }
    if agent.as_ref().is_some_and(|current| current.live.shown) {
        // An agent shows in the pane again: the one that left came back
        // (`fg`), or another took the pane.
        if live.left.take().is_some() {
            applied.changed = true;
        }
    } else if let Some(left) = live.left.as_mut()
        && !left.asking
        && !left.refused
        && facts.shell_foreground
        && facts.prompts != left.prompts
    {
        left.prompts = facts.prompts;
        left.asking = true;
        left.unanswered = 0;
        applied.ask_left = Some(left.pid);
    }
    if let Some(current) = agent.as_mut()
        && current.live.foreground_unread != facts.foreground_unread
    {
        current.live.foreground_unread = facts.foreground_unread;
        applied.changed = true;
    }
    applied.rules_for = live.rules_due(agent.as_ref());
    if let Some(current) = agent.as_mut().filter(|current| current.live.shown) {
        let known = definition(catalog, &current.kind);
        current.live.rest_unread = known.is_none_or(|definition| definition.screen.is_none());
        let ready = match known.and_then(|definition| definition.start_ready.as_deref()) {
            None => StartReady::Unnamed,
            Some(ready) => {
                let reads = matches!(&facts.screen, ScreenRead::Read {
                    rule: Some(rule), ..
                } if rule == ready);
                match (current.live.ready, reads) {
                    (StartReady::Shown, _) => StartReady::Shown,
                    (StartReady::Waiting, true) => StartReady::Shown,
                    (StartReady::Unnamed | StartReady::Showing, true) => StartReady::Showing,
                    (_, false) => StartReady::Waiting,
                }
            }
        };
        if ready != current.live.ready {
            current.live.ready = ready;
            applied.changed |= current.live.started.is_some();
        }
        // The notice of a limit the conversation stopped at before it was
        // resumed here stops nothing now.
        let mut old_notice = false;
        if let ScreenRead::Read { rule, state } = &facts.screen {
            let asks = rule.as_deref().and_then(|rule| {
                known
                    .and_then(|definition| definition.screen.as_ref())
                    .and_then(|screen| screen.rules.asks_of(rule))
            });
            if *state == ScreenState::Working {
                current.turn_taken();
            }
            old_notice = current.live.unturned && asks == Some(Asks::UsageLimit);
            let asks = asks.filter(|_| !old_notice);
            // The projection carries it, so a change of it alone publishes,
            // as a move from one stop to another the status does not show.
            if asks != current.live.asks {
                current.live.asks = asks;
                applied.changed = true;
            }
        }
        // A start that settled on what the screen read last stays settled
        // whatever this screen reads. Facts
        // that first show the program are its first read: judged on the
        // read before them, an agent with no screen rules (omp) that showed
        // past its settle settled at once, its terminal still editing lines
        // read as not known (journey 42061570326).
        if shown_before && current.live.started.is_some() && current.settled(now) {
            current.live.started = None;
            current.live.settles_from = None;
            if current.live.line_editing.is_none() {
                applied.settled_unread = Some(current.kind.clone());
            }
        }
        if facts.line_editing != current.live.line_editing {
            // The program taking the terminal's keys restarts its start's
            // settle, as an answered question does: it draws its input screen
            // after, and an agent can drop what was typed up to a second
            // after it took the keys. Never the deadline: a program
            // that took and gave back the keys every second held its start
            // pending for good.
            if current.live.line_editing == Some(true)
                && facts.line_editing == Some(false)
                && current.live.started.is_some()
            {
                current.live.settles_from = Some(now);
            }
            current.live.line_editing = facts.line_editing;
            applied.changed |= current.live.started.is_some();
        }
        let screen_status = if old_notice {
            at_rest(current.live.status)
        } else {
            status_of(&facts.screen, current.live.status)
        };
        let reported = reported_status(facts, &current.kind, known, current.live.status);
        let inferred_blocker = screen_status == Status::Blocked
            && reported != Some(Status::Blocked)
            && inferred_screen_blocker(&facts.screen, known);
        // Some visible setup and selection menus have no explicit blocked
        // report. Keep their input gate even when the program reports ready.
        let mut status = if screen_status == Status::Blocked {
            Status::Blocked
        } else {
            reported.unwrap_or(screen_status)
        };
        // A screen no rules read never says the agent rests, so once its
        // program takes input it reads idle, and its integration's turns say
        // when it works (they outrank this, `agent_state::axes`). Read unknown,
        // a woken or
        // forked omp stayed a starting row with no state change to publish
        // its settle (journey 41850644522).
        if current.live.rest_unread && status == Status::Unknown && current.interactive() {
            status = Status::Idle;
        }
        // An answered question restarts its start's settle, not its
        // deadline: the agent draws its next screen after it, and input
        // typed while it does is lost (Claude Code 2.1.318 on Windows after
        // its folder trust).
        if current.live.status == Status::Blocked
            && status != Status::Blocked
            && current.live.started.is_some()
        {
            current.live.settles_from = Some(now);
        }
        if status != current.live.status || inferred_blocker != current.live.inferred_blocker {
            *seq += 1;
            current.live.completion = match status {
                Status::Done => Some(current.live.completion.unwrap_or(*seq)),
                _ => None,
            };
            current.live.status = status;
            current.live.inferred_blocker = inferred_blocker;
            current.live.seq = *seq;
            applied.changed = true;
        }
    }
    applied
}

/// The title `facts` carry as a session shows it ([`stripped_title`]).
pub(super) fn stripped(facts: &PaneFacts) -> Option<String> {
    facts.title.as_deref().and_then(stripped_title)
}

/// An explicit lifecycle report for this agent, independent of screen activity.
fn reported_status(
    facts: &PaneFacts,
    kind: &str,
    known: Option<&Definition>,
    before: Status,
) -> Option<Status> {
    let report = facts.program_status.as_ref().filter(|report| {
        report.app == kind || known.is_some_and(|known| known.runtime_id() == report.app)
    })?;
    Some(match report.state {
        // Startup and other background work also report working. Only an
        // explicit done or error finishes a turn; idle cannot invent a
        // completion. Once done, keep it until the next work begins:
        // the program acknowledging its own result does not mark ours read.
        ProgramState::Idle if before == Status::Done => Status::Done,
        ProgramState::Idle => Status::Idle,
        ProgramState::Working => Status::Working,
        ProgramState::Blocked => Status::Blocked,
        ProgramState::Done | ProgramState::Error => Status::Done,
    })
}

/// The fallback screen state.
fn status_of(screen: &ScreenRead, before: Status) -> Status {
    let read = match screen {
        ScreenRead::Read {
            state: ScreenState::Working,
            ..
        } => Status::Working,
        ScreenRead::Read {
            state: ScreenState::Blocked,
            ..
        } => Status::Blocked,
        // No rule matched: at rest, for an agent whose rules the engine has.
        ScreenRead::Read {
            state: ScreenState::Idle,
            ..
        }
        | ScreenRead::Read {
            state: ScreenState::Unknown,
            rule: None,
        } => Status::Idle,
        ScreenRead::Read {
            state: ScreenState::Unknown,
            rule: Some(_),
        }
        | ScreenRead::NoRules
        | ScreenRead::Unknown { .. } => Status::Unknown,
    };
    match read {
        Status::Idle => at_rest(before),
        read => read,
    }
}

/// A rest read after `before`: at rest after work is inferred completion.
fn at_rest(before: Status) -> Status {
    match before {
        Status::Working | Status::Done => Status::Done,
        _ => Status::Idle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// with-hide/hide#3359: Claude Code stops a conversation that opens under
    /// another account than it began in, each time, and reads only the last
    /// `--settings` it is given (2.1.358, measured 2026-12-29). So the resume
    /// of a conversation Hide carried says it was moved on purpose inside the
    /// settings the start already gives; any other start is typed as before,
    /// and settings the operator keeps in a file are not replaced.
    #[test]
    fn the_resume_of_a_carried_conversation_joins_its_setting_to_the_starts_own() {
        const MOVED: &str = r#"{"env":{"CLAUDE_CODE_DISABLE_ACCOUNT_DIALOG":"1"}}"#;
        let claude = hide_agent_adapter::definition::find(
            hide_agent_adapter::definition::builtins(),
            "claude",
        )
        .unwrap();
        let carried = std::collections::BTreeSet::from(["s-1".to_owned()]);
        let typed = |args: &[&str]| {
            let argv = std::iter::once("claude")
                .chain(args.iter().copied())
                .map(str::to_owned)
                .collect();
            with_carried(claude, argv, &carried)[1..].to_vec()
        };
        assert_eq!(
            typed(&["--resume", "s-1", "--model", "opus"]),
            ["--resume", "s-1", "--model", "opus", "--settings", MOVED]
        );
        assert_eq!(
            typed(&["--resume", "s-1", "--", "go on"]),
            ["--resume", "s-1", "--settings", MOVED, "--", "go on"]
        );
        let joined = typed(&[
            "--resume",
            "s-1",
            "--settings",
            r#"{"skipDangerousModePermissionPrompt":true,"env":{"A":"b"}}"#,
        ]);
        assert_eq!(joined.len(), 4);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&joined[3]).unwrap(),
            serde_json::json!({
                "skipDangerousModePermissionPrompt": true,
                "env": {"A": "b", "CLAUDE_CODE_DISABLE_ACCOUNT_DIALOG": "1"}
            })
        );
        for untouched in [
            &["--resume", "s-2"][..],
            &["--resume", "s-1", "--fork-session"],
            &["--resume", "s-1", "--settings", "/work/settings.json"],
            &["--model", "opus"],
        ] {
            assert_eq!(typed(untouched), untouched);
        }
    }

    fn catalog() -> Catalog {
        Catalog::read(Vec::new())
    }

    fn program(name: &str) -> Option<ForegroundProgram> {
        Some(ForegroundProgram {
            pid: 7,
            name: name.to_owned(),
            package: None,
            argv: vec![name.to_owned()],
        })
    }

    fn read(state: ScreenState) -> ScreenRead {
        ScreenRead::Read {
            state,
            rule: Some("rule".to_owned()),
        }
    }

    /// What Claude Code's screen reads in `state`: at rest, its prompt box,
    /// the rule its start waits for (`[start] ready`).
    fn claude_read(state: ScreenState) -> ScreenRead {
        match state {
            ScreenState::Idle => ScreenRead::Read {
                state,
                rule: Some("live_prompt_box".to_owned()),
            },
            state => read(state),
        }
    }

    /// A screen no rule matched, as the holder reads it.
    fn unmatched() -> ScreenRead {
        ScreenRead::Read {
            state: ScreenState::Unknown,
            rule: None,
        }
    }

    #[test]
    fn installed_packages_identify_agents_without_guessing_from_cli_js() {
        let catalog = catalog();
        for (package, kind) in [
            ("@anthropic-ai/claude-code", "claude"),
            ("@openai/codex", "codex"),
            ("@xai-official/grok", "grok"),
            ("@earendil-works/pi-coding-agent", "pi"),
            ("@oh-my-pi/pi-coding-agent", "omp"),
            ("@moonshot-ai/kimi-code", "kimi"),
            ("@qwen-code/qwen-code", "qwen"),
            ("@letta-ai/letta-code", "letta"),
        ] {
            let mut program = program("cli").unwrap();
            program.package = Some(package.to_owned());
            assert_eq!(
                recognized(&catalog, &program).map(kind_name).as_deref(),
                Some(kind)
            );
        }
        for unknown in [
            "helper",
            "@unknown/pi-coding-agent",
            "@unknown/kimi-code",
            "@unknown/qwen-code",
        ] {
            let mut program = program("cli").unwrap();
            program.package = Some(unknown.to_owned());
            assert!(recognized(&catalog, &program).is_none());
        }
    }

    #[test]
    fn a_package_keeps_the_script_name_and_can_name_a_generic_script() {
        let catalog = catalog();
        for (name, package) in [
            ("gemini", "@oh-my-pi/pi-coding-agent"),
            ("letta", "@letta-ai/letta-code"),
            ("codex", "@earendil-works/pi-coding-agent"),
        ] {
            let mut program = program(name).unwrap();
            assert_eq!(
                recognized(&catalog, &program).map(kind_name).as_deref(),
                Some(name)
            );
            program.package = Some(package.to_owned());
            assert_eq!(
                recognized(&catalog, &program).map(kind_name).as_deref(),
                Some(name)
            );
        }
        let mut program = program("main").unwrap();
        program.package = Some("@moonshot-ai/kimi-code".to_owned());
        assert_eq!(
            recognized(&catalog, &program).map(kind_name).as_deref(),
            Some("kimi")
        );
    }

    impl PaneAgent {
        /// Moves both of the start's clocks to `at`, as if it had been typed
        /// then.
        fn typed_at(&mut self, at: Instant) {
            self.live.started = Some(at);
            self.live.settles_from = Some(at);
        }
    }

    struct Pane {
        cwd: String,
        agent: Option<PaneAgent>,
        live: PaneLive,
        seq: u64,
    }

    impl Pane {
        fn new() -> Self {
            Self {
                cwd: "/work".to_owned(),
                agent: None,
                live: PaneLive::default(),
                seq: 0,
            }
        }

        fn facts(&mut self, facts: PaneFacts) -> Applied {
            self.facts_at(Instant::now(), facts)
        }

        fn facts_at(&mut self, now: Instant, facts: PaneFacts) -> Applied {
            apply(
                &catalog(),
                &mut self.cwd,
                &mut self.agent,
                &mut self.live,
                &facts,
                &mut self.seq,
                now,
            )
        }

        fn status(&self) -> Option<&'static str> {
            self.agent.as_ref().map(|agent| agent.live.status.as_str())
        }
    }

    /// Claude Code turns a spinner glyph in front of its title every frame:
    /// the title's text alone is the session's.
    #[test]
    fn a_title_whose_spinner_alone_turns_changes_nothing_and_new_text_does() {
        let mut pane = Pane::new();
        let titled = |title: &str| PaneFacts {
            title: Some(title.to_owned()),
            ..PaneFacts::default()
        };
        assert!(pane.facts(titled("⠋ Fix the tests")).changed);
        for turned in ["⠙ Fix the tests", "◐ Fix the tests", "✳ Fix the tests"] {
            assert!(!pane.facts(titled(turned)).changed, "{turned}");
        }
        assert!(pane.facts(titled("✳ Fix the build")).changed);
    }

    #[test]
    fn a_program_typed_into_the_shell_is_the_agent_its_definition_names() {
        let mut pane = Pane::new();
        let applied = pane.facts(PaneFacts {
            foreground: program("gemini"),
            screen: read(ScreenState::Working),
            ..PaneFacts::default()
        });
        assert!(applied.changed);
        assert_eq!(applied.rules_for, Some(Some("gemini".to_owned())));
        assert_eq!(pane.agent.as_ref().unwrap().kind, "gemini");
        assert_eq!(pane.status(), Some("working"));
        // Its program leaving the foreground ends it.
        let applied = pane.facts(PaneFacts::default());
        assert_eq!(applied.rules_for, Some(None));
        assert!(pane.agent.is_none());
    }

    /// An agent run by a runtime under another name: pi's npm build runs as
    /// `node …/dist/bundle/cli.js`, which the holder names `cli`.
    #[test]
    fn a_started_agent_is_whatever_its_start_runs() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("pi", Some("worker"), None));
        pane.facts(PaneFacts {
            foreground: program("cli"),
            screen: read(ScreenState::Working),
            ..PaneFacts::default()
        });
        let agent = pane.agent.as_ref().unwrap();
        assert_eq!((agent.kind.as_str(), agent.live.shown), ("pi", true));
        assert_eq!(pane.status(), Some("working"));
        pane.facts(PaneFacts::default());
        assert!(pane.agent.is_none(), "the shell holds the terminal again");

        pane.facts(PaneFacts {
            foreground: program("cli"),
            ..PaneFacts::default()
        });
        assert!(
            pane.agent.is_none(),
            "an unnamed program is no agent of its own"
        );
    }

    #[test]
    fn a_stop_after_work_is_a_finished_turn_until_the_agent_works_again() {
        let mut pane = Pane::new();
        let mut at = |state| {
            pane.facts(PaneFacts {
                foreground: program("claude"),
                screen: read(state),
                ..PaneFacts::default()
            });
            let agent = pane.agent.as_ref().unwrap();
            (agent.live.status, agent.live.completion, agent.live.seq)
        };
        assert_eq!(at(ScreenState::Idle), (Status::Idle, None, 1));
        assert_eq!(at(ScreenState::Working), (Status::Working, None, 2));
        assert_eq!(at(ScreenState::Idle), (Status::Done, Some(3), 3));
        // The same reading again moves nothing.
        assert_eq!(at(ScreenState::Idle), (Status::Done, Some(3), 3));
        assert_eq!(at(ScreenState::Blocked), (Status::Blocked, None, 4));
    }

    #[test]
    fn startup_activity_does_not_finish_a_turn_but_explicit_done_does() {
        use hide_node_link::holders::ProgramStatus;
        let mut pane = Pane::new();
        let mut at = |reported, screen| {
            pane.facts(PaneFacts {
                foreground: program("codex"),
                screen: read(screen),
                program_status: Some(Box::new(ProgramStatus {
                    app: "codex".to_owned(),
                    state: reported,
                })),
                ..PaneFacts::default()
            });
            let agent = pane.agent.as_ref().unwrap();
            (agent.live.status, agent.live.completion)
        };
        // Codex's MCP startup animates its title, then reports idle without
        // a user turn. A lingering spinner must not outrank explicit idle.
        assert_eq!(
            at(ProgramState::Idle, ScreenState::Working),
            (Status::Idle, None)
        );
        assert_eq!(
            at(ProgramState::Working, ScreenState::Working),
            (Status::Working, None)
        );
        assert_eq!(
            at(ProgramState::Idle, ScreenState::Idle),
            (Status::Idle, None)
        );
        assert_eq!(
            at(ProgramState::Working, ScreenState::Working),
            (Status::Working, None)
        );
        let done = at(ProgramState::Done, ScreenState::Idle);
        assert_eq!(done.0, Status::Done);
        assert!(done.1.is_some());
        assert_eq!(at(ProgramState::Idle, ScreenState::Idle), done);
        assert_eq!(
            at(ProgramState::Working, ScreenState::Idle),
            (Status::Working, None)
        );
        assert_eq!(
            at(ProgramState::Blocked, ScreenState::Idle),
            (Status::Blocked, None)
        );
        assert_eq!(
            at(ProgramState::Idle, ScreenState::Idle),
            (Status::Idle, None)
        );
        let failed = at(ProgramState::Error, ScreenState::Idle);
        assert_eq!(failed.0, Status::Done);
        assert!(failed.1.is_some());
        assert_eq!(at(ProgramState::Idle, ScreenState::Idle), failed);
    }

    #[test]
    fn reported_errors_end_a_hook_turn_without_another_hook_event() {
        use crate::agent_hooks::facts::HookFacts;
        use crate::sidebar::SessionSnapshotPayload;
        use hide_node_link::panes::{HookStatusReport, HookTurn};
        let mut pane = Pane::new();
        let at = |state| PaneFacts {
            foreground: program("codex"),
            screen: read(ScreenState::Idle),
            program_status: Some(Box::new(hide_node_link::holders::ProgramStatus {
                app: "codex".to_owned(),
                state,
            })),
            ..PaneFacts::default()
        };
        let snapshot = |pane: &Pane, ended| {
            let agent = pane.agent.as_ref().unwrap();
            let mut snapshot: SessionSnapshotPayload = serde_json::from_value(serde_json::json!({
                "agents": [{"pane_id": "w1:p1", "agent": "codex",
                    "agent_status": agent.live.status.as_str(),
                    "state_change_seq": agent.live.seq,
                    "agent_session": {"kind": "id", "value": "s-1"}}],
                "panes": [{"pane_id": "w1:p1"}]
            }))
            .unwrap();
            snapshot.agents[0].facts = Some(crate::request_view::RowFacts {
                record: crate::agent_state::agent_turn::Record::read(
                    Some(agent.live.seq),
                    ended,
                    Vec::new(),
                ),
                ..Default::default()
            });
            snapshot
        };
        let mut hooks = HookFacts::default();
        let working: HookStatusReport = serde_json::from_value(serde_json::json!({
            "runtime": "codex", "version": hide_agent_hooks::HOOK_VERSION,
            "session": "s-1", "turn": "working"
        }))
        .unwrap();
        hooks.record("w1:p1", &working, 0).unwrap();
        pane.facts(at(ProgramState::Working));
        let mut before = snapshot(&pane, None);
        hooks.lay(&mut before, str::to_owned, |_| true);
        assert_eq!(before.agents[0].hook.turn(), Some(HookTurn::Working));
        pane.facts(at(ProgramState::Error));
        let completion = pane.agent.as_ref().unwrap().live.completion;
        let mut ended = snapshot(&pane, Some(hide_session::turns::TurnEnded::Completed));
        hooks.lay(&mut ended, str::to_owned, |_| true);
        assert_eq!(ended.agents[0].hook.turn(), Some(HookTurn::Done));
        assert!(completion.is_some());
        pane.facts(at(ProgramState::Idle));
        assert_eq!(pane.status(), Some("done"));
        assert_eq!(pane.agent.as_ref().unwrap().live.completion, completion);
    }

    #[test]
    fn reported_readiness_never_submits_a_start_into_a_visible_blocker() {
        for reported in [
            ProgramState::Idle,
            ProgramState::Working,
            ProgramState::Done,
            ProgramState::Error,
        ] {
            let mut pane = Pane::new();
            pane.agent = Some(PaneAgent::started("codex", Some("worker"), None));
            let blocked = || PaneFacts {
                foreground: program("codex"),
                screen: ScreenRead::Read {
                    state: ScreenState::Blocked,
                    rule: Some("numbered_choice".to_owned()),
                },
                program_status: Some(Box::new(hide_node_link::holders::ProgramStatus {
                    app: "codex".to_owned(),
                    state: reported,
                })),
                line_editing: Some(false),
                ..PaneFacts::default()
            };
            pane.facts(blocked());
            pane.agent
                .as_mut()
                .unwrap()
                .typed_at(Instant::now() - START_SETTLE);
            let applied = pane.facts(blocked());
            assert_eq!(pane.status(), Some("blocked"), "{reported:?}");
            let agent = pane.agent.as_ref().unwrap();
            assert!(agent.launch_pending(Instant::now()), "{reported:?}");
            assert!(!agent.takes_input(Instant::now()), "{reported:?}");
            assert_eq!(applied.settled_unread, None);
        }
    }

    #[test]
    fn a_visible_dialog_or_program_report_replaces_an_inferred_blocker() {
        let catalog = catalog();
        let definition = definition(&catalog, "claude-code").unwrap();
        let rules = &definition.screen.as_ref().unwrap().rules;
        let facts = |screen, program_state: Option<ProgramState>| {
            let matched = rules
                .evaluate(hide_screen_rules::Input::screen(screen))
                .unwrap();
            assert_eq!(matched.state, hide_screen_rules::State::Blocked);
            PaneFacts {
                foreground: program("claude"),
                screen: ScreenRead::Read {
                    state: ScreenState::Blocked,
                    rule: Some(matched.rule.to_owned()),
                },
                program_status: program_state.map(|state| {
                    Box::new(hide_node_link::holders::ProgramStatus {
                        app: definition.id.clone(),
                        state,
                    })
                }),
                ..Default::default()
            }
        };
        let earlier_output =
            "The log says waiting for permission. The background lookup is still running.";
        let dialog = concat!(
            " Bash command\n╌╌╌╌╌╌\n ls\n╌╌╌╌╌╌\n",
            " Do you want to proceed?\n ❯ 1. Yes\n   2. No\n"
        );
        for confirmed in [
            facts(dialog, None),
            facts(earlier_output, Some(ProgramState::Blocked)),
        ] {
            let mut pane = Pane::new();
            pane.facts(facts(earlier_output, None));
            let agent = pane.agent.as_ref().unwrap();
            assert!(agent.live.inferred_blocker);
            let inferred_at = agent.live.seq;

            assert!(pane.facts(confirmed).changed);
            let agent = pane.agent.as_ref().unwrap();
            assert!(!agent.live.inferred_blocker);
            assert_eq!(agent.live.status, Status::Blocked);
            assert!(agent.live.seq > inferred_at);
        }
    }

    #[test]
    fn another_programs_report_does_not_override_the_agent() {
        let mut pane = Pane::new();
        pane.facts(PaneFacts {
            foreground: program("claude"),
            screen: read(ScreenState::Working),
            program_status: Some(Box::new(hide_node_link::holders::ProgramStatus {
                app: "codex".to_owned(),
                state: ProgramState::Idle,
            })),
            ..PaneFacts::default()
        });
        assert_eq!(pane.agent.as_ref().unwrap().live.status, Status::Working);
    }

    #[test]
    fn a_start_waits_for_its_program_and_a_screen_without_rules_reads_idle_once_shown() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("omp", Some("worker"), None));
        // The shell holds the terminal while the start is typed.
        pane.facts(PaneFacts::default());
        assert!(pane.agent.as_ref().unwrap().starting(Instant::now()));
        pane.facts(PaneFacts {
            foreground: program("omp"),
            ..PaneFacts::default()
        });
        let agent = pane.agent.as_ref().unwrap();
        assert!(agent.live.shown);
        assert_eq!(agent.name.as_deref(), Some("worker"));
        // Where the holder cannot say whether it reads keys, the settle
        // alone decides its input; its turns come from its integration.
        assert_eq!(agent.live.status, Status::Idle);
    }

    /// An agent whose definition has no screen rules (omp) never reads at
    /// rest, so its start settles once its program reads keys and the settle
    /// passed, not at its 120 s deadline; one with rules still waits for its
    /// screen to rest.
    #[test]
    fn a_start_without_screen_rules_settles_once_its_program_reads_keys() {
        let at = |name: &str, line_editing| PaneFacts {
            foreground: program(name),
            line_editing,
            ..PaneFacts::default()
        };
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("omp", Some("worker"), None));
        pane.facts(at("omp", Some(true)));
        let started = Instant::now() - START_SETTLE;
        pane.agent.as_mut().unwrap().typed_at(started);
        assert!(
            pane.agent.as_ref().unwrap().launch_pending(Instant::now()),
            "its terminal still edits lines"
        );
        assert_eq!(pane.status(), Some("unknown"), "it takes no input yet");
        pane.facts(at("omp", Some(false)));
        let agent = pane.agent.as_mut().unwrap();
        // Read at rest once it takes input, a state change the core hears.
        assert_eq!(agent.live.status, Status::Idle);
        assert_eq!(agent.live.seq, 1);
        assert!(agent.launch_pending(Instant::now()), "a settle of its own");
        agent.typed_at(Instant::now() - START_SETTLE);
        assert!(!agent.launch_pending(Instant::now()));

        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("claude-code", Some("worker"), None));
        pane.facts(PaneFacts {
            screen: read(ScreenState::Working),
            ..at("claude", Some(false))
        });
        pane.agent.as_mut().unwrap().typed_at(started);
        assert!(
            pane.agent.as_ref().unwrap().launch_pending(Instant::now()),
            "a screen with rules that does not rest keeps its start pending"
        );
    }

    /// `launch_pending` for a start of its own: the agent takes
    /// input once its screen rests after the settle delay, and a question on
    /// its screen (Claude Code's folder trust, whose default answer exits)
    /// keeps the start pending past its deadline. Typing into it there on
    /// Windows answered the question and ended the agent.
    #[test]
    fn a_start_takes_input_only_once_its_screen_rests_after_the_settle() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("claude-code", Some("worker"), None));
        let at = |state| PaneFacts {
            foreground: program("claude"),
            screen: claude_read(state),
            ..PaneFacts::default()
        };
        pane.facts(at(ScreenState::Idle));
        let agent = pane.agent.as_ref().unwrap();
        assert!(agent.live.shown);
        assert!(
            agent.launch_pending(Instant::now()),
            "drawn within the settle"
        );

        pane.facts(at(ScreenState::Blocked));
        let started = Instant::now() - START_SETTLE;
        pane.agent.as_mut().unwrap().typed_at(started);
        let agent = pane.agent.as_ref().unwrap();
        assert!(agent.launch_pending(Instant::now()));
        assert!(
            agent.launch_pending(started + START_DEADLINE * 2),
            "a question waits for its answer"
        );

        pane.facts(at(ScreenState::Idle));
        let agent = pane.agent.as_mut().unwrap();
        assert!(
            agent.launch_pending(Instant::now()),
            "the screen after an answer is drawn within a settle of its own"
        );
        let answered = agent.live.settles_from.unwrap();
        assert!(answered > started);
        assert_eq!(
            agent.live.started,
            Some(started),
            "an answer restarts the settle, never the deadline"
        );
        agent.live.settles_from = Some(answered - START_SETTLE);
        assert!(!agent.launch_pending(Instant::now()));
        pane.facts(at(ScreenState::Working));
        let agent = pane.agent.as_ref().unwrap();
        assert!(
            !agent.launch_pending(Instant::now()),
            "a settled start stays settled"
        );
        assert_eq!(agent.live.started, None);
    }

    /// A program in the foreground whose screen rests can still leave the
    /// terminal editing lines: Pi 1.0.4 on a CI runner had not turned it off
    /// [`START_SETTLE`] after its start, and a brief typed then sat in its
    /// editor with its Enter read as a line break. Its start settles a
    /// settle after the program reads keys; a holder that cannot say keeps
    /// the settle alone.
    #[test]
    fn a_start_takes_input_only_once_its_program_reads_keys() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("pi", Some("worker"), None));
        let at = |line_editing| PaneFacts {
            foreground: program("pi"),
            screen: read(ScreenState::Idle),
            line_editing,
            ..PaneFacts::default()
        };
        pane.facts(at(Some(true)));
        let started = Instant::now() - START_SETTLE;
        pane.agent.as_mut().unwrap().typed_at(started);
        let agent = pane.agent.as_ref().unwrap();
        assert!(
            agent.launch_pending(Instant::now()),
            "its screen rests past the settle, but the terminal edits lines"
        );
        assert!(!agent.interactive());
        let deadline = started + START_DEADLINE;
        assert!(
            !agent.launch_pending(deadline),
            "the start ends at its deadline"
        );
        assert!(
            !agent.interactive(),
            "yet a program that leaves the terminal editing lines takes no input"
        );
        let applied = pane.facts(at(Some(false)));
        assert!(applied.changed, "the start's readiness moved");
        let agent = pane.agent.as_mut().unwrap();
        assert!(
            agent.launch_pending(Instant::now()),
            "the screen it draws once it reads keys is drawn within a settle of its own"
        );
        let took_keys = agent.live.settles_from.unwrap();
        assert!(took_keys > started);
        assert_eq!(
            agent.live.started,
            Some(started),
            "taking the keys restarts the settle, never the deadline"
        );
        assert!(agent.interactive());
        assert!(!agent.takes_input(Instant::now()), "within its settle");
        agent.live.settles_from = Some(took_keys - START_SETTLE);
        assert!(!agent.launch_pending(Instant::now()));

        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("pi", Some("worker"), None));
        pane.facts(at(None));
        pane.agent.as_mut().unwrap().typed_at(started);
        assert!(
            !pane.agent.as_ref().unwrap().launch_pending(Instant::now()),
            "a holder that cannot say leaves the start to the settle"
        );
        let applied = pane.facts(at(None));
        assert_eq!(
            applied.settled_unread.as_deref(),
            Some("pi"),
            "a start settled on the time alone is recorded"
        );
        assert_eq!(pane.facts(at(None)).settled_unread, None, "once");
    }

    /// A program that turns the terminal's line editing off and on again
    /// every second never gives its start a settle's rest, so the start ends
    /// at its 120 s deadline: taking the keys restarts the settle, never
    /// the deadline.
    #[test]
    fn a_program_toggling_line_editing_every_second_finishes_starting_at_its_deadline() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("pi", Some("worker"), None));
        let start = pane.agent.as_ref().unwrap().live.started.unwrap();
        let at = |line_editing| PaneFacts {
            foreground: program("pi"),
            screen: read(ScreenState::Idle),
            line_editing: Some(line_editing),
            ..PaneFacts::default()
        };
        let second = std::time::Duration::from_secs(1);
        let deadline = start + START_DEADLINE;
        let mut now = start;
        let mut edits_lines = true;
        while now < deadline {
            pane.facts_at(now, at(edits_lines));
            assert!(
                pane.agent.as_ref().unwrap().launch_pending(now),
                "starting {:?} after its start",
                now - start
            );
            now += second;
            edits_lines = !edits_lines;
        }
        pane.facts_at(deadline, at(edits_lines));
        let agent = pane.agent.as_ref().unwrap();
        assert!(
            !agent.launch_pending(deadline),
            "the start ends at its deadline"
        );
        assert_eq!(
            agent.readiness(deadline),
            Readiness::NotReady,
            "its terminal edits lines at the deadline"
        );
        // It takes the keys a second past the deadline: the start stays
        // ended, and its settle runs again before anything is typed.
        let took_keys = deadline + second;
        pane.facts_at(took_keys, at(false));
        let agent = pane.agent.as_ref().unwrap();
        assert!(!agent.launch_pending(took_keys));
        assert!(agent.interactive());
        assert_eq!(agent.readiness(took_keys), Readiness::NotReady);
        assert!(!agent.takes_input(took_keys + START_SETTLE - second));
        assert!(agent.takes_input(took_keys + START_SETTLE));
        assert_eq!(agent.readiness(took_keys + START_SETTLE), Readiness::Ready);
    }

    /// A question answered past the start's deadline ends the start at once,
    /// and the screen the agent draws after it still gets its settle before
    /// anything is typed into it.
    #[test]
    fn a_question_answered_past_the_deadline_settles_before_input() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("claude-code", Some("worker"), None));
        let start = pane.agent.as_ref().unwrap().live.started.unwrap();
        let at = |state| PaneFacts {
            foreground: program("claude"),
            screen: claude_read(state),
            line_editing: Some(false),
            ..PaneFacts::default()
        };
        pane.facts_at(start, at(ScreenState::Blocked));
        let answered = start + START_DEADLINE * 2;
        assert_eq!(
            pane.agent.as_ref().unwrap().readiness(answered),
            Readiness::Launching,
            "a question waits for its answer past the deadline"
        );
        pane.facts_at(answered, at(ScreenState::Idle));
        let agent = pane.agent.as_ref().unwrap();
        assert_eq!(agent.readiness(answered), Readiness::NotReady);
        assert_eq!(agent.start_changes_at(answered), None);
        let settled = answered + START_SETTLE;
        assert!(agent.takes_input(settled));
        pane.facts_at(settled, at(ScreenState::Idle));
        let agent = pane.agent.as_ref().unwrap();
        assert_eq!((agent.live.started, agent.live.settles_from), (None, None));
        assert!(agent.takes_input(settled));
    }

    /// A program that shows past its start's settle is judged on what its
    /// own first facts say: an agent with no screen rules (omp) settled at
    /// once on the facts before them, which said nothing of its terminal,
    /// and a start was typed into a line it still edited.
    #[test]
    fn a_program_that_shows_past_its_settle_is_judged_on_its_own_first_facts() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("omp", Some("worker"), None));
        pane.agent
            .as_mut()
            .unwrap()
            .typed_at(Instant::now() - START_SETTLE);
        let applied = pane.facts(PaneFacts {
            foreground: program("omp"),
            line_editing: Some(true),
            ..PaneFacts::default()
        });
        assert_eq!(applied.settled_unread, None);
        let agent = pane.agent.as_ref().unwrap();
        assert!(
            agent.launch_pending(Instant::now()),
            "its terminal still edits lines"
        );
    }

    /// What an agent's screen asks is the `asks` of the rule the holder's
    /// read already matched, as its definition names it: Codex's folder
    /// trust question reads as that, a move to another stop its status does
    /// not show still publishes, since the row says which stop it is, a
    /// read the holder could not make keeps it, and its next screen clears
    /// it.
    /// with-hide/hide#3359: a conversation that stopped at its usage limit and
    /// is resumed, in another account or after the reset, draws the old notice
    /// again and is at rest, so it takes letters, whatever else its screen
    /// shows in between; a notice its own turn brings stops it, whether its
    /// screen or only its hook showed that turn, as does one a new
    /// conversation meets.
    #[test]
    fn a_limit_notice_the_resumed_conversation_draws_again_stops_nothing() {
        let read = |state: ScreenState, rule: Option<&str>| PaneFacts {
            foreground: program("codex"),
            screen: ScreenRead::Read {
                state,
                rule: rule.map(str::to_owned),
            },
            line_editing: Some(false),
            ..PaneFacts::default()
        };
        let limit = || read(ScreenState::Blocked, Some("usage_limit_reached"));
        let started = |session: Option<&str>| {
            let mut pane = Pane::new();
            let session = session.map(str::to_owned);
            pane.agent = Some(PaneAgent::started("codex", Some("worker"), session));
            pane.facts(read(ScreenState::Unknown, None));
            pane.facts(limit());
            pane
        };
        let now = |pane: &Pane| {
            let live = &pane.agent.as_ref().unwrap().live;
            (live.status, live.asks)
        };
        let rests = (Status::Idle, None);
        let stopped = (Status::Blocked, Some(Asks::UsageLimit));

        let mut worked = started(Some("s-1"));
        assert_eq!(now(&worked), rests);
        worked.facts(read(ScreenState::Unknown, None));
        worked.facts(limit());
        assert_eq!(now(&worked), rests, "a menu opened over it and closed");
        worked.facts(read(ScreenState::Working, None));
        worked.facts(limit());
        assert_eq!(now(&worked), stopped);

        let mut refused_at_once = started(Some("s-1"));
        refused_at_once.agent.as_mut().unwrap().turn_taken();
        refused_at_once.facts(limit());
        assert_eq!(now(&refused_at_once), stopped);

        assert_eq!(now(&started(None)), stopped);
    }

    #[test]
    fn a_screen_asks_what_its_matched_rule_names() {
        let at = |screen: ScreenRead| PaneFacts {
            foreground: program("codex"),
            screen,
            line_editing: Some(false),
            ..PaneFacts::default()
        };
        let trust = ScreenRead::Read {
            state: ScreenState::Blocked,
            rule: Some("trust_directory".to_owned()),
        };
        let asks = |pane: &Pane| pane.agent.as_ref().unwrap().live.asks;
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("codex", Some("worker"), None));
        pane.facts(at(unmatched()));
        assert_eq!(asks(&pane), None);
        pane.facts(at(trust));
        assert_eq!(asks(&pane), Some(Asks::FolderTrust));
        let limit = pane.facts(at(ScreenRead::Read {
            state: ScreenState::Blocked,
            rule: Some("usage_limit_reached".to_owned()),
        }));
        assert_eq!(asks(&pane), Some(Asks::UsageLimit));
        assert!(limit.changed, "another stop publishes");
        pane.facts(at(ScreenRead::Unknown {
            reason: "watch_lost".to_owned(),
        }));
        assert_eq!(
            asks(&pane),
            Some(Asks::UsageLimit),
            "an unread screen keeps it"
        );
        pane.facts(at(unmatched()));
        assert_eq!(asks(&pane), None);
    }

    /// An agent whose definition names a ready screen (Claude Code's prompt
    /// box) waits for it as well as for its settle, once shown whatever the
    /// screen reads next.
    #[test]
    fn a_start_whose_definition_names_a_ready_screen_waits_for_it() {
        let ready = catalog()
            .definitions
            .iter()
            .find(|definition| definition.id == "claude-code")
            .and_then(|definition| definition.start_ready.clone())
            .expect("Claude Code names its ready screen");
        let at = |rule: Option<&str>| PaneFacts {
            foreground: program("claude"),
            screen: ScreenRead::Read {
                state: if rule.is_some() {
                    ScreenState::Idle
                } else {
                    ScreenState::Unknown
                },
                rule: rule.map(str::to_owned),
            },
            line_editing: Some(false),
            ..PaneFacts::default()
        };
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("claude-code", Some("worker"), None));
        pane.facts(at(None));
        pane.agent
            .as_mut()
            .unwrap()
            .typed_at(Instant::now() - START_SETTLE);
        assert_eq!(pane.status(), Some("idle"));
        let agent = pane.agent.as_ref().unwrap();
        assert!(agent.interactive());
        assert!(
            agent.launch_pending(Instant::now()),
            "it reads keys and rests past the settle, but its prompt box has not shown"
        );
        let applied = pane.facts(at(Some(&ready)));
        assert!(applied.changed, "the start's readiness moved");
        let agent = pane.agent.as_ref().unwrap();
        assert!(!agent.launch_pending(Instant::now()));
        assert_eq!(agent.live.started, None);

        pane.facts(at(None));
        pane.agent
            .as_mut()
            .unwrap()
            .typed_at(Instant::now() - START_SETTLE);
        assert!(
            !pane.agent.as_ref().unwrap().launch_pending(Instant::now()),
            "a ready screen once shown stays shown"
        );

        // A woken agent's pane still shows the last run's ready screen when
        // its program shows: taken as ready only until the program draws
        // something else, then waited for again.
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("claude-code", Some("worker"), None));
        pane.facts(at(Some(&ready)));
        let agent = pane.agent.as_mut().unwrap();
        assert!(agent.launch_pending(Instant::now()), "within its settle");
        agent.typed_at(Instant::now() - START_SETTLE);
        assert!(
            !agent.launch_pending(Instant::now()),
            "a screen that read ready from the first reads ready"
        );
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("claude-code", Some("worker"), None));
        pane.facts(at(Some(&ready)));
        pane.facts(at(None));
        pane.agent
            .as_mut()
            .unwrap()
            .typed_at(Instant::now() - START_SETTLE);
        assert!(
            pane.agent.as_ref().unwrap().launch_pending(Instant::now()),
            "the program drew its loading screen over the last run's"
        );
        pane.facts(at(Some(&ready)));
        assert!(!pane.agent.as_ref().unwrap().launch_pending(Instant::now()));
    }

    /// A Claude Code fork took the terminal's keys at once and drew its
    /// prompt box seconds later. Its pane meanwhile showed only the shell's
    /// line the start was typed on, which no rule matches and so reads at
    /// rest: the start settled, and the fork's held prompt reached Claude
    /// before its prompt box, which kept the text without its Enter
    /// (#3171). The start waits for the prompt box however long the settle.
    #[test]
    fn a_claude_start_takes_input_only_once_its_prompt_box_shows() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("claude-code", Some("fork"), None));
        let at = |screen| PaneFacts {
            foreground: program("claude"),
            screen,
            line_editing: Some(false),
            ..PaneFacts::default()
        };
        pane.facts(at(unmatched()));
        pane.agent
            .as_mut()
            .unwrap()
            .typed_at(Instant::now() - START_SETTLE * 2);
        pane.facts(at(unmatched()));
        assert_eq!(pane.status(), Some("idle"), "no rule matched reads at rest");
        assert_eq!(
            pane.agent.as_ref().unwrap().readiness(Instant::now()),
            Readiness::Launching,
            "its prompt box has not shown"
        );
        pane.facts(at(claude_read(ScreenState::Idle)));
        assert_eq!(
            pane.agent.as_ref().unwrap().readiness(Instant::now()),
            Readiness::Ready
        );
    }

    /// A terminal whose foreground the system could not say keeps the
    /// agent it runs, its name and session, and takes no input; only a
    /// terminal read as the shell's again ends it.
    #[test]
    fn an_unread_foreground_keeps_the_agent_and_takes_no_input() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started(
            "pi",
            Some("worker"),
            Some("/s/pi.jsonl".to_owned()),
        ));
        pane.facts(PaneFacts {
            foreground: program("pi"),
            screen: read(ScreenState::Idle),
            ..PaneFacts::default()
        });
        assert!(pane.agent.as_ref().unwrap().interactive());
        let applied = pane.facts(PaneFacts {
            foreground_unread: true,
            screen: read(ScreenState::Idle),
            ..PaneFacts::default()
        });
        assert!(applied.changed);
        let agent = pane.agent.as_ref().expect("the agent stays");
        assert_eq!(agent.name.as_deref(), Some("worker"));
        assert_eq!(agent.session.as_deref(), Some("/s/pi.jsonl"));
        assert!(!agent.interactive(), "it takes no input meanwhile");

        pane.facts(PaneFacts {
            foreground: program("pi"),
            screen: read(ScreenState::Idle),
            ..PaneFacts::default()
        });
        assert!(pane.agent.as_ref().unwrap().interactive());
        pane.facts(PaneFacts {
            screen: read(ScreenState::Idle),
            ..PaneFacts::default()
        });
        assert!(pane.agent.is_none(), "the shell holds the terminal again");
    }

    #[test]
    fn a_start_with_no_screen_at_rest_ends_at_its_deadline() {
        let mut pane = Pane::new();
        pane.agent = Some(PaneAgent::started("claude-code", Some("worker"), None));
        pane.facts(PaneFacts {
            foreground: program("claude"),
            screen: read(ScreenState::Working),
            ..PaneFacts::default()
        });
        let agent = pane.agent.as_ref().unwrap();
        let started = agent.live.started.unwrap();
        assert!(agent.launch_pending(started + START_SETTLE));
        assert!(!agent.launch_pending(started + START_DEADLINE));
    }

    #[test]
    fn a_reported_folder_becomes_the_panes_folder() {
        let mut pane = Pane::new();
        let applied = pane.facts(PaneFacts {
            cwd: Some("/work/sub".to_owned()),
            ..PaneFacts::default()
        });
        assert!(applied.changed);
        assert_eq!(pane.cwd, "/work/sub");
        assert!(
            !pane
                .facts(PaneFacts {
                    cwd: Some("/work/sub".to_owned()),
                    ..PaneFacts::default()
                })
                .changed
        );
    }

    #[test]
    fn a_line_names_the_file_its_node_read_for_that_program_and_else_the_name() {
        let words = |words: &[&str]| -> Vec<String> {
            words.iter().map(|word| (*word).to_owned()).collect()
        };
        let file = crate::engine::StartProgram {
            name: "claude".into(),
            program: "C:\\npm\\node.exe".into(),
            leading: words(&["C:\\npm\\node_modules\\claude\\cli.js"]),
        };
        let resume = words(&["Claude", "--settings", "{\"a\": \"b c\"}"]);
        assert_eq!(
            named_by_file(resume.clone(), Some(&file)),
            words(&[
                "C:\\npm\\node.exe",
                "C:\\npm\\node_modules\\claude\\cli.js",
                "--settings",
                "{\"a\": \"b c\"}",
            ])
        );
        // An answer for another program, or none (macOS, Linux, a launcher
        // that is not npm's), leaves the program named by its name.
        let codex = crate::engine::StartProgram {
            name: "codex".into(),
            ..file
        };
        assert_eq!(named_by_file(resume.clone(), Some(&codex)), resume);
        assert_eq!(named_by_file(resume.clone(), None), resume);
        assert!(named_by_file(Vec::new(), Some(&codex)).is_empty());
    }

    #[test]
    fn a_resume_types_the_session_or_the_last_conversation() {
        let catalog = catalog();
        let claude = definition(&catalog, "claude").unwrap();
        assert_eq!(claude.id, "claude-code");
        assert_eq!(kind_name(claude), "claude");
        assert_eq!(
            resume_argv(claude, Some("abc")).unwrap(),
            ["claude", "--resume", "abc"]
        );
        assert_eq!(resume_argv(claude, None), None);
        let gemini = definition(&catalog, "gemini").unwrap();
        assert_eq!(kind_name(gemini), "gemini");
        assert_eq!(
            resume_argv(gemini, None).unwrap(),
            ["gemini", "--resume", "latest"]
        );
        let codex = definition(&catalog, "codex").unwrap();
        let argv: Vec<String> = [
            "codex", "--model", "x", "resume", "s-1", "--", "resume", "s-2",
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        assert_eq!(resumed_in(codex, &argv).as_deref(), Some("s-1"));
        assert_eq!(resumed_in(codex, &argv[..3]), None);
    }

    /// A start records the session its resume names, except for an agent
    /// that reports its session as a file's path and resumes by id: omp's id
    /// would read as another conversation and a woken omp's registration
    /// would be refused. Pi resumed by its file's path records the path;
    /// Claude reports the id it resumes.
    #[test]
    fn a_start_records_its_resumed_session_unless_its_agent_reports_a_path() {
        let catalog = catalog();
        let words = |words: &[&str]| -> Vec<String> {
            words.iter().map(|word| (*word).to_owned()).collect()
        };
        let omp = definition(&catalog, "omp").unwrap();
        let argv = words(&["omp", "--resume", "01a1a635-dc01-749e-b762-b4aa840d457c"]);
        assert!(resumed_in(omp, &argv).is_some());
        assert_eq!(started_session(omp, &argv), None);
        let pi = definition(&catalog, "pi").unwrap();
        for path in ["/home/me/.pi/s.jsonl", "C:\\Users\\me\\.pi\\s.jsonl"] {
            let argv = words(&["pi", "--session", path]);
            assert_eq!(started_session(pi, &argv).as_deref(), Some(path));
        }
        let agy = definition(&catalog, "agy").unwrap();
        let argv = words(&["agy", "--conversation", "c-1"]);
        assert_eq!(resumed_in(agy, &argv).as_deref(), Some("c-1"));
        assert_eq!(started_session(agy, &argv).as_deref(), Some("c-1"));
        let claude = definition(&catalog, "claude").unwrap();
        let argv = words(&["claude", "--resume", "0b8f1f3e-5c2a-4a8e-9a54-2d4c1f6b7e90"]);
        assert_eq!(
            started_session(claude, &argv).as_deref(),
            Some("0b8f1f3e-5c2a-4a8e-9a54-2d4c1f6b7e90")
        );
    }

    #[test]
    fn an_agent_with_screen_rules_hands_its_holder_the_built_in_set() {
        let catalog = catalog();
        let rules = screen_rules(definition(&catalog, "claude").unwrap()).unwrap();
        assert_eq!(rules.agent, "claude-code");
        assert_eq!(rules.sets.len(), 1);
        assert_eq!(rules.sets[0].source, "built-in");
        let manifest: hide_screen_rules::Manifest =
            serde_json::from_str(&rules.sets[0].manifest).unwrap();
        assert!(manifest.compile().is_ok());
        assert!(screen_rules(definition(&catalog, "omp").unwrap()).is_none());
    }
}
