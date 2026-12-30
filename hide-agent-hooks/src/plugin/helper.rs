//! `hide-agent-hooks <agent> <operation>`: what Hide's script file in an
//! agent's own folder asks (`hide_agent_hooks::plugin`): Pi's and omp's
//! extension (`pi`, `omp`) and Hermes's and OpenCode's plugins (`hermes`,
//! `opencode`). Each operation
//! reads one JSON object on stdin, prints one on stdout and exits 0; a failure
//! answers `{}`, the script then changes nothing, and the cause goes to the
//! same private diagnostic the other hooks use.
//!
//! The operations reuse the Claude Code and Codex hook's parts: the letter
//! intake (`delivery`), the guards (`guardrails`, `plan_record`,
//! `opener_guard`), the pane counts (`counters`, `report`) and Project Memory
//! (`memory`). What differs is only the transport: these agents have no
//! command hook, so the script hands over the facts a hook payload would
//! carry. What each agent gets follows its adapter declaration.
//!
//! An agent whose conversations share one background process asks from no
//! pane: the helper first asks the daemon which pane shows the conversation
//! it was started for (`HIDE_SESSION`) and speaks for that one, and its
//! answer names it (`pane`). A conversation no pane shows gets the guards of
//! its project and nothing else, and what its model calls spent is kept as any
//! other's (`usage`); `opening` says that a pane which just opened may still
//! turn out to show it.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hide_agent_adapter::usage::{Support, TokenSource};
use hide_agent_adapter::{
    ADAPTERS, AgentAdapter, HookDialect, HookInstall, PluginDialect, SessionFormat,
};
use hide_agent_hooks::delivery::{self, Intake, Prompt};
use hide_agent_hooks::hook_request::{HookCommand, PANE_OPENING, PullPoint};
use hide_agent_hooks::memory::{self, HookMemoryOutcome, MemoryRequest, memory_context_until};
use hide_agent_hooks::plugin::BUDGETS;
use hide_agent_hooks::runtime::HookEvent;
use hide_agent_hooks::turn_letters::Turn;
use hide_agent_hooks::{counters, guardrails, report, usage_calls};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::workspace_context;

/// The time to answer in of a question its script waits `budget` for, which
/// also pays for this process starting.
const fn inside(budget: u64) -> Duration {
    Duration::from_millis(budget - 200)
}
const PROMPT_BUDGET: Duration = inside(BUDGETS.prompt);
const TOOL_BUDGET: Duration = inside(BUDGETS.tool);
const LETTERS_BUDGET: Duration = inside(BUDGETS.letters);
const CONFIRM_BUDGET: Duration = inside(BUDGETS.report);
const INPUT_LIMIT: u64 = 256 * 1024;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Input {
    session_id: Option<String>,
    /// The agent's own id for the session, which Memory with its receipts and
    /// the pane's plan record know it by; Pi's and omp's extension names the
    /// session by its file for letters and sends this beside it.
    native_session: Option<String>,
    prompt: Option<String>,
    cwd: Option<PathBuf>,
    first: bool,
    /// Whether Memory's session-start capsule is still to be given; Pi's and
    /// omp's extension tracks it apart from the guidance.
    memory_first: Option<bool>,
    letters: Vec<String>,
    tool: Option<String>,
    command: Option<String>,
    /// A file tool's own arguments, as the host hands them to the script,
    /// for the guardrails (`hide_agent_hooks::guardrails::payload`).
    args: Option<Value>,
    working: u32,
    done: u32,
    /// The running subagents the script names, part of `working`: each one's
    /// id, the kind and task its agent gave it and when it started (the
    /// `subagents` operation).
    running: Vec<report::HookSubagent>,
    /// Why the script in a pane cannot tell which conversation the pane shows
    /// (the `session` operation), so the pane gets nothing: kept as the
    /// hook's failure, which Settings and `doctor` show.
    unnamed: Option<String>,
    /// The command that starts the agent's shared process again, from a pane
    /// whose shared process started before this script's file was written (the
    /// `session` operation), and when it started, in seconds since 1970. Unless
    /// an earlier script answers there, it runs without one: kept as the
    /// hook's failure until one does.
    start_again: Option<String>,
    process_started: f64,
    /// The turn the script saw the session's own events start, end or wait
    /// in (the `turn` operation).
    turn: Option<report::HookTurn>,
    /// Why the turn that ended failed, for one whose host said so.
    failed: Option<report::TurnFailure>,
    /// The script tells, with a waiting turn, when something covers the
    /// agent's prompt and when it goes (`HookStatusReport::tells_cover`, the
    /// `session` and `turn` operations).
    tells_cover: bool,
    /// The model calls the script saw answered, each as the host's hook told
    /// it (the `usage` operation).
    calls: Vec<Value>,
    /// Helper calls the script skipped at its cap or gave up on since its last
    /// call: recorded here, since the script has no log of its own.
    lost: u32,
    /// The version of the script that asks; one the helper cannot answer
    /// ([`Agent::answers`]) gets nothing (B13).
    version: Option<u32>,
    /// The script only guards this session: it runs outside a pane Hide manages, or
    /// is an agent started in another agent's shell, which a pane variable
    /// it inherited does not make the pane's own (PRD agent-guardrails B22).
    guard_only: bool,
}

/// The agent a script speaks for: its adapter row, whose id the guard log and
/// Memory know it by, and what that row says of its script.
pub struct Agent {
    adapter: &'static AgentAdapter,
    dialect: PluginDialect,
    /// The hook dialect its tool calls are read in.
    hook_dialect: HookDialect,
}

impl Agent {
    /// The agents with a script.
    pub fn all() -> impl Iterator<Item = Self> {
        Self::among(ADAPTERS.iter())
    }

    /// The agents of `rows` whose hook is a script of Hide's.
    fn among(rows: impl Iterator<Item = &'static AgentAdapter>) -> impl Iterator<Item = Self> {
        rows.filter_map(|adapter| match (adapter.hook, adapter.guard) {
            (HookInstall::Plugin(dialect), Some(hook_dialect)) => Some(Self {
                adapter,
                dialect,
                hook_dialect,
            }),
            _ => None,
        })
    }

    /// The agent whose script calls the helper by `name`.
    pub fn parse(name: &str) -> Option<Self> {
        Self::all().find(|agent| agent.runtime() == name)
    }

    pub fn runtime(&self) -> &'static str {
        self.adapter.id
    }

    /// Whether the agent's conversations share one background process, so its
    /// script runs in no pane.
    pub fn shares_a_process(&self) -> bool {
        self.adapter.definition.shared.is_some()
    }

    /// Whether a script of `version` is answered: the one this build writes,
    /// or an older one an agent loaded before an update of Hide and still
    /// runs. A newer build's is not, whose words this one does not know.
    fn answers(&self, version: Option<u32>) -> bool {
        let script = self.script();
        version.is_some_and(|version| (script.oldest_answered..=script.version).contains(&version))
    }

    /// The script this build writes for the agent.
    fn script(&self) -> &'static hide_agent_hooks::plugin::PluginFile {
        hide_agent_hooks::plugin::of(self.dialect).entry()
    }

    /// The session Memory, the core and the plan record know: Pi's and omp's
    /// file path is not what their session reader keys a receipt by, so it is
    /// the agent's own id the extension sends beside it.
    fn native_session_of(&self, input: &Input) -> Option<String> {
        input
            .native_session
            .clone()
            .filter(|id| delivery::valid_session(id))
    }
}

/// Where the conversation this helper was started for stands.
#[derive(PartialEq)]
enum Placed {
    /// The pane that shows it, which the helper speaks for.
    In(String),
    /// In none yet, while a pane that just opened may still say it shows it.
    Opening,
    Nowhere,
}

/// Asks the daemon for the pane, and takes it as the one the helper speaks
/// for.
fn placed(home: &Path, deadline: Instant) -> Placed {
    let answer = match delivery::answer_of(HookCommand::Registration {}, deadline).0 {
        Ok(answer) if answer["reason"] == PANE_OPENING => return Placed::Opening,
        Ok(answer) => answer,
        Err(failure) => {
            delivery::diagnose_failure(home, &failure);
            return Placed::Nowhere;
        }
    };
    let Some(pane) = answer["result"]["pane_id"]
        .as_str()
        .filter(|pane| !pane.is_empty())
    else {
        return Placed::Nowhere;
    };
    hide_agent_hooks::pane::speak_for(pane.to_owned());
    Placed::In(pane.to_owned())
}

/// Answers one operation of `agent`'s script.
pub fn run(agent: &Agent, operation: Option<&str>, started: Instant) {
    let Some(home) = hide_platform::host::home_dir().ok() else {
        answer(&json!({}));
        return;
    };
    let mut bytes = Vec::new();
    let input = std::io::stdin()
        .take(INPUT_LIMIT)
        .read_to_end(&mut bytes)
        .ok()
        .and_then(|_| serde_json::from_slice::<Input>(&bytes).ok());
    let Some(input) = input else {
        delivery::diagnose(&home, "format");
        answer(&json!({}));
        return;
    };
    if input.lost > 0 {
        delivery::diagnose(&home, "plugin");
    }
    // Tokens are an account's, whichever pane shows the conversation or none.
    // A script of another build tells them too: it can run on for days in a
    // process an update found open, and nothing can count those days later.
    if operation == Some("usage")
        && let Support::Supported(source @ TokenSource::HermesHook) = agent.adapter.usage.tokens
    {
        answer(&usage(&home, source.format(), input.calls));
        return;
    }
    if !agent.answers(input.version) {
        if operation == Some("turn") {
            if agent.shares_a_process() {
                placed(&home, started + LETTERS_BUDGET);
            }
            untold(&home, agent, &input, started);
        }
        answer(&json!({}));
        return;
    }
    // Outside every pane but the guards, which hold in any session of a
    // guarded project.
    let shown = agent
        .shares_a_process()
        .then(|| placed(&home, started + LETTERS_BUDGET));
    // The shared process asks these for each conversation it opens or runs.
    if shown.is_some()
        && matches!(operation, Some("start" | "prompt"))
        && report::shared_process_answers(&home, agent.runtime()).is_err()
    {
        delivery::diagnose(&home, "shared_process_record");
    }
    let nowhere = match shown {
        Some(Placed::Nowhere) => Some(json!({ "pane": null })),
        // The script asks a prompt again in a moment.
        Some(Placed::Opening) => Some(json!({ "pane": null, "opening": true })),
        _ => None,
    };
    if let Some(nowhere) = &nowhere
        && operation != Some("tool")
    {
        answer(nowhere);
        return;
    }
    let mut output = match operation {
        Some("start") => start(),
        Some("prompt") => prompt(&home, agent, input, started + PROMPT_BUDGET),
        Some("confirm") => confirm(&home, input, started + CONFIRM_BUDGET),
        Some("tool") => {
            // A session no prompt places, such as a print run in a pane, is
            // told by its first call's answer.
            let guard_only = input.guard_only;
            let mut answer = tool(&home, agent, input, started + TOOL_BUDGET);
            if !guard_only {
                place_plan(&home, &mut answer);
            }
            answer
        }
        Some("letters") if agent.adapter.tool_letters.is_some() => {
            letters(&home, agent, input, started + LETTERS_BUDGET)
        }
        Some("subagents") if agent.adapter.subagent_counts.is_some() => {
            subagents(&home, agent, input, started)
        }
        Some("turn") => turn(&home, agent, input, started),
        Some("session") => session_start(&home, agent, input, started),
        _ => json!({}),
    };
    match shown {
        Some(Placed::In(pane)) => output["pane"] = json!(pane),
        Some(_) => output["pane"] = Value::Null,
        None => {}
    }
    answer(&output);
}

/// Keeps the model calls for the usage ledger. `counted` says the script may
/// forget them; without it the script tells the same calls again, and the
/// ledger counts a call told twice once.
fn usage(home: &Path, format: SessionFormat, calls: Vec<Value>) -> Value {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    let mut events = Vec::with_capacity(calls.len());
    for call in calls {
        match hide_session::usage::hermes::event(call) {
            Ok(event) => events.push(event),
            // Told again it would say the same.
            Err(_) => {
                delivery::diagnose(home, "usage_call");
            }
        }
    }
    match usage_calls::keep(home, format, &events, now) {
        Ok(early) => {
            if early > 0 {
                delivery::diagnose(home, "usage_capacity");
            }
            json!({ "counted": true })
        }
        Err(_) => {
            delivery::diagnose(home, "usage_record");
            json!({})
        }
    }
}

fn answer(value: &Value) {
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{value}").and_then(|_| stdout.flush());
}

fn pane() -> Option<String> {
    hide_agent_hooks::pane::from_env()
}

fn session(input: &Input) -> Option<String> {
    input
        .session_id
        .clone()
        .filter(|id| delivery::valid_session(id))
}

/// The guidance a session start gets, read once when the agent loads the
/// script or starts its session, and attached to each new root session's first
/// prompt.
fn start() -> Value {
    json!({
        "context": hide_agent_hooks::session_start_context(
            hide_agent_hooks::runtime::Caller::current(),
            None,
            None,
            None,
            workspace_context::live_context().as_deref(),
        ),
    })
}

/// Memory and the letters waiting for this pane's agent, asked at once and
/// both in before the answer. Nothing is confirmed here: the script confirms
/// after the agent stored the prompt that carries them (`confirm`), so a
/// letter whose prompt was lost stays pending. The pull names the prompt by
/// its digest, by which the core knows a bell's turn from the operator's own,
/// and a prompt the core had no time to answer stays owed to its turn, whose
/// next tool result asks again (`hide_agent_hooks::turn_letters`).
fn prompt(home: &Path, agent: &Agent, input: Input, deadline: Instant) -> Value {
    let Some(session) = session(&input) else {
        return json!({});
    };
    let prompt = Prompt {
        digest: input.prompt.as_deref().map(delivery::prompt_digest),
        session: Some(session.clone()),
        native: agent.native_session_of(&input),
    };
    let memory_deadline = (Instant::now() + memory::MEMORY_BUDGET).min(deadline);
    let (memory, memory_start, intake) = std::thread::scope(|scope| {
        let asking = agent.adapter.memory.is_some().then(|| {
            std::thread::Builder::new()
                .name("hide-plugin-memory".to_owned())
                .spawn_scoped(scope, || {
                    prompt_memory(home, agent, &input, memory_deadline)
                })
                .map_err(|_| ())
        });
        let pulled = delivery::pull(deadline, &prompt);
        if let Some(turn) = Turn::of(home, agent.hook_dialect, &session) {
            let answered = !pulled.as_ref().is_err_and(delivery::Failure::transient);
            turn.prompted(prompt.digest.as_deref(), answered);
        }
        let intake = pulled.unwrap_or_else(|failure| {
            delivery::diagnose_failure(home, &failure);
            None
        });
        let (memory, start) = match asking {
            Some(Ok(asked)) => asked.join().unwrap_or_else(|_| {
                memory::record_panic(home);
                (None, false)
            }),
            Some(Err(())) | None => (None, false),
        };
        (memory, start, intake)
    });
    let mut context = memory.unwrap_or_default();
    let mut letters = Vec::new();
    if let Some(Intake {
        context: text, ids, ..
    }) = intake
    {
        context.push_str(&text);
        letters = ids;
    }
    let mut answer = json!({
        "context": context, "letters": letters, "memory_start": memory_start,
    });
    place_plan(home, &mut answer);
    answer
}

/// Says where a prompt's pull and every `hide task` command keep the pane's
/// plan: a script looks at it before a write or a command, so a plan put up or
/// approved in the middle of a turn counts from the next call. A script that
/// was not told, or whose path is no text, asks about each.
fn place_plan(home: &Path, answer: &mut Value) {
    let record =
        pane().and_then(|pane| hide_agent_hooks::plan_record::record_path(home, &pane).ok());
    if let Some(record) = record.as_deref().and_then(Path::to_str) {
        answer["plan_record"] = json!(record);
    }
}

/// The Memory capsule for this prompt, signed for the session Memory knows,
/// and whether the session-start index was answered, which tells the script
/// to stop asking for it once the message carrying this prompt is written.
/// The first prompt carries the index and the cards its own words match,
/// since these hosts have no hook of their own at session start.
fn prompt_memory(
    home: &Path,
    agent: &Agent,
    input: &Input,
    deadline: Instant,
) -> (Option<String>, bool) {
    let Some(memory_session) = agent.native_session_of(input) else {
        // A script of this build always sends the host's id; Memory without
        // it would be signed for a session no reader knows.
        delivery::diagnose(home, "plugin");
        return (None, false);
    };
    let request = |event| MemoryRequest {
        runtime_id: agent.runtime(),
        event,
        prompt: input.prompt.clone(),
        session_id: Some(memory_session.clone()),
    };
    let mut start = false;
    let mut context = String::new();
    // The Hide global instruction comes with the session-start ask, in its
    // own slot outside Memory's quota (PRD memory-self-improve D-31).
    let mut global = None;
    // The Project's other sessions come with it too, once.
    let mut sessions = None;
    if input.memory_first.unwrap_or(input.first) {
        let index = memory_context_until(request(HookEvent::SessionStart), home, deadline);
        start = matches!(
            index.outcome,
            HookMemoryOutcome::Provided { .. } | HookMemoryOutcome::Empty
        );
        context.push_str(index.context.as_deref().unwrap_or_default());
        // Once a session: with the start guidance, or with the session-start
        // capsule when the guidance came first; Memory off answers no
        // capsule, so a later prompt does not carry it again.
        global = index.global.filter(|_| input.first || start);
        sessions = hide_agent_hooks::runtime::open_sessions_within_limit(
            global.as_deref(),
            index.context.as_deref(),
            index.sessions.as_deref().filter(|_| input.first || start),
        )
        .map(str::to_owned);
    }
    let prompt = memory_context_until(request(HookEvent::UserPromptSubmit), home, deadline);
    let body = prompt.context.as_deref().unwrap_or_default();
    let (context, index_kept) = memory::bounded_capsule(&context, body);
    // The session's open questions ride outside Memory's quota, last.
    let parts = [global, context, sessions, prompt.asks];
    let context = parts
        .iter()
        .any(Option::is_some)
        .then(|| parts.into_iter().flatten().collect::<String>());
    (context, start && index_kept)
}

/// The letters the pane's agent gets at one of its tool results: those due
/// while it works (PRD letters-to-busy-agents D-02) and those of the bell
/// that opened its turn, when the prompt had no time for them
/// ([`Turn::pull`]). The script writes them with the result and confirms
/// them, as it does a prompt's, once the host stored that message. Nothing is
/// due for a resting agent or a letter still waiting, and the answer then
/// carries no context.
fn letters(home: &Path, agent: &Agent, input: Input, deadline: Instant) -> Value {
    let Some(session) = session(&input) else {
        return json!({});
    };
    let later = Turn::of(home, agent.hook_dialect, &session).and_then(|turn| {
        turn.pull(PullPoint::Tool, deadline, |_, letters| {
            Some(letters.to_owned())
        })
    });
    later.map_or_else(
        || json!({ "context": "", "letters": [] }),
        |later| json!({ "context": later.answer, "letters": later.ids() }),
    )
}

fn confirm(home: &Path, input: Input, deadline: Instant) -> Value {
    if input.letters.is_empty() || !delivery::valid_letter_ids(&input.letters) {
        return json!({});
    }
    // One that misses is kept for the core as a prompt hook's is.
    match delivery::confirm_or_owe(home, &input.letters, input.session_id.as_deref(), deadline) {
        Ok(()) => json!({ "confirmed": input.letters }),
        Err(_) => json!({}),
    }
}

/// The project's guardrails for a shell or file tool, the opener guard for
/// the shell (`bash`, Hermes's `terminal`, OpenCode's `shell`): `deny`
/// carries the reason the script refuses with, and every other outcome lets
/// the call run, as the Claude Code and Codex guards do.
fn tool(home: &Path, agent: &Agent, input: Input, deadline: Instant) -> Value {
    let runtime = agent.runtime();
    let pane = pane();
    let call = || {
        let tool = input.tool.as_deref()?;
        let args = input.args.clone().or_else(|| {
            input
                .command
                .as_ref()
                .map(|command| json!({ "command": command }))
        })?;
        Some(guardrails::payload::ToolCall {
            action: guardrails::payload::action(agent.hook_dialect, tool, &args)?,
            cwd: input.cwd.clone(),
        })
    };
    // No agent writes the Hide global instruction (PRD memory-self-improve
    // D-07), in any session or project.
    if let Some(reason) =
        call().and_then(|call| hide_agent_hooks::global_guard::refusal(home, &call))
    {
        hide_agent_hooks::global_guard::record_refusal(home, runtime, pane.as_deref());
        return json!({ "deny": reason });
    }
    // The guardrails hold in any session of a guarded project, a pane or not
    // (PRD agent-guardrails B22); the guards after them only in one.
    if let Some(mut reason) = guardrails::refusal_for(home, runtime, pane.as_deref(), call) {
        let unnamed = call().is_some_and(|call| call.action == guardrails::Action::UnreadWrite);
        if unnamed && input.version < Some(agent.script().version) {
            reason.push_str(
                " This agent runs the script of an earlier Hide, which may hand on fewer names than today's: the operator can start the agent again.",
            );
        }
        return json!({ "deny": reason });
    }
    // The pane's plan record: a plan waiting for review, a mission's scope
    // and Hide's own history rule (PRD hide-plan D-15), read from the file
    // the prompt's pull wrote for the same session.
    if let Some(pane) = pane.as_deref().filter(|_| !input.guard_only)
        && let Some(context) = hide_agent_hooks::plan_record::read(
            home,
            pane,
            agent.native_session_of(&input).as_deref(),
        )
        && let Some(refused) =
            call().and_then(|call| hide_agent_hooks::plan_record::refusal(&context, &call.action))
    {
        hide_agent_hooks::plan_record::record_refusal(home, runtime, pane, refused);
        return json!({ "deny": refused.reason() });
    }
    // The opener guard holds in a pane and in a Hide Bot seat (ADR 0068).
    let Some(pane) = pane
        .or_else(hide_agent_hooks::pane::caller)
        .filter(|_| !input.guard_only)
    else {
        return json!({});
    };
    let Some(program) = workspace_context::cli_program() else {
        return json!({});
    };
    let Some(guardrails::Action::Shell { command, syntax }) = call().map(|call| call.action) else {
        return json!({});
    };
    let refusal = hide_agent_hooks::opener_guard::pane_refusal(
        home, runtime, &pane, &command, syntax, &program, deadline,
    );
    refusal.map_or_else(|| json!({}), |reason| json!({ "deny": reason }))
}

/// The pane's subagent counts as the script keeps them, stored and reported to
/// the core the way the Claude Code and Codex hooks report theirs.
fn subagents(home: &Path, agent: &Agent, input: Input, started: Instant) -> Value {
    let Some(pane) = pane() else {
        return json!({});
    };
    let counts = counters::PaneCounters {
        working: input.working,
        done: input.done,
    };
    let who = reporter(agent, &input);
    // A refused record write does not keep the session's identity from the
    // core: the counts it carried are left out instead (engineering rules 4
    // and 10).
    let stored = counters::store(home, &pane, counts, &input.running, who);
    let outcome = report::report(
        &report::HookStatusReport {
            runtime: agent.runtime().to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: who.session.map(str::to_owned),
            turn: None,
            counts: stored.is_ok().then_some(report::HookCounts {
                working: counts.working,
                done: counts.done,
            }),
            subagents: stored
                .as_ref()
                .ok()
                .map(|running| report::reported_subagents(running)),
            session_start: false,
            waiting: None,
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        },
        started + report::REPORT_TIMEOUT,
    );
    let record_error = stored
        .err()
        .map(|error| format!("the pane's count could not be stored: {error}"))
        .map_or(Ok(()), Err);
    let outcome = report::outcome(record_error, outcome);
    report::record_and_say(home, &pane, agent.runtime(), "subagent count", &outcome);
    json!({ "reported": outcome.is_ok() })
}

/// The turn of the script's own session: working, done, waiting on a
/// permission, or at rest after an interrupt (PRD engine-bundle-1 D-10).
fn turn(home: &Path, agent: &Agent, input: Input, started: Instant) -> Value {
    let (Some(pane), Some(turn)) = (pane(), input.turn) else {
        return json!({});
    };
    if input.guard_only {
        return json!({});
    }
    let who = reporter(agent, &input);
    let counted = agent.adapter.subagent_counts.is_some();
    // The turn comes from the script's own event, so a refused record write
    // keeps its report and leaves out only the counts the record held
    // (engineering rules 4 and 10).
    let kept = counters::apply(
        home,
        &pane,
        counters::Change::None,
        who,
        counters::Said::Turn(turn),
        None,
        counters::Told::default(),
    );
    let reported = report::report(
        &report::HookStatusReport {
            runtime: agent.runtime().to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: who.session.map(str::to_owned),
            turn: Some(turn),
            counts: kept.as_ref().ok().and_then(|applied| {
                counted.then_some(report::HookCounts {
                    working: applied.counters.working,
                    done: applied.counters.done,
                })
            }),
            subagents: kept.as_ref().ok().and_then(|applied| {
                counted.then(|| report::reported_subagents(&applied.subagents))
            }),
            session_start: false,
            waiting: None,
            account: None,
            refused: input
                .failed
                .clone()
                .filter(|_| turn == report::HookTurn::Done)
                .map(|failed| (failed.again, report::HookRefusal::from(failed)))
                // An error told again would have the agent sent on its way
                // once more; a used-up account is as used up as before.
                .filter(|(again, refused)| !again || refused.kind == report::RefusalKind::Limit)
                .map(|(_, refused)| refused),
            asked: None,
            background: None,
            tells_cover: Some(input.tells_cover),
        },
        started + report::REPORT_TIMEOUT,
    );
    let record_error = kept
        .err()
        .map(|error| format!("the pane's record could not be changed: {error}"))
        .map_or(Ok(()), Err);
    let outcome = report::outcome(record_error, reported);
    report::record_and_say(home, &pane, agent.runtime(), "turn", &outcome);
    json!({ "reported": outcome.is_ok() })
}

/// A turn from a script the helper cannot answer, which still runs in an agent
/// an update found open: none of its turns is taken, so nothing says any more
/// when its prompt is covered, and the core stops ringing the pane. It is kept
/// as the hook's failure, which Settings and `doctor` show.
fn untold(home: &Path, agent: &Agent, input: &Input, started: Instant) {
    let Some(pane) = pane().filter(|_| !input.guard_only) else {
        return;
    };
    let outcome = report::report(
        &report::HookStatusReport {
            runtime: agent.runtime().to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: reporter(agent, input).session.map(str::to_owned),
            turn: None,
            counts: None,
            subagents: None,
            session_start: false,
            waiting: None,
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: Some(false),
        },
        started + report::REPORT_TIMEOUT,
    );
    let unanswered = format!(
        "the agent runs a script of another Hide (version {}), which this one does not answer; start the agent again",
        input
            .version
            .map_or_else(|| "none".to_owned(), |version| version.to_string())
    );
    let outcome = report::outcome(Err(unanswered), outcome);
    report::record_and_say(home, &pane, agent.runtime(), "turn", &outcome);
}

/// The session the pane's agent started or was switched to, reported as a
/// command hook's session start is, so the core knows the pane's session
/// before its first turn and letters and the inbox reach it from the start
/// (PRD engine-bundle-4-herdr-removal, mission c3): on the core's own engine
/// nothing else names it. The counts are the
/// script's to send; a session start says nothing of them.
fn session_start(home: &Path, agent: &Agent, input: Input, started: Instant) -> Value {
    let Some(pane) = pane() else {
        return json!({});
    };
    if let Some(why) = &input.unnamed {
        let outcome = report::outcome(Ok(()), Err(format!("the conversation it shows: {why}")));
        report::record_and_say(home, &pane, agent.runtime(), "session start", &outcome);
        return json!({ "reported": false });
    }
    if let Some(command) = &input.start_again {
        let since = Duration::try_from_secs_f64(input.process_started)
            .ok()
            .and_then(|started| UNIX_EPOCH.checked_add(started))
            .unwrap_or(UNIX_EPOCH);
        match report::shared_process_answered_since(home, agent.runtime(), since) {
            Ok(true) => return json!({ "reported": true }),
            Ok(false) => {}
            Err(_) => {
                delivery::diagnose(home, "shared_process_record");
                return json!({ "reported": false });
            }
        }
        let outcome = report::outcome(
            Ok(()),
            Err(format!(
                "{} was running before Hide's {} was put in: guidance, letters and guards begin once `{command}` was run, or once it ended by itself",
                agent.adapter.label,
                agent.dialect.noun().to_lowercase(),
            )),
        );
        report::record_and_say(
            home,
            &pane,
            agent.runtime(),
            report::SHARED_PROCESS,
            &outcome,
        );
        return json!({ "reported": false });
    }
    let who = reporter(agent, &input);
    if input.guard_only || who.session.is_none() {
        return json!({});
    }
    // The session's identity is what the core binds a start by, and it comes
    // from the script's own call, so a refused record write does not keep it
    // back (engineering rules 4 and 10).
    let kept = counters::apply(
        home,
        &pane,
        counters::Change::None,
        who,
        counters::Said::Nothing,
        None,
        counters::Told::default(),
    );
    let reported = report::report(
        &report::HookStatusReport {
            runtime: agent.runtime().to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: who.session.map(str::to_owned),
            turn: None,
            counts: None,
            subagents: None,
            session_start: true,
            waiting: None,
            // The plugin's helper runs in the agent's own environment.
            account: hide_agent_hooks::account::reported_variables(agent.runtime(), |name| {
                std::env::var_os(name)
            }),
            refused: None,
            asked: None,
            background: None,
            tells_cover: Some(input.tells_cover),
        },
        started + report::REPORT_TIMEOUT,
    );
    let record_error = kept
        .err()
        .map(|error| format!("the pane's record could not be changed: {error}"))
        .map_or(Ok(()), Err);
    let outcome = report::outcome(record_error, reported);
    report::record_and_say(home, &pane, agent.runtime(), "session start", &outcome);
    json!({ "reported": outcome.is_ok() })
}

/// The script's session as the pane record and the core key it.
fn reporter<'a>(agent: &Agent, input: &'a Input) -> counters::Reporter<'a> {
    counters::Reporter {
        agent: Some(agent.runtime()),
        session: input
            .session_id
            .as_deref()
            .filter(|id| delivery::valid_session(id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An agent as the next one with a script comes: one more row. Its `hook`
    /// and its `guard` are two agents', so neither can be taken for the other.
    static NEXT: AgentAdapter = AgentAdapter {
        id: "next-agent",
        hook: hide_agent_adapter::AgentId::Pi.adapter().hook,
        ..*hide_agent_adapter::AgentId::Hermes.adapter()
    };

    #[test]
    fn a_new_row_with_a_script_is_all_the_helper_and_the_guards_know_an_agent_by() {
        assert!(Agent::parse("next-agent").is_none());
        let agent = Agent::among(ADAPTERS.iter().chain([&NEXT]))
            .find(|agent| agent.runtime() == "next-agent")
            .expect("the row is the agent's whole entry");
        // The script is the one its `hook` names, not its `guard`'s.
        assert!(agent.answers(Some(hide_agent_hooks::pi_extension::VERSION)));
        assert!(!agent.answers(Some(hide_agent_hooks::hermes_plugin::VERSION)));

        let folder = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(folder.path()).unwrap();
        let (home, project) = (root.join("home"), root.join("project"));
        std::fs::create_dir_all(&project).unwrap();
        let policy = guardrails::policy_path(&home);
        std::fs::create_dir_all(policy.parent().unwrap()).unwrap();
        let rules = json!({
            "worktree_folder": false, "base_branch": false, "agent_merge": false,
            "git_commands": false, "files": true, "paths": ["*.key"],
        });
        std::fs::write(
            policy,
            json!({ "version": 1, "projects": [{ "root": project, "rules": rules }] }).to_string(),
        )
        .unwrap();
        // A tool only the dialect its `guard` names judges.
        let spoken = |name: &str| {
            let call = Input {
                tool: Some("text_to_speech".to_owned()),
                args: Some(json!({ "text": "words", "output_path": project.join(name) })),
                cwd: Some(project.clone()),
                guard_only: true,
                ..Input::default()
            };
            tool(&home, &agent, call, Instant::now() + TOOL_BUDGET)
        };
        let refused = spoken("server.key");
        assert!(
            refused["deny"]
                .as_str()
                .is_some_and(|reason| reason.contains("\"Guard files\" protection is on")),
            "{refused}"
        );
        assert_eq!(spoken("speech.mp3"), json!({}));
    }
}
