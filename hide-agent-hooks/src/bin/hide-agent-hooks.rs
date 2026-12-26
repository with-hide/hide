//! Hide's agent-hook helper.
//!
//! Two jobs, and a hard line between them:
//!
//! - `hook` is what the installed hook entry runs. It counts one event for
//!   the pane it fired in and reports the pane's turn and totals to the core
//!   through hided (`hide_agent_hooks::report`). It never
//!   writes a runtime's configuration and never fails loudly: an agent turn
//!   must not break because Hide could not count something.
//! - `doctor` prints the same hook-install judgement the Settings diagnosis
//!   shows, so the state can be read without launching the app (PRD B30).
//!
//! Installing and removing are deliberately absent. They change a file the
//! operator owns, and the only paths authorised to do that are Hide's first
//! run and the Settings action the operator pressed (PRD D-25, D-31, B28).

#![allow(
    clippy::disallowed_macros,
    reason = "the command line of a hook helper: what it prints to standard error is read by the agent runtime or the person who ran it"
)]

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use hide_agent_adapter::HookDialect;
use hide_agent_hooks::counters::{self, Change, Reporter, Said, SubagentInput, Told};
use hide_agent_hooks::diagnosis::Diagnosis;
use hide_agent_hooks::guidance::{self, GuidanceAgent};
use hide_agent_hooks::report::{self, HookCounts, HookRefusal, HookStatusReport, HookTurn};
use hide_agent_hooks::runtime::{AgentRuntime, HookEvent};
use hide_agent_hooks::{antigravity, basic};
use hide_platform::process::{OwnedChild, OwnerWatch};

const PROMPT_BUDGET: Duration = Duration::from_millis(1_850);
/// How long the opener guard waits for the daemon's answer, inside the entry's
/// own eight second timeout. It is spent only for a call that hands a result
/// to the system opener, so an ordinary shell call never waits on it.
const GUARD_BUDGET: Duration = Duration::from_millis(2_500);
/// How long the guards wait for the tool call's payload.
const GUARD_PAYLOAD_BUDGET: Duration = Duration::from_millis(500);
const INTAKE_BUDGET: Duration = Duration::from_millis(1_650);
/// How long a prompt hook waits for the runtime's payload to learn whether
/// the prompt was Hide's bell. A producer that never closes stdin costs this
/// and no more, and the prompt is then treated as the operator's.
const PROMPT_PAYLOAD_BUDGET: Duration = Duration::from_millis(500);

#[path = "../workspace_context.rs"]
mod workspace_context;

#[path = "../plugin/helper.rs"]
mod plugin_helper;

fn main() -> ExitCode {
    let started = Instant::now();
    // Guarded launches acknowledge ownership before parsing, filesystem work
    // or runtime stdin. Keep this guard until all output and intake finish.
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let owner_watch = match OwnerWatch::from_launch() {
        Ok(watch) => watch,
        // Exit 2 from a `PreToolUse` hook refuses the tool call. The outer hook
        // is what an agent runs, and it must never end that way; the inner one
        // is only ever started by it. A script of Hide's in an agent's folder
        // reads any exit as no answer, and an agent's call is never failed by
        // Hide's helper. Cursor's permission hooks get their allow, since
        // Cursor reads output that is not a valid answer as a refusal.
        Err(_) if agent_call(&arguments) => return nothing_to_say(&arguments),
        Err(_) => return ExitCode::from(2),
    };
    // A pane another Hide installation on this account started is that
    // installation's entry's to answer (docs/agent-hooks.md, More than one
    // Hide on an account): this one says nothing and reports nothing.
    if agent_call(&arguments) && hide_agent_hooks::route::foreign_pane() {
        return nothing_to_say(&arguments);
    }
    match arguments.first().map(String::as_str) {
        Some("hook") => {
            if argument_value("--event", &arguments)
                .is_some_and(|event| matches!(event.as_str(), "PostToolUse" | "PostToolUseFailure"))
            {
                let payload = std::panic::catch_unwind(read_tool_result).unwrap_or_else(|_| {
                    if let Some(home) = home_directory() {
                        hide_agent_hooks::delivery::diagnose(&home, "format");
                    }
                    None
                });
                let _ = std::panic::catch_unwind(|| {
                    report_recorded_turn(&arguments, payload.as_ref(), started)
                });
                return ExitCode::SUCCESS;
            }
            // Grok and Cursor have no Memory: their hooks carry the opener
            // guard, subagent counts and letters at their declared gaps.
            // Cursor adds session guidance; Grok observes bell submissions
            // and takes letters at the end of a turn too
            // (`hide_agent_hooks::guidance`, `hide_agent_hooks::basic`).
            if let Some(agent) = argument_value("--runtime", &arguments)
                .and_then(|value| GuidanceAgent::from_id(&value))
            {
                if agent == GuidanceAgent::Antigravity {
                    run_antigravity_hook(&arguments, started);
                } else {
                    run_basic_hook(agent, &arguments, started);
                }
                return ExitCode::SUCCESS;
            }
            // An entry an earlier build wrote for an agent Hide no longer
            // supports runs nothing: the kit's retirement takes it out, and
            // until then it must not count a pane or print guidance.
            if argument_value("--runtime", &arguments)
                .is_some_and(|value| GuidanceAgent::is_retired_id(&value))
            {
                return ExitCode::SUCCESS;
            }
            // Cursor and Grok load Claude Code's hooks from
            // `~/.claude/settings.json` beside their own and run both, so under
            // them Claude Code's hook stays out and their own hook is the one
            // that speaks, once (`docs/agent-hooks.md`, Other agents); under
            // OpenCode, which runs it through an operator's bridge plugin,
            // none does, since Hide no longer reads OpenCode.
            if argument_value("--runtime", &arguments).and_then(|value| AgentRuntime::parse(&value))
                == Some(AgentRuntime::ClaudeCode)
                && hide_agent_hooks::runtime::silences_claude_hook(|name| std::env::var_os(name))
            {
                return ExitCode::SUCCESS;
            }
            let event = argument_value("--event", &arguments);
            if event.as_deref() == Some(HookEvent::PreToolUse.name()) {
                // A guard that fails answers like one with nothing to say:
                // the call runs. A panic is one such failure, and it must not
                // end the hook with a code the agent reads as a refusal.
                let payload = std::panic::catch_unwind(|| run_guards(&arguments, started))
                    .unwrap_or_else(|_| {
                        guard_failed(&arguments, "panic");
                        None
                    });
                let _ = std::panic::catch_unwind(|| {
                    report_recorded_turn(&arguments, payload.as_ref(), started)
                });
            } else if event.as_deref() == Some(HookEvent::UserPromptSubmit.name()) {
                run_prompt_hook(&arguments, started);
            } else {
                run_hook(&arguments, started);
            }
            // A hook that could not report is not a failed turn. Its visible
            // outcome is the pane reading as uninstrumented (PRD B32).
            ExitCode::SUCCESS
        }
        // What Hide's script in an agent's own folder asks
        // (`hide_agent_hooks::plugin`): Pi's and omp's extension.
        Some(agent @ ("pi" | "omp")) => {
            let _ = std::panic::catch_unwind(|| {
                plugin_helper::run(agent, arguments.get(1).map(String::as_str), started)
            });
            ExitCode::SUCCESS
        }
        Some("hook-inner") if owner_watch.is_some() => {
            // The outer hook reads whether the prompt was asked for
            // (`run_prompt_inner`); no agent sees this code.
            if run_hook(&arguments, started) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        // An internal operation must never bypass its parent deadline.
        Some("hook-inner") => ExitCode::from(2),
        Some("doctor") => match run_doctor(&arguments) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::from(2)
            }
        },
        _ => {
            eprintln!("{}", usage());
            ExitCode::from(2)
        }
    }
}

/// Whether `arguments` are an agent's call: a hook entry's, or a script of
/// Hide's in an agent's own folder.
fn agent_call(arguments: &[String]) -> bool {
    matches!(
        arguments.first().map(String::as_str),
        Some("hook" | "pi" | "omp")
    )
}

/// The answer of an agent's call that has nothing to say: none, which every
/// agent reads as no decision, but Cursor's permission hooks get their
/// allow, since Cursor reads output that is not a valid answer as a
/// refusal, and agy's tool hook its ask, which agy needs on every path.
fn nothing_to_say(arguments: &[String]) -> ExitCode {
    if cursor_permission_hook(arguments) {
        let _ = print_line(basic::CURSOR_ALLOW);
    }
    if antigravity_tool_hook(arguments) {
        print_line(antigravity::ASK);
    }
    ExitCode::SUCCESS
}

/// A tool's result: nothing is printed and the result is not altered; in a
/// pane the input is read for the call's turn ([`report_recorded_turn`]).
fn read_tool_result() -> Option<(Vec<u8>, bool)> {
    hide_agent_hooks::pane::from_env()?;
    let payload = read_stdin_within(GUARD_PAYLOAD_BUDGET);
    if payload.is_none()
        && let Some(home) = home_directory()
    {
        hide_agent_hooks::delivery::diagnose(&home, "deadline");
    }
    payload
}

fn usage() -> String {
    "usage: hide-agent-hooks hook --runtime <claude-code|codex> \
     --event <SessionStart|UserPromptSubmit|SubagentStart|SubagentStop|Stop|PreToolUse|PostToolUse|PostToolUseFailure> \
     [--memory-injection] [--source <install marker>]\n       \
     hide-agent-hooks hook --runtime grok \
     --event <SessionStart|UserPromptSubmit|PreToolUse|SubagentStart|SubagentStop|Stop> \
     [--source <install marker>]\n       \
     hide-agent-hooks hook --runtime antigravity \
     --event <SessionStart|UserPromptSubmit|PreToolUse|Stop> [--source <install marker>]\n       \
     hide-agent-hooks <pi|omp> <start|prompt|confirm|tool|letters|subagents>\n       \
     hide-agent-hooks doctor [--json]"
        .to_owned()
}

/// Whether this is a Cursor permission hook (`preToolUse`, `subagentStart`)
/// outside Grok: one whose every answer but a refusal must be Cursor's allow.
fn cursor_permission_hook(arguments: &[String]) -> bool {
    argument_value("--runtime", arguments).and_then(|value| GuidanceAgent::from_id(&value))
        == Some(GuidanceAgent::Cursor)
        && argument_value("--event", arguments)
            .and_then(|value| HookEvent::parse(&value))
            .is_some_and(basic::cursor_permission_event)
        && !inside_grok()
}

/// Whether this is agy's tool hook, whose every answer but a refusal must be
/// agy's ask: agy refuses a call whose hook fails or prints what it cannot read.
fn antigravity_tool_hook(arguments: &[String]) -> bool {
    argument_value("--runtime", arguments).and_then(|value| GuidanceAgent::from_id(&value))
        == Some(GuidanceAgent::Antigravity)
        && argument_value("--event", arguments).as_deref() == Some(HookEvent::PreToolUse.name())
}

fn inside_grok() -> bool {
    hide_agent_hooks::runtime::inside_grok(|name| std::env::var_os(name))
}

/// The hook of Grok or Cursor (PRD grok-cursor-hooks): the opener guard on a
/// shell call, the subagent count on the subagent and turn events, and
/// Cursor's guidance at session start. It never fails loudly, and Cursor's
/// permission events get an answer on every path.
fn run_basic_hook(agent: GuidanceAgent, arguments: &[String], started: Instant) {
    let Some(dialect) = agent.dialect() else {
        return;
    };
    let Some(event) =
        argument_value("--event", arguments).and_then(|value| HookEvent::parse(&value))
    else {
        return;
    };
    // Grok runs Cursor's `hooks.json` beside its own file; there only Grok's
    // own hook speaks, so nothing is refused or counted twice (D-05).
    if dialect == HookDialect::Cursor && inside_grok() {
        return;
    }
    // Stop has one payload shared by its intake and subagent count; a
    // session start's names the session it starts.
    let payload = matches!(
        event,
        HookEvent::Stop | HookEvent::UserPromptSubmit | HookEvent::SessionStart
    )
    .then(|| read_stdin_within(GUARD_PAYLOAD_BUDGET))
    .flatten();
    let (answer, intake) = std::panic::catch_unwind(|| match event {
        HookEvent::PreToolUse => basic_tool_call(dialect, agent.id(), started),
        HookEvent::Stop | HookEvent::UserPromptSubmit => {
            basic_turn_event(dialect, event, payload.as_ref(), started)
        }
        HookEvent::SessionStart => (
            guidance::stdout(
                agent,
                &hide_agent_hooks::session_start_context(
                    hide_agent_hooks::runtime::Caller::current(),
                    None,
                    None,
                    None,
                    workspace_context::live_context().as_deref(),
                ),
            ),
            None,
        ),
        _ => (None, None),
    })
    .unwrap_or_else(|_| {
        if event == HookEvent::PreToolUse {
            guard_failed(arguments, "panic");
        }
        (None, None)
    });
    let answer = match answer {
        None if dialect == HookDialect::Cursor && basic::cursor_permission_event(event) => {
            Some(basic::CURSOR_ALLOW.to_owned())
        }
        answer => answer,
    };
    let printed = answer.is_some_and(|answer| print_line(&answer));
    // The letters the answer carries are received once it reached the agent:
    // a flush that failed leaves them pending for the next event.
    if let Some(intake) = intake.filter(|intake| !intake.ids.is_empty())
        && let Some(home) = home_directory()
    {
        if printed {
            let _ = hide_agent_hooks::delivery::confirm_or_owe(
                &home,
                &intake.ids,
                intake.session.as_deref(),
                started + GUARD_BUDGET,
            );
        } else {
            hide_agent_hooks::delivery::diagnose(&home, "stdout");
        }
    }
    let _ = std::panic::catch_unwind(|| report_basic(dialect, event, payload.as_ref(), started));
}

fn basic_turn_event(
    dialect: HookDialect,
    event: HookEvent,
    payload: Option<&(Vec<u8>, bool)>,
    started: Instant,
) -> (Option<String>, Option<hide_agent_hooks::delivery::Intake>) {
    use hide_agent_hooks::delivery;
    let Some((payload, truncated)) = payload else {
        return (None, None);
    };
    if !hide_agent_hooks::pane::from_env().is_some() {
        return (None, None);
    }
    let result = (|| match event {
        HookEvent::UserPromptSubmit
            if dialect
                .adapter()
                .prompt_hook
                .is_some_and(|hook| !hook.context) =>
        {
            let prompt = delivery::read_prompt(payload, *truncated)?;
            if prompt.session.is_none() {
                return Ok(None);
            }
            // Observe-only hooks never print or confirm, even if an older
            // peer accidentally answers with context.
            delivery::pull(started + GUARD_BUDGET, &prompt).map(|_| None)
        }
        HookEvent::Stop
            if dialect.adapter().turn_end_letters.is_some()
                && matches!(
                    basic::grok_stop(payload, *truncated),
                    basic::GrokStop::Running {
                        hook_active: false,
                        ..
                    }
                ) =>
        {
            let Some(session) = basic::session(payload, *truncated, dialect)? else {
                return Ok(None);
            };
            delivery::pull_at_turn_end(started + GUARD_BUDGET, &session)
        }
        _ => Ok(None),
    })();
    match result {
        Ok(Some(intake)) => (
            Some(serde_json::json!({"decision":"block", "reason":intake.context}).to_string()),
            Some(intake),
        ),
        Ok(None) => (None, None),
        Err(failure) => {
            if let Some(home) = home_directory() {
                delivery::diagnose_failure(&home, &failure);
            }
            (None, None)
        }
    }
}

/// A Grok or Cursor tool call: the guards' refusal in the agent's shape, or,
/// when the call runs, the letters due while the agent works as the context
/// the agent reads with the tool's result (PRD letters-to-busy-agents D-02),
/// asked in a pane Hide manages for the session the payload names and confirmed by
/// the caller once printed. Only the tools the agent's matcher names reach
/// this hook (`guidance`), so a letter waits through the others.
fn basic_tool_call(
    dialect: HookDialect,
    runtime_id: &str,
    started: Instant,
) -> (Option<String>, Option<hide_agent_hooks::delivery::Intake>) {
    let Some((payload, truncated)) = read_stdin_within(GUARD_PAYLOAD_BUDGET) else {
        if let Some(home) = home_directory() {
            hide_agent_hooks::guardrails::record_failure(&home, runtime_id, "payload_deadline");
        }
        return (None, None);
    };
    if let Some(reason) = guard_refusal(dialect, runtime_id, started, &payload, truncated) {
        let answer = match dialect {
            HookDialect::Cursor => basic::cursor_deny(&reason),
            // Grok takes Claude Code's refusal envelope.
            _ => hide_agent_hooks::pre_tool::deny_output(&reason),
        };
        return (Some(answer), None);
    }
    let in_pane = hide_agent_hooks::pane::from_env().is_some();
    if !in_pane || dialect.adapter().tool_letters.is_none() {
        return (None, None);
    }
    let session = match basic::session(&payload, truncated, dialect) {
        Ok(Some(session)) => session,
        Ok(None) => return (None, None),
        Err(failure) => {
            if let Some(home) = home_directory() {
                hide_agent_hooks::delivery::diagnose_failure(&home, &failure);
            }
            return (None, None);
        }
    };
    match hide_agent_hooks::delivery::pull_at_tool(started + GUARD_BUDGET, &session) {
        Ok(Some(intake)) => (
            Some(basic::context_answer(dialect, &intake.context)),
            Some(intake),
        ),
        Ok(None) => (None, None),
        Err(failure) => {
            if let Some(home) = home_directory() {
                hide_agent_hooks::delivery::diagnose_failure(&home, &failure);
            }
            (None, None)
        }
    }
}

/// agy's hook (PRD antigravity-first-class; `hide_agent_hooks::antigravity`):
/// the guidance and the Memory index when a conversation starts, the prompt's
/// Memory cards and the pane's letters on a prompt's first model call, the
/// guards on a tool call and the subagent count. A tool call is answered on
/// every path, since agy refuses one whose hook exits nonzero, prints what it
/// cannot read, times out or is missing, and
/// nothing here ends the hook with another code.
fn run_antigravity_hook(arguments: &[String], started: Instant) {
    let Some(event) =
        argument_value("--event", arguments).and_then(|value| HookEvent::parse(&value))
    else {
        return;
    };
    if event == HookEvent::PreToolUse {
        // A payload that does not arrive in time refuses nothing: the call
        // is left to agy's own rules, and the miss is recorded.
        let refusal = std::panic::catch_unwind(|| {
            let (payload, truncated) = read_stdin_within(GUARD_PAYLOAD_BUDGET)?;
            guard_refusal(
                HookDialect::Antigravity,
                GuidanceAgent::Antigravity.id(),
                started,
                &payload,
                truncated,
            )
        })
        .unwrap_or_else(|_| {
            guard_failed(arguments, "panic");
            None
        });
        print_line(&refusal.map_or_else(
            || antigravity::ASK.to_owned(),
            |reason| antigravity::deny(&reason),
        ));
        return;
    }
    let _ = std::panic::catch_unwind(|| antigravity_event(event, started));
}

/// agy's non-tool events, each reading the payload once.
fn antigravity_event(event: HookEvent, started: Instant) {
    let Some(home) = home_directory() else { return };
    let Some((payload, truncated)) = read_stdin_within(PROMPT_PAYLOAD_BUDGET) else {
        return;
    };
    let read = antigravity::Event::read(&payload, truncated);
    let Some(conversation) = read.conversation.clone() else {
        return;
    };
    let runtime = GuidanceAgent::Antigravity.id();
    // A model call of a conversation this agy never opened, such as the
    // account's earlier one (with-hide/hide#3124), is nothing of the pane's:
    // no guidance, no Memory, no letter, and it never stands as the pane's
    // session or counts as its subagent.
    if antigravity::opened_elsewhere(&home, &read, event.name()) {
        return;
    }
    // A subagent's conversation opens with its parent's message, which an
    // agy that does not say who prompted a conversation writes as it starts
    // it; the start waits a moment for that line.
    let parent_wait = if event == HookEvent::SessionStart && read.prompted.is_none() {
        Duration::from_millis(300)
    } else {
        Duration::ZERO
    };
    let parent = antigravity::root_of(&home, &conversation, Instant::now() + parent_wait);
    if parent.is_none() && read.prompted == Some(false) {
        // A subagent whose parent's message agy has not written yet, as at
        // its start and first model call: nothing of the pane's is its, and
        // it is counted from its next model call, when its parent is known.
        return;
    }
    let reporter = |session| Reporter {
        agent: Some(runtime),
        session: Some(session),
    };
    let counted = hide_agent_adapter::adapter(runtime)
        .is_some_and(|adapter| adapter.subagent_counts.is_some());
    let report = |change, who, turn: Option<HookTurn>, told: Told<'_>| {
        report_pane(
            &home,
            event,
            change,
            who,
            Heard {
                told,
                ..Heard::said(turn.map_or(Said::Nothing, Said::Turn))
            },
            counted,
            Instant::now() + report::REPORT_TIMEOUT,
        )
    };
    match (event, parent.as_deref()) {
        // A subagent gets nothing of the pane's: no guidance, no Memory and
        // no letter, which are the pane's own session's. Its start and each of
        // its model calls say it works, and the first that finds its parent
        // counts it (agy 1.5.9 writes the parent's message only after the
        // first model call); it and a nested subagent are counted under the
        // pane's own conversation, the session recorded for the pane, with
        // the task its parent's message gave it.
        (HookEvent::SessionStart | HookEvent::UserPromptSubmit, Some(parent)) => {
            let task = antigravity::subagent_task(&home, &conversation);
            let told = Told {
                task: task.as_deref(),
                ..Told::default()
            };
            report(Change::Working(&conversation), reporter(parent), None, told)
        }
        (HookEvent::Stop, Some(parent)) => report(
            Change::Stopped(Some(&conversation)),
            reporter(parent),
            None,
            Told::default(),
        ),
        (_, Some(_)) => {}
        (HookEvent::SessionStart, None) => {
            let memory_deadline = started + hide_agent_hooks::memory::MEMORY_BUDGET;
            let (index, workspace) = std::thread::scope(|scope| {
                let probing = std::thread::Builder::new()
                    .name("hide-hook-workspace".to_owned())
                    .spawn_scoped(scope, workspace_context::live_context);
                let index = antigravity_memory(
                    &home,
                    HookEvent::SessionStart,
                    &conversation,
                    None,
                    memory_deadline,
                );
                let workspace = match probing {
                    Ok(probe) => probe.join().ok().flatten(),
                    Err(_) => workspace_context::live_context(),
                };
                (index, workspace)
            });
            let context = index.session_start(workspace.as_deref());
            // An answer with nothing in it has nothing to lose on its way.
            let printed = antigravity::inject(&context).is_none_or(|answer| print_line(&answer));
            if let Some(pane) = hide_agent_hooks::pane::record_key() {
                let owed = if printed {
                    index.start_owed()
                } else {
                    Some(hide_agent_hooks::memory::StartOwed::Whole)
                };
                hide_agent_hooks::memory::keep_start_owed(
                    &home,
                    &pane,
                    reporter(&conversation),
                    owed,
                );
            }
            report(
                Change::SessionStarted,
                reporter(&conversation),
                None,
                Told::default(),
            );
        }
        // Every model call of a turn runs `PreInvocation`; the prompt's
        // first is the prompt hook, and a later one is the gap after a tool,
        // where the letters due while the agent works are handed over (PRD
        // letters-to-busy-agents D-02).
        (HookEvent::UserPromptSubmit, None) => {
            if read.invocation == Some(0) {
                antigravity_prompt(&home, &conversation, read.prompt.clone(), started);
            } else {
                antigravity_tool_gap(&home, &conversation, started);
            }
            // The prompt's first call starts the turn, and a later call
            // reports it again only after a report said otherwise.
            report(
                Change::None,
                reporter(&conversation),
                Some(HookTurn::Working),
                Told::default(),
            );
        }
        (HookEvent::Stop, None) => {
            report(
                Change::None,
                reporter(&conversation),
                Some(HookTurn::Done),
                Told::default(),
            );
        }
        (
            HookEvent::PreToolUse
            | HookEvent::PostToolUse
            | HookEvent::PostToolUseFailure
            | HookEvent::SubagentStart
            | HookEvent::SubagentStop
            | HookEvent::PermissionRequest
            | HookEvent::Notification
            | HookEvent::Interrupt
            | HookEvent::StopFailure,
            None,
        ) => {}
    }
}

/// The prompt's Memory cards and the pane's waiting letters, asked at once,
/// injected as one system message; a letter is confirmed only after that
/// answer reached agy. The ask names the prompt by its digest, as every
/// prompt hook's does, so the core hands a bell's turn its letters and the
/// operator's own prompt only their count (`docs/delivery.md`, Recognizing
/// the bell): the event's `lastUserInput`, else the transcript's last
/// prompt for an agy that sends none.
fn antigravity_prompt(
    home: &std::path::Path,
    conversation: &str,
    prompt: Option<String>,
    started: Instant,
) {
    let memory_deadline = started + hide_agent_hooks::memory::MEMORY_BUDGET;
    let delivery_deadline = started + INTAKE_BUDGET;
    let prompt = prompt.or_else(|| antigravity::last_prompt(home, conversation));
    // What the conversation's start did not give it, asked again here.
    let who = Reporter {
        agent: Some(GuidanceAgent::Antigravity.id()),
        session: Some(conversation),
    };
    let pane = hide_agent_hooks::pane::record_key();
    let owed = pane
        .as_deref()
        .and_then(|pane| counters::session_state(home, pane, who)?.start_owed);
    let (cards, intake) = std::thread::scope(|scope| {
        let asking = std::thread::Builder::new()
            .name("hide-hook-memory".to_owned())
            .spawn_scoped(scope, || {
                let (memory, still_owed) = hide_agent_hooks::memory::prompt_memory_until(
                    antigravity_request(HookEvent::UserPromptSubmit, conversation, prompt.clone()),
                    owed,
                    home,
                    memory_deadline,
                );
                (memory.joined(), still_owed)
            });
        let intake = hide_agent_hooks::delivery::pull(
            delivery_deadline,
            &hide_agent_hooks::delivery::Prompt {
                digest: prompt
                    .as_deref()
                    .map(hide_agent_hooks::delivery::prompt_digest),
                session: Some(conversation.to_owned()),
            },
        )
        .unwrap_or_else(|failure| {
            hide_agent_hooks::delivery::diagnose_failure(home, &failure);
            None
        });
        let cards = match asking {
            Ok(asked) => asked.join().unwrap_or_else(|_| {
                hide_agent_hooks::memory::record_panic(home);
                (None, owed)
            }),
            Err(_) => (None, owed),
        };
        (cards, intake)
    });
    let (cards, still_owed) = cards;
    let mut context = cards.unwrap_or_default();
    if let Some(intake) = &intake {
        context.push_str(&intake.context);
    }
    // What the start still owes once this answer reached the agent; an
    // answer with nothing in it has nothing to lose on its way.
    let settle = || {
        if let Some(pane) = pane.as_deref().filter(|_| owed.is_some()) {
            hide_agent_hooks::memory::keep_start_owed(home, pane, who, still_owed);
        }
    };
    let Some(answer) = antigravity::inject(&context) else {
        settle();
        return;
    };
    let answer = if cfg!(windows) {
        hide_agent_hooks::runtime::ascii_json(&answer)
    } else {
        answer
    };
    let mut stdout = std::io::stdout().lock();
    let flushed = writeln!(stdout, "{answer}")
        .and_then(|_| stdout.flush())
        .is_ok();
    drop(stdout);
    if flushed {
        settle();
    }
    if let Some(intake) = intake.filter(|intake| !intake.ids.is_empty()) {
        if flushed {
            let _ = hide_agent_hooks::delivery::confirm_or_owe(
                home,
                &intake.ids,
                intake.session.as_deref(),
                delivery_deadline,
            );
        } else {
            hide_agent_hooks::delivery::diagnose(home, "stdout");
        }
    }
}

/// A model call after a tool of agy's turn: the letters due while it works,
/// injected as a system message the model reads before its next step, and
/// confirmed once printed, as Grok's and Cursor's tool hook confirms. Nothing
/// due, a failed ask or a pane the helper is not in answer nothing, and agy
/// runs the call as it would.
fn antigravity_tool_gap(home: &std::path::Path, conversation: &str, started: Instant) {
    let in_pane = hide_agent_hooks::pane::from_env().is_some();
    if !in_pane {
        return;
    }
    let delivery_deadline = started + INTAKE_BUDGET;
    let intake = match hide_agent_hooks::delivery::pull_at_tool(delivery_deadline, conversation) {
        Ok(Some(intake)) => intake,
        Ok(None) => return,
        Err(failure) => {
            hide_agent_hooks::delivery::diagnose_failure(home, &failure);
            return;
        }
    };
    let Some(answer) = antigravity::inject(&intake.context) else {
        return;
    };
    let answer = if cfg!(windows) {
        hide_agent_hooks::runtime::ascii_json(&answer)
    } else {
        answer
    };
    let mut stdout = std::io::stdout().lock();
    let flushed = writeln!(stdout, "{answer}")
        .and_then(|_| stdout.flush())
        .is_ok();
    drop(stdout);
    if intake.ids.is_empty() {
        return;
    }
    if flushed {
        let _ = hide_agent_hooks::delivery::confirm_or_owe(
            home,
            &intake.ids,
            intake.session.as_deref(),
            delivery_deadline,
        );
    } else {
        hide_agent_hooks::delivery::diagnose(home, "stdout");
    }
}

/// Memory's context for agy's `event` in `conversation`, the session agy's
/// transcript, and so Memory's receipts, know it by.
fn antigravity_memory(
    home: &std::path::Path,
    event: HookEvent,
    conversation: &str,
    prompt: Option<String>,
    deadline: Instant,
) -> hide_agent_hooks::memory::MemoryContext {
    hide_agent_hooks::memory::memory_context_until(
        antigravity_request(event, conversation, prompt),
        home,
        deadline,
    )
}

fn antigravity_request(
    event: HookEvent,
    conversation: &str,
    prompt: Option<String>,
) -> hide_agent_hooks::memory::MemoryRequest<'static> {
    hide_agent_hooks::memory::MemoryRequest {
        runtime_id: GuidanceAgent::Antigravity.id(),
        event,
        prompt,
        session_id: Some(conversation.to_owned()),
    }
}

/// What a Grok or Cursor event reports: its turn, and the count it makes.
/// Grok's `Stop` names the background subagents still running and comes
/// from inside a subagent too, which leaves the count and the turn alone;
/// Cursor's subagents end with the turn.
fn report_basic(
    dialect: HookDialect,
    event: HookEvent,
    payload: Option<&(Vec<u8>, bool)>,
    started: Instant,
) {
    let (change, turn) = match (dialect, event) {
        (_, HookEvent::SessionStart) => (Change::SessionStarted, None),
        (_, HookEvent::SubagentStart) => (Change::Started(None), None),
        (_, HookEvent::SubagentStop) => (Change::Stopped(None), None),
        (HookDialect::Grok, HookEvent::Stop) => {
            let Some((payload, truncated)) = payload else {
                return;
            };
            match basic::grok_stop(payload, *truncated) {
                basic::GrokStop::Ignore => return,
                basic::GrokStop::Running { running, .. } => {
                    (Change::Settled { running }, Some(HookTurn::Done))
                }
            }
        }
        (_, HookEvent::Stop) => (Change::Settled { running: 0 }, Some(HookTurn::Done)),
        (_, HookEvent::UserPromptSubmit | HookEvent::PreToolUse) => {
            (Change::None, Some(HookTurn::Working))
        }
        (
            _,
            HookEvent::PostToolUse
            | HookEvent::PostToolUseFailure
            | HookEvent::PermissionRequest
            | HookEvent::Notification
            | HookEvent::Interrupt
            | HookEvent::StopFailure,
        ) => return,
    };
    // An agent whose adapter declares no count reports none, rather than a
    // zero its hooks never changed (Cursor, issue 911).
    let counted = dialect.adapter().subagent_counts.is_some();
    let change = if counted { change } else { Change::None };
    let Some(home) = home_directory() else { return };
    // Every event of the main session names the pane's session, as Claude
    // Code's and Codex's hooks do: the session start, so the core knows it
    // before the first turn (PRD engine-bundle-4-herdr-removal, mission c3),
    // and each prompt and turn end after it. Grok runs the session start
    // beside a first prompt it was started with, and that hook's input can
    // come past its read on a busy machine; the session then comes with the
    // prompt instead of never (issue 3182). An event inside a subagent names
    // the subagent's session, so it names none here (`basic::main_session`).
    let session = payload.and_then(|(payload, truncated)| basic::main_session(payload, *truncated));
    let who = Reporter {
        agent: Some(dialect.adapter().id),
        session: session.as_deref(),
    };
    report_pane(
        &home,
        event,
        change,
        who,
        Heard::said(turn.map_or(Said::Nothing, Said::Turn)),
        counted,
        started + report::REPORT_TIMEOUT,
    );
}

/// Prints one JSON answer. On Windows every agent runs its hook under
/// PowerShell, which re-encodes what a program prints in the console code
/// page, so the answer goes out as ASCII with `\u` escapes, as the runtime
/// hooks' does.
/// Prints one answer line; whether it was written and flushed.
fn print_line(json: &str) -> bool {
    let json = if cfg!(windows) {
        hide_agent_hooks::runtime::ascii_json(json)
    } else {
        json.to_owned()
    };
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{json}")
        .and_then(|_| stdout.flush())
        .is_ok()
}

/// The guards of Claude Code's and Codex's `PreToolUse` hook
/// ([`guard_refusal`]): it prints Claude Code's refusal for a call a guard
/// refuses, and nothing on every other path. Judges one tool call, and hands
/// back the input it read for the call's turn ([`report_recorded_turn`]).
fn run_guards(arguments: &[String], started: Instant) -> Option<(Vec<u8>, bool)> {
    let runtime =
        argument_value("--runtime", arguments).and_then(|value| AgentRuntime::parse(&value))?;
    runtime.dialect().adapter().guard?;
    // Another agent that runs Claude Code's hooks (Grok, OpenCode, Cursor)
    // speaks through its own hook, or is not one Hide reads.
    if hide_agent_hooks::runtime::ForeignOrigin::detect(|name| std::env::var_os(name)).is_some() {
        return None;
    }
    let Some((payload, truncated)) = read_stdin_within(GUARD_PAYLOAD_BUDGET) else {
        guard_failed(arguments, "payload_deadline");
        return None;
    };
    if let Some(reason) = guard_refusal(
        runtime.dialect(),
        runtime.id(),
        started,
        &payload,
        truncated,
    ) {
        print_line(&hide_agent_hooks::pre_tool::deny_output(&reason));
    } else if !counters::ToolCall::read(&payload, truncated).subagent
        && let Some(home) = home_directory()
    {
        give_owed_letters(
            &home,
            runtime,
            counters::session_named(&payload, truncated).as_deref(),
            hide_agent_hooks::hook_request::PullPoint::Tool,
            started + GUARD_BUDGET,
            |letters| basic::context_answer(runtime.dialect(), letters),
        );
    }
    Some((payload, truncated))
}

/// The hook failed before it judged a tool call (`cause`: `panic`), so the
/// call runs as the agent's default; the guardrails' log says so (B21).
fn guard_failed(arguments: &[String], cause: &str) {
    let runtime = argument_value("--runtime", arguments).unwrap_or_default();
    if let Some(home) = home_directory() {
        hide_agent_hooks::guardrails::record_failure(&home, &runtime, cause);
    }
}

/// The guards' decision for one tool call: the reason it is refused, or
/// `None` to let it run. The project's guardrails refuse what a protection
/// that is on names; the opener guard refuses a result handed to the system
/// opener (outside a registered checkout, with the daemon unreachable and on
/// any failure of its own it lets the call run). A refusal and an unreachable
/// daemon are written to the hooks' log here; the caller prints the answer in
/// its runtime's form.
fn guard_refusal(
    dialect: HookDialect,
    runtime_id: &str,
    _started: Instant,
    payload: &[u8],
    truncated: bool,
) -> Option<String> {
    let pane = hide_agent_hooks::pane::from_env();
    let home = home_directory();
    // No agent writes the Hide global instruction, in any session or project
    // (PRD memory-self-improve D-07); only a payload naming it, or the file a
    // link there points to, is read.
    if let Some(home) = &home
        && hide_agent_hooks::global_guard::may_name(home, payload)
    {
        use hide_agent_hooks::global_guard;
        let call = hide_agent_hooks::guardrails::payload::read_hook(payload, truncated, dialect);
        // A call cut before Hide could read what it does is refused, not
        // guessed: its payload names the file.
        let unread = truncated
            && call.as_ref().is_none_or(|call| {
                matches!(
                    call.action,
                    hide_agent_hooks::guardrails::Action::UnreadWrite
                )
            });
        let reason = if unread {
            Some(global_guard::unread_refusal())
        } else {
            call.and_then(|call| global_guard::refusal(home, &call))
        };
        if let Some(reason) = reason {
            global_guard::record_refusal(home, runtime_id, pane.as_deref());
            return Some(reason);
        }
    }
    // The project's guardrails come first, in any session of a guarded
    // project, a pane Hide manages or not (PRD agent-guardrails B22): they read only
    // local files, and a call they refuse never reaches the daemon.
    if let Some(home) = &home
        && let Some(reason) =
            hide_agent_hooks::guardrails::refusal_for(home, runtime_id, pane.as_deref(), || {
                hide_agent_hooks::guardrails::payload::read_hook(payload, truncated, dialect)
            })
    {
        return Some(reason);
    }
    // A plan waiting for review, a mission's scope and Hide's own history
    // rule, judged from the pane's record alone: no call to the daemon
    // (PRD hide-plan D-15, D-30).
    if let (Some(home), Some(pane)) = (&home, &pane)
        && let Some(reason) = plan_refusal(home, pane, runtime_id, dialect, payload, truncated)
    {
        return Some(reason);
    }
    // Outside a pane and a Hide Bot seat there is nothing to redirect.
    let pane = pane.or_else(hide_agent_hooks::pane::caller)?;
    // Every shell call comes through here: this search decides the rest.
    if !hide_agent_hooks::opener_guard::may_hold_opening(payload) {
        return None;
    }
    let call = hide_agent_hooks::pre_tool::read_call(payload, truncated, dialect)?;
    let home = home_directory()?;
    let program = workspace_context::cli_program()?;
    hide_agent_hooks::opener_guard::pane_refusal(
        &home,
        runtime_id,
        &pane,
        &call.command,
        call.syntax,
        &program,
        Instant::now() + GUARD_BUDGET,
    )
}

/// The refusal the pane's plan record names for this call, logged like
/// the guardrails' refusals. A pane with no record, or a record of another
/// session than the call's, refuses nothing.
fn plan_refusal(
    home: &std::path::Path,
    pane: &str,
    runtime_id: &str,
    dialect: HookDialect,
    payload: &[u8],
    truncated: bool,
) -> Option<String> {
    let session = basic::session(payload, truncated, dialect).ok().flatten();
    let context = hide_agent_hooks::plan_record::read(home, pane, session.as_deref())?;
    let call = hide_agent_hooks::guardrails::payload::read_hook(payload, truncated, dialect)?;
    let refused = hide_agent_hooks::plan_record::refusal(&context, &call.action)?;
    hide_agent_hooks::plan_record::record_refusal(home, runtime_id, pane, refused);
    Some(refused.reason().to_owned())
}

/// How the outer prompt hook tells the inner one what became of the input
/// it read and passed on: cut at the read limit, or not read by its budget.
const PAYLOAD_ARGUMENT: &str = "--payload";
/// How the outer prompt hook passes its absolute Unix-ms deadline to the
/// inner hook so inner startup latency does not eat into the headroom before
/// the outer kill timer fires.
const DEADLINE_ARGUMENT: &str = "--deadline-ms";
/// Headroom left between the inner hook's own intake deadline and the outer
/// hook's kill deadline so the inner hook finishes flushing, writing owed,
/// and exiting cleanly before the outer supervisor terminates it.
const INNER_HEADROOM: Duration = Duration::from_millis(150);

fn run_prompt_hook(arguments: &[String], started: Instant) {
    let deadline = started + PROMPT_BUDGET;
    // The outer hook reads the prompt's input, so its report names the
    // session the prompt came from rather than the pane's last one (a
    // `claude -p` an operator's hook started), and hands the same bytes to
    // the inner hook. The report runs beside the inner hook and within its
    // budget, so it adds no wait to the prompt, and an inner hook ended at
    // the budget cannot take the report's outcome with it.
    let payload = read_stdin_within(PROMPT_PAYLOAD_BUDGET);
    std::thread::scope(|scope| {
        let reporting = std::thread::Builder::new()
            .name("hide-hook-report".to_owned())
            .spawn_scoped(scope, || {
                report_recorded_turn(arguments, payload.as_ref(), started)
            });
        let asked = run_prompt_inner(arguments, payload.as_ref(), deadline);
        match reporting {
            Ok(reporting) => {
                let _ = reporting.join();
            }
            Err(_) => report_recorded_turn(arguments, payload.as_ref(), started),
        }
        keep_prompt_owed(arguments, payload.as_ref(), asked);
    });
}

/// Keeps the prompt whose inner hook ended before it `asked` what the prompt
/// brings, so the turn's next tool call or its end asks it ([`give_owed_letters`])
/// and the bell that opened the turn is not typed a second time; a prompt that
/// was asked for ends what an earlier one owed.
///
/// An inner hook ended right after it printed the letters owes only their
/// confirmation ([`hide_agent_hooks::owed`]) and asks for nothing again.
fn keep_prompt_owed(arguments: &[String], payload: Option<&(Vec<u8>, bool)>, asked: bool) {
    let Some((bytes, truncated)) = payload else {
        return;
    };
    let Some(runtime) =
        argument_value("--runtime", arguments).and_then(|value| AgentRuntime::parse(&value))
    else {
        return;
    };
    let (Some(home), Some(pane)) = (home_directory(), hide_agent_hooks::pane::from_env()) else {
        return;
    };
    if SubagentInput::read(bytes, *truncated).subagent.is_some() {
        return;
    }
    let Ok(prompt) = hide_agent_hooks::delivery::read_prompt(bytes, *truncated) else {
        return;
    };
    let Some(session) = prompt.session.as_deref() else {
        return;
    };
    let owed = (!asked && !hide_agent_hooks::owed::owes(&home, &pane, session))
        .then_some(prompt.digest)
        .flatten();
    let who = Reporter {
        agent: Some(runtime.id()),
        session: Some(session),
    };
    if counters::owe_prompt(&home, &pane, who, owed.as_deref()).is_err() {
        hide_agent_hooks::delivery::diagnose(&home, "prompt_owed_record");
    }
}

/// Prints the letters the turn's prompt should have brought and its hook could
/// not ask for ([`keep_prompt_owed`]), in the envelope `wrap` gives the event,
/// and confirms them; whether the agent was given any. A turn whose prompt
/// hook asked, nearly every one, reads the pane's record and asks nothing.
fn give_owed_letters(
    home: &std::path::Path,
    runtime: AgentRuntime,
    session: Option<&str>,
    point: hide_agent_hooks::hook_request::PullPoint,
    deadline: Instant,
    wrap: impl FnOnce(&str) -> String,
) -> bool {
    use hide_agent_hooks::delivery;
    let (Some(session), Some(pane)) = (session, hide_agent_hooks::pane::from_env()) else {
        return false;
    };
    let who = Reporter {
        agent: Some(runtime.id()),
        session: Some(session),
    };
    let keep = |digest: &str| {
        if counters::owe_prompt(home, &pane, who, Some(digest)).is_err() {
            delivery::diagnose(home, "prompt_owed_record");
        }
    };
    let digest = match counters::take_prompt_owed(home, &pane, who) {
        Ok(Some(digest)) => digest,
        Ok(None) => return false,
        Err(_) => {
            delivery::diagnose(home, "prompt_owed_record");
            return false;
        }
    };
    let intake = match delivery::pull_owed_prompt(deadline, digest.clone(), session, point) {
        Ok(Some(intake)) if !intake.context.is_empty() => intake,
        Ok(_) => return false,
        Err(failure) => {
            delivery::diagnose_failure(home, &failure);
            if failure.transient() {
                keep(&digest);
            }
            return false;
        }
    };
    if !print_line(&wrap(&intake.context)) {
        delivery::diagnose(home, "stdout");
        keep(&digest);
        return false;
    }
    if !intake.ids.is_empty() {
        let _ = delivery::confirm_or_owe(home, &intake.ids, Some(session), deadline);
    }
    true
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Whether the inner hook ended by itself with the core asked what the prompt
/// brings and the answer given to the agent ([`run_hook`]).
fn run_prompt_inner(
    arguments: &[String],
    payload: Option<&(Vec<u8>, bool)>,
    deadline: Instant,
) -> bool {
    let Ok(executable) = std::env::current_exe() else {
        return false;
    };
    let mut command = Command::new(executable);
    command.arg("hook-inner").args(&arguments[1..]);
    let remaining = deadline
        .saturating_duration_since(Instant::now())
        .saturating_sub(INNER_HEADROOM)
        .min(INTAKE_BUDGET);
    let target_ms =
        now_unix_ms().saturating_add(u64::try_from(remaining.as_millis()).unwrap_or(u64::MAX));
    command.args([DEADLINE_ARGUMENT, &target_ms.to_string()]);
    match payload {
        None => {
            command.args([PAYLOAD_ARGUMENT, "unread"]);
        }
        Some((_, true)) => {
            command.args([PAYLOAD_ARGUMENT, "truncated"]);
        }
        Some((_, false)) => {}
    }
    command
        .stdin(Stdio::piped())
        // The inner flush must reach the runtime before it confirms intake.
        // Buffering and re-emitting here would acknowledge undelivered output.
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    // No stream write follows the deadline. A hook that ended there keeps
    // the prompt as owed (`keep_prompt_owed`); diagnostics run inside the
    // supervised operation.
    OwnedChild::spawn_guarded(command, deadline).is_ok_and(|mut child| {
        let input = child.take_stdin();
        std::thread::scope(|scope| {
            // The inner hook reads its input as it starts; a write it never
            // reads ends when the child does, at the deadline.
            if let Some(mut input) = input {
                let bytes = payload.map_or(&[][..], |(bytes, _)| bytes.as_slice());
                scope.spawn(move || {
                    let _ = input.write_all(bytes);
                });
            }
            child
                .capture_until(deadline, 64 * 1024)
                .is_ok_and(|ended| ended.status.success())
        })
    })
}

/// Runs one event's hook; `false` for a prompt that has to be asked for again:
/// the core was not asked what the prompt brings in time, or its answer did
/// not reach the agent.
fn run_hook(arguments: &[String], started: Instant) -> bool {
    let Some(event) =
        argument_value("--event", arguments).and_then(|value| HookEvent::parse(&value))
    else {
        return true;
    };
    let runtime =
        argument_value("--runtime", arguments).and_then(|value| AgentRuntime::parse(&value));
    let Some(home) = home_directory() else {
        return true;
    };
    // Memory and the letters are asked of the core at once, each by its own
    // hook request, and both answers are in before the one write; Memory ends
    // no later than `delivery_deadline - CONFIRM_RESERVE` so it never pushes
    // stdout flush and owed persistence into the outer kill deadline. When
    // started by the outer prompt hook, `--deadline-ms` gives an absolute
    // target so inner process start time does not shrink the headroom.
    let intake_budget = argument_value(DEADLINE_ARGUMENT, arguments)
        .and_then(|value| value.parse::<u64>().ok())
        .map(|target_ms| Duration::from_millis(target_ms.saturating_sub(now_unix_ms())))
        .map_or(INTAKE_BUDGET, |budget| budget.min(INTAKE_BUDGET));
    let delivery_deadline = started + intake_budget;
    let pull_cutoff = delivery_deadline
        .checked_sub(hide_agent_hooks::delivery::CONFIRM_RESERVE)
        .unwrap_or(started);
    let memory_deadline = (started + hide_agent_hooks::memory::MEMORY_BUDGET).min(pull_cutoff);
    let memory_injection = arguments
        .iter()
        .any(|argument| argument == "--memory-injection")
        && runtime.is_some_and(|runtime| runtime.dialect().adapter().memory.is_some());
    let prompt_hook =
        runtime.is_some_and(|runtime| runtime.dialect().adapter().prompt_hook.is_some());
    // The prompt event reads its payload for the prompt digest even without
    // Memory; a Memory read works from the same bytes.
    // A count reads the same input: the session it came from, the subagent it
    // is about and the subagents a turn end lists.
    // Every event of a known runtime reports to the core, which reads the
    // session the input names, and a notification's kind.
    let counted =
        runtime.is_some_and(|runtime| runtime.dialect().adapter().subagent_counts.is_some());
    // The outer prompt hook read the input first and passes it on with what
    // became of its read.
    let passed = argument_value(PAYLOAD_ARGUMENT, arguments);
    let reads = runtime.is_some() || memory_injection;
    // The inner prompt hook's input is the outer hook's own write of bytes it
    // already holds, so it is waited for as long as the intake has. Only a
    // runtime's input, which may never close, is given up on after the
    // payload wait: counted against the outer hook's write, that wait lost
    // an input the outer hook had read whenever a busy machine ran the write
    // late.
    let wait = if arguments.first().map(String::as_str) == Some("hook-inner") {
        delivery_deadline.saturating_duration_since(Instant::now())
    } else {
        PROMPT_PAYLOAD_BUDGET
    };
    let payload = if passed.as_deref() == Some("unread") || !reads {
        None
    } else {
        read_stdin_within(wait)
            .map(|(bytes, truncated)| (bytes, truncated || passed.as_deref() == Some("truncated")))
    };
    // A prompt whose input was not there within its wait is one the core
    // cannot tell from its own bell, and answers as the operator's; the miss
    // is recorded here.
    if event == HookEvent::UserPromptSubmit && reads && payload.is_none() {
        hide_agent_hooks::delivery::diagnose(&home, "deadline");
    }
    // The session the event came from, when its input was read whole: what
    // keeps a nested session's events out of the pane's own record.
    let input = payload
        .as_ref()
        .map(|(bytes, truncated)| SubagentInput::read(bytes, *truncated))
        .unwrap_or_default();
    // A subagent's prompt (Codex's older subagent tools open each of a
    // subagent's turns with one, under the main session's id) is not the
    // pane's: it takes no letter, no Memory and no guidance. The outer
    // prompt hook counts it (`report_recorded_turn`).
    if event == HookEvent::UserPromptSubmit && input.subagent.is_some() {
        return true;
    }
    let who = Reporter {
        agent: runtime.map(AgentRuntime::id),
        session: input.session.as_deref(),
    };
    let turn = turn_of(event, &input, payload.as_ref());
    let prompt = match (&payload, event) {
        (Some((bytes, truncated)), HookEvent::UserPromptSubmit) => {
            match hide_agent_hooks::delivery::read_prompt(bytes, *truncated) {
                Ok(prompt) => prompt,
                Err(failure) => {
                    hide_agent_hooks::delivery::diagnose_failure(&home, &failure);
                    return true;
                }
            }
        }
        _ => hide_agent_hooks::delivery::Prompt::default(),
    };
    // Claude Code's hook inside Grok leaves the letters where they are: the
    // session that runs it is not the pane's Claude Code.
    let takes_letters = runtime != Some(AgentRuntime::ClaudeCode)
        || hide_agent_hooks::runtime::takes_letters(|name| std::env::var_os(name));
    let pulls = event == HookEvent::UserPromptSubmit && prompt_hook && takes_letters;
    let memory_runtime = runtime.filter(|_| memory_injection);
    // What the session's start did not give it, which this prompt asks for
    // again (`hide_agent_hooks::memory`): one read of the pane's record, or
    // a Hide Bot seat's own (ADR 0068).
    let pane = hide_agent_hooks::pane::record_key();
    let owed = (event == HookEvent::UserPromptSubmit && memory_runtime.is_some())
        .then_some(pane.as_deref())
        .flatten()
        .and_then(|pane| counters::session_state(&home, pane, who)?.start_owed);
    let memory = |runtime| {
        memory_before_deadline(
            runtime,
            event,
            owed,
            &home,
            memory_deadline,
            payload.as_ref(),
        )
    };
    // A prompt this hook could not name is answered as the operator's.
    let mut asked = !pulls || prompt.digest.is_some();
    let (memory, intake, workspace) = std::thread::scope(|scope| {
        let asking = memory_runtime.map(|runtime| {
            std::thread::Builder::new()
                .name("hide-hook-memory".to_owned())
                .spawn_scoped(scope, move || memory(runtime))
                .map_err(|_| runtime)
        });
        // SessionStart's Workspace probe is asked beside Memory, not after
        // it: neither answer depends on the other, and each request
        // keeps its own deadline. It is asked only from a Hide pane
        // (`workspace_context::live_context`): a session started in another
        // terminal app gets no Hide guidance.
        let probing = (event == HookEvent::SessionStart).then(|| {
            std::thread::Builder::new()
                .name("hide-hook-workspace".to_owned())
                .spawn_scoped(scope, workspace_context::live_context)
        });
        let intake = if pulls {
            match hide_agent_hooks::delivery::pull(delivery_deadline, &prompt) {
                Ok(intake) => intake,
                Err(failure) => {
                    hide_agent_hooks::delivery::diagnose_failure(&home, &failure);
                    asked &= !failure.transient();
                    None
                }
            }
        } else {
            None
        };
        let memory = match asking {
            Some(Ok(asked)) => asked.join().unwrap_or_else(|_| {
                hide_agent_hooks::memory::record_panic(&home);
                None
            }),
            // No thread to ask on: the pull has had its turn, and Memory's
            // deadline still bounds this one.
            Some(Err(runtime)) => memory(runtime),
            None => None,
        };
        let workspace = match probing {
            // A probe that panicked has printed why and leaves the session
            // without the guidance, as a probe that failed does.
            Some(Ok(probe)) => probe.join().ok().flatten(),
            // No thread to ask on: the probe runs after Memory, as it did
            // before it had one.
            Some(Err(_)) => workspace_context::live_context(),
            None => None,
        };
        (memory, intake, workspace)
    });
    let (memory, still_owed) = memory.unzip();
    // One output with everything a session start says, so its one limit
    // counts the Workspace note too (`runtime::session_start_context`).
    let mut output = runtime.and_then(|runtime| {
        hide_agent_hooks::memory::hook_output(runtime, event, memory.as_ref(), workspace.as_deref())
    });
    if let Some(intake) = &intake {
        output = match output {
            Some(existing) => {
                hide_agent_hooks::runtime::append_session_context(&existing, &intake.context)
            }
            None => runtime.and_then(|runtime| {
                hide_agent_hooks::runtime::hook_stdout_with_context(
                    runtime,
                    event,
                    Some(&intake.context),
                )
            }),
        };
    }
    let mut flushed = false;
    // An answer with nothing in it has nothing to lose on its way.
    let silent = output.is_none();
    if let Some(output) = output {
        // PowerShell runs the hook on Windows and re-encodes what it prints.
        let output = if cfg!(windows) {
            hide_agent_hooks::runtime::ascii_json(&output)
        } else {
            output
        };
        let mut stdout = std::io::stdout().lock();
        flushed = writeln!(stdout, "{output}")
            .and_then(|_| stdout.flush())
            .is_ok();
    }
    // Persist owed confirmation and confirm printed letters BEFORE any other
    // disk work (`memory::keep_start_owed`), so a slow disk between stdout
    // flush and `owed::owe` cannot let the outer deadline end the hook without
    // an owed record.
    if event == HookEvent::UserPromptSubmit
        && let Some(intake) = intake.filter(|intake| !intake.ids.is_empty())
    {
        if flushed {
            let _ = hide_agent_hooks::delivery::confirm_or_owe(
                &home,
                &intake.ids,
                intake.session.as_deref(),
                delivery_deadline,
            );
        } else {
            hide_agent_hooks::delivery::diagnose(&home, "stdout");
            asked = false;
        }
    }
    // What the session's start owes it from here: a start says it by its own
    // answer, and a prompt that asked again by what it then gave. An answer
    // that did not reach the agent, or an ask that ended with none, gave
    // nothing.
    if let Some(pane) = pane.as_deref().filter(|_| memory_runtime.is_some()) {
        use hide_agent_hooks::memory::StartOwed;
        let given = flushed || silent;
        let now = match (event, still_owed) {
            (HookEvent::SessionStart, Some(still_owed)) if given => Some(still_owed),
            (HookEvent::SessionStart, _) => Some(Some(StartOwed::Whole)),
            (HookEvent::UserPromptSubmit, Some(still_owed)) if given && owed.is_some() => {
                Some(still_owed)
            }
            _ => None,
        };
        if let Some(now) = now {
            hide_agent_hooks::memory::keep_start_owed(&home, pane, who, now);
        }
    }
    if event == HookEvent::UserPromptSubmit {
        return asked;
    }
    // The turn's own end is the last moment its prompt's letters still reach
    // it: given them, the agent goes on, so the turn has not ended.
    let goes_on = event == HookEvent::Stop
        && input.subagent.is_none()
        && prompt_hook
        && takes_letters
        && runtime.is_some_and(|runtime| {
            give_owed_letters(
                &home,
                runtime,
                input.session.as_deref(),
                hide_agent_hooks::hook_request::PullPoint::TurnEnd,
                delivery_deadline,
                |letters| {
                    serde_json::json!({"decision": "block", "reason": letters}).to_string()
                },
            )
        });
    let turn = if goes_on {
        Some(HookTurn::Working)
    } else {
        turn
    };
    // A turn end whose stops could not be read keeps the counts, and says
    // why in the pane's report failure.
    let (stopped, unread) = match counted.then(|| input.stopped(runtime, event)).flatten() {
        Some(Ok(ids)) => (Some(ids), None),
        Some(Err(why)) => (None, Some(why)),
        None => (None, None),
    };
    let change = if counted {
        Change::of(runtime, event, &input, stopped.as_deref())
    } else {
        Change::None
    };
    // Claude Code's request names the call it asks about, whose approval
    // stays open until that call ends; Codex's waits end at any call of the
    // session, since its tool hooks select only some tools.
    let call = (runtime == Some(AgentRuntime::ClaudeCode) && event == HookEvent::PermissionRequest)
        .then_some(payload.as_ref())
        .flatten()
        .and_then(|(bytes, truncated)| counters::ToolCall::read(bytes, *truncated).key());
    let said = match &call {
        Some(call) => Said::Asks(call),
        None => turn.map_or(Said::Nothing, Said::Turn),
    };
    let transcript = payload
        .as_ref()
        .and_then(|(bytes, truncated)| counters::ToolCall::read(bytes, *truncated).transcript);
    // What a permission request asks to run, from whichever agent sends it:
    // Codex writes the call to its session file only once it is allowed, so
    // this is the one place the card can read it while the operator is asked.
    let asked = (event == HookEvent::PermissionRequest)
        .then_some(payload.as_ref())
        .flatten()
        .and_then(|(bytes, truncated)| counters::ToolCall::read(bytes, *truncated).asked);
    // A refused turn's end says why, for the mission that waits on it.
    let refused = (event == HookEvent::StopFailure && turn.is_some())
        .then_some(payload.as_ref())
        .flatten()
        .and_then(|(bytes, truncated)| HookRefusal::read(bytes, *truncated));
    // What the event says of a subagent beyond its id: Claude Code names
    // each one's kind (`agent_type`; Codex's is always `default`) and, at a
    // turn's end, the task of each still running; Codex opens the subagent's
    // own session file with its task's name and its role.
    let codex = match (
        runtime,
        event,
        input.subagent.as_deref(),
        input.transcript.as_deref(),
    ) {
        (Some(AgentRuntime::Codex), HookEvent::SubagentStart, Some(_), Some(transcript))
            if counted =>
        {
            codex_subagent(transcript)
        }
        _ => hide_session::calls::CodexSubagent::default(),
    };
    let claude = runtime == Some(AgentRuntime::ClaudeCode);
    let told = Told {
        kind: if claude {
            input.kind.as_deref()
        } else {
            codex.kind.as_deref()
        },
        task: codex.task.as_deref(),
        asked: None,
        tasks: &input.tasks,
    };
    report_pane(
        &home,
        event,
        change,
        who,
        Heard {
            said,
            transcript: transcript.as_deref(),
            refused: refused.as_ref(),
            unread: unread.as_deref(),
            asked: asked.as_ref(),
            told,
            // Only the main agent's own turn end lists what it leaves
            // running; a subagent's `Stop` is about the subagent.
            background: (claude && event == HookEvent::Stop && input.subagent.is_none())
                .then_some(input.background)
                .flatten(),
        },
        counted,
        runtime.map_or(Instant::now() + report::REPORT_TIMEOUT, |runtime| {
            report::deadline(started, runtime, event)
        }),
    );
    true
}

/// What one event said of its session ([`counters::Said`]), the session
/// file its input names, which records a refusal no event reports, why
/// the provider refused the turn the event ended, and why a Codex turn end
/// could not read the subagents its main agent stopped.
#[derive(Clone, Copy)]
struct Heard<'a> {
    said: Said<'a>,
    transcript: Option<&'a std::path::Path>,
    refused: Option<&'a HookRefusal>,
    unread: Option<&'a str>,
    /// What the permission request the event is asks to run.
    asked: Option<&'a report::HookAsked>,
    /// What the event said of its subagents beyond the counts.
    told: Told<'a>,
    /// The tasks other than subagents the turn's end names as running.
    background: Option<u32>,
}

impl<'a> Heard<'a> {
    fn said(said: Said<'a>) -> Self {
        Self {
            said,
            transcript: None,
            refused: None,
            unread: None,
            asked: None,
            told: Told::default(),
            background: None,
        }
    }
}

/// Applies `change` to the event's session in the pane's record and reports
/// the session's turn and counts to the core (`hide_agent_hooks::report`).
/// Outside a pane Hide manages there is no pane to describe, and an agent whose hook
/// does not know its own runtime has nothing to report under.
///
/// An event that changes no count and says no turn reports only when it
/// starts a session; a tool event reports its turn only when the session's
/// last report said another one, so a turn's tool calls cost no `hide` run
/// after its first. `counted` says whether the agent's hooks keep its
/// subagent counts at all: one that keeps none reports none, rather than a
/// zero its hooks never changed (Cursor, issue 911).
///
/// The report does not depend on the record: a refused record still reports
/// the session's identity, and both failures are kept where `doctor` and
/// Settings read them.
fn report_pane(
    home: &std::path::Path,
    event: HookEvent,
    change: Change<'_>,
    who: Reporter<'_>,
    Heard {
        said,
        transcript,
        refused,
        unread,
        asked,
        told,
        background,
    }: Heard<'_>,
    counted: bool,
    deadline: Instant,
) {
    let Some(pane_id) = hide_agent_hooks::pane::from_env() else {
        return;
    };
    let Some(agent) = who.agent else { return };
    let starts = event == HookEvent::SessionStart;
    // The record is what the counts and the turn are read from. A record
    // that could not be written is not the end of the event: the session's
    // identity is what a spawn waits for, and it comes from the hook's own
    // input, so it is reported whether or not the record was kept
    // (engineering rules 4 and 10). What the record alone says, the counts
    // and the turn, is left out of that report rather than guessed at.
    let kept = counters::apply(home, &pane_id, change, who, said, transcript, told);
    let (turn, counts, subagents, waiting, asked) = match &kept {
        Ok(applied) => {
            // An event that says something of the turn reports it each time,
            // and a tool event only when it moved the turn or an approval;
            // one that says nothing restates neither, so it never brings back
            // what the core already ended from the session file.
            let speaks = match said {
                Said::Nothing => false,
                Said::Turn(_) | Said::Asks(_) => true,
                Said::Tool { .. } => applied.moved,
            };
            let changed = match change {
                Change::None => false,
                // A subagent's every tool call says it works; only the one
                // that moved a count is news.
                Change::Working(_) => applied.counted,
                _ => true,
            };
            if !(starts || changed || speaks) {
                return;
            }
            (
                speaks.then_some(applied.turn).flatten(),
                counted.then_some(HookCounts {
                    working: applied.counters.working,
                    done: applied.counters.done,
                }),
                counted.then(|| report::reported_subagents(&applied.subagents)),
                speaks.then(|| applied.waiting.clone()),
                // A request reports its command with its turn: a later
                // report of a turn without one ends it (`HookFacts::record`).
                speaks.then(|| asked.cloned()).flatten(),
            )
        }
        Err(error) => {
            // Nothing but the identity is known: an event that names neither
            // a session nor a start has nothing to report under, and its
            // record failure is all that is left to keep.
            if !starts && who.session.is_none() {
                let failed = report::outcome(
                    Err(format!("the pane's count could not be changed: {error}")),
                    Ok(()),
                );
                report::record_and_say(home, &pane_id, agent, event.name(), &failed);
                return;
            }
            (None, None, None, None, None)
        }
    };
    let reported = report::report(
        &HookStatusReport {
            runtime: agent.to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: who.session.map(str::to_owned),
            turn,
            counts,
            subagents,
            session_start: starts,
            waiting,
            account: starts
                .then(|| {
                    hide_agent_hooks::account::reported_variables(agent, |name| {
                        std::env::var_os(name)
                    })
                })
                .flatten(),
            refused: refused.cloned(),
            asked,
            background,
        },
        deadline,
    );
    let record_error = match (
        kept.err()
            .map(|error| format!("the pane's count could not be changed: {error}")),
        unread,
    ) {
        (None, None) => Ok(()),
        (Some(kept), None) => Err(kept),
        (None, Some(unread)) => Err(unread.to_owned()),
        (Some(kept), Some(unread)) => Err(format!("{kept}; {unread}")),
    };
    // The outcome is written down rather than surfaced here: a hook's
    // stderr reaches nobody, and the record is what `doctor` and Settings
    // show (engineering rule 10). A record that cannot be written is said on
    // standard error, so the hook never fails silently.
    let outcome = report::outcome(record_error, reported);
    report::record_and_say(home, &pane_id, agent, event.name(), &outcome);
}

/// How long a Codex subagent's start waits for its own session file to hold
/// its first whole record, which Codex writes as it starts the thread.
const CODEX_FILE_WAIT: Duration = Duration::from_millis(300);

/// What Codex's subagent is, from its own session file
/// (`hide_session::calls::codex_subagent_of`), waiting up to
/// [`CODEX_FILE_WAIT`] for its first record; nothing when the file never
/// says it or cannot be read.
// A production wait, not test code: Codex gives the hook no event for the
// record it is about to write, and the deadline bounds the wait.
#[allow(clippy::disallowed_methods)]
fn codex_subagent(transcript: &std::path::Path) -> hide_session::calls::CodexSubagent {
    let deadline = Instant::now() + CODEX_FILE_WAIT;
    loop {
        let read = hide_session::calls::codex_subagent_of(transcript);
        match read {
            Ok(Some(subagent)) => return subagent,
            Ok(None) | Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => return hide_session::calls::CodexSubagent::default(),
        }
    }
}

/// Reports a Claude Code or Codex event under the session its input names,
/// or the runtime's last session in the pane's record when the input named
/// none: a tool call that moves the turn or ends an approval
/// ([`counters::Said::Tool`], from the call's input the guard or the
/// observation read), and a prompt, whose report the outer hook sends
/// beside the inner one, so a prompt hook cut at its budget still records how
/// its report went (engineering rule 10).
fn report_recorded_turn(arguments: &[String], payload: Option<&(Vec<u8>, bool)>, started: Instant) {
    let Some(runtime) =
        argument_value("--runtime", arguments).and_then(|value| AgentRuntime::parse(&value))
    else {
        return;
    };
    if hide_agent_hooks::runtime::ForeignOrigin::detect(|name| std::env::var_os(name)).is_some() {
        return;
    }
    let Some(home) = home_directory() else { return };
    let Some(event) =
        argument_value("--event", arguments).and_then(|value| HookEvent::parse(&value))
    else {
        return;
    };
    let Some(pane_id) = hide_agent_hooks::pane::from_env() else {
        return;
    };
    let session = payload
        .and_then(|(bytes, truncated)| counters::session_named(bytes, *truncated))
        .or_else(|| {
            let runtime_only = Reporter {
                agent: Some(runtime.id()),
                session: None,
            };
            counters::session_state(&home, &pane_id, runtime_only).and_then(|state| state.session)
        });
    let call = payload
        .map(|(bytes, truncated)| counters::ToolCall::read(bytes, *truncated))
        .unwrap_or_default();
    let counted = runtime.dialect().adapter().subagent_counts.is_some();
    // A prompt that names a subagent is that subagent's turn starting, not
    // the session's, and a subagent's tool call says it works (`Change::of`).
    // The session's own tool call's input is not read again.
    let input = payload
        .filter(|_| event == HookEvent::UserPromptSubmit || call.subagent)
        .map(|(bytes, truncated)| SubagentInput::read(bytes, *truncated))
        .unwrap_or_default();
    let change = if counted {
        Change::of(Some(runtime), event, &input, None)
    } else {
        Change::None
    };
    let said = match event {
        HookEvent::UserPromptSubmit if input.subagent.is_some() => Said::Nothing,
        HookEvent::UserPromptSubmit => Said::Turn(HookTurn::Working),
        _ => Said::Tool { event, call: &call },
    };
    report_pane(
        &home,
        event,
        change,
        Reporter {
            agent: Some(runtime.id()),
            session: session.as_deref(),
        },
        Heard {
            said,
            transcript: call.transcript.as_deref(),
            refused: None,
            unread: None,
            asked: None,
            background: None,
            // Claude Code's `SubagentStart` names no task; the main agent's
            // `Agent` call before it does, which the start of its kind takes.
            told: Told {
                asked: call
                    .asks
                    .as_ref()
                    .filter(|_| {
                        counted
                            && runtime == AgentRuntime::ClaudeCode
                            && event == HookEvent::PreToolUse
                    })
                    .map(|(kind, task)| (kind.as_deref(), task.as_str())),
                ..Told::default()
            },
        },
        counted,
        report::deadline(started, runtime, event),
    );
}

/// The turn a Claude Code or Codex event says, from what its input says.
fn turn_of(
    event: HookEvent,
    input: &SubagentInput,
    payload: Option<&(Vec<u8>, bool)>,
) -> Option<HookTurn> {
    match event {
        HookEvent::UserPromptSubmit => Some(HookTurn::Working),
        // A subagent's own turn end is not the session's. A refused turn
        // ended too, with no `Stop`.
        HookEvent::Stop | HookEvent::StopFailure if input.subagent.is_none() => {
            Some(HookTurn::Done)
        }
        HookEvent::PermissionRequest => Some(HookTurn::Waiting),
        HookEvent::Interrupt => Some(HookTurn::Idle),
        HookEvent::Notification => {
            let (bytes, truncated) = payload?;
            match notification_type(bytes, *truncated)?.as_str() {
                "permission_prompt" | "elicitation_dialog" => Some(HookTurn::Waiting),
                "idle_prompt" => Some(HookTurn::Idle),
                // Claude Code 2.1.322 sends it as it continues a turn a usage
                // limit refused (`StopFailure`) once the limit resets: the
                // continuation is queued as a prompt, which may run no
                // `UserPromptSubmit`.
                "quota_auto_resume_fired" => Some(HookTurn::Working),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Claude Code's `notification_type`, from an input read whole.
fn notification_type(payload: &[u8], truncated: bool) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Input {
        notification_type: Option<String>,
    }
    if truncated {
        return None;
    }
    serde_json::from_slice::<Input>(payload)
        .ok()?
        .notification_type
}

/// Memory's context for the event, with what the session's start owes it
/// after this ask; `owed` is what it owed before, asked again at a prompt.
fn memory_before_deadline(
    runtime: AgentRuntime,
    event: HookEvent,
    owed: Option<hide_agent_hooks::memory::StartOwed>,
    home: &std::path::Path,
    deadline: Instant,
    payload: Option<&(Vec<u8>, bool)>,
) -> Option<(
    hide_agent_hooks::memory::MemoryContext,
    Option<hide_agent_hooks::memory::StartOwed>,
)> {
    let (payload, exceeded) = payload?;
    Some(hide_agent_hooks::memory::project_memory_until(
        runtime, event, owed, payload, *exceeded, home, deadline,
    ))
}

/// The hook's event from stdin, read until EOF or the size cap, waiting at
/// most `wait` for input that is not there yet. The wait is counted from
/// here, not from the hook's start: a hook that reaches its read late, on a
/// machine too busy to run it, still reads the input its runtime already
/// wrote. Counted from the start, the wait was over before it began for such
/// a hook, and the input was dropped where it lay: 22 of 2000 prompt hooks
/// run at background priority on a loaded Mac, each with its input complete,
/// and none of 2000 counted this way.
/// `None` when the wait ends first: a producer that never closes stdin costs
/// `wait` and no more.
/// Leading UTF-8 byte order marks are dropped: the Cursor CLI on Windows
/// pipes the event through PowerShell, which writes one before the JSON
/// (Cursor's forum, threads 166794 and 168407), and Windows PowerShell 5.1
/// writes one more at each pipe the event crosses, so Hide's own `$input |`
/// inside Cursor's wrapper makes two; JSON allows none.
fn read_stdin_within(wait: Duration) -> Option<(Vec<u8>, bool)> {
    const MARK: &[u8] = b"\xEF\xBB\xBF";
    let (mut payload, truncated) = read_raw_stdin_before_deadline(Instant::now() + wait)?;
    let marks = payload
        .chunks(MARK.len())
        .take_while(|chunk| *chunk == MARK)
        .count();
    payload.drain(..marks * MARK.len());
    Some((payload, truncated))
}

#[cfg(unix)]
fn read_raw_stdin_before_deadline(deadline: Instant) -> Option<(Vec<u8>, bool)> {
    use std::os::fd::AsRawFd;

    let stdin = std::io::stdin();
    let input = stdin.lock();
    read_descriptor_before_deadline(input.as_raw_fd(), deadline)
}

/// Reads `descriptor_number`, which the caller keeps open, until EOF or the
/// size cap. Only a wait for input that is not there ends at `deadline`:
/// bytes already written are read whenever this runs.
#[cfg(unix)]
#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn read_descriptor_before_deadline(
    descriptor_number: std::os::fd::RawFd,
    deadline: Instant,
) -> Option<(Vec<u8>, bool)> {
    // SAFETY: F_GETFL does not dereference a pointer and the caller holds
    // the descriptor open.
    let flags = unsafe { libc::fcntl(descriptor_number, libc::F_GETFL) };
    if flags < 0 {
        return Some((Vec::new(), false));
    }
    // SAFETY: F_SETFL changes only this process's descriptor flags. The hook
    // owns its input for its whole short lifetime, so no other reader observes it.
    if unsafe { libc::fcntl(descriptor_number, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Some((Vec::new(), false));
    }
    let mut retained = Vec::with_capacity(hide_memory::HOOK_INPUT_LIMIT_BYTES.min(16 * 1024));
    let mut buffer = [0_u8; 8192];
    loop {
        // SAFETY: `buffer` is a writable byte array and `descriptor_number`
        // is a live descriptor the caller holds.
        let read = unsafe {
            libc::read(
                descriptor_number,
                buffer.as_mut_ptr().cast::<libc::c_void>(),
                buffer.len(),
            )
        };
        if read < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::WouldBlock {
                let remaining = deadline.checked_duration_since(Instant::now())?;
                std::thread::sleep(remaining.min(Duration::from_millis(2)));
                continue;
            }
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Some((Vec::new(), false));
        }
        let read = read as usize;
        if read == 0 {
            return Some((retained, false));
        }
        let remaining_capacity = hide_memory::HOOK_INPUT_LIMIT_BYTES.saturating_sub(retained.len());
        let keep = remaining_capacity.min(read);
        retained.extend_from_slice(&buffer[..keep]);
        if keep < read {
            return Some((retained, true));
        }
    }
}

/// Windows has no nonblocking read of an anonymous pipe, so a thread reads
/// and this waits for it until the deadline; a producer that never closes
/// stdin leaves that thread blocked, and the process exits without it.
#[cfg(not(unix))]
fn read_raw_stdin_before_deadline(deadline: Instant) -> Option<(Vec<u8>, bool)> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(hide_agent_hooks::memory::read_bounded(std::io::stdin()));
    });
    match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(Ok(read)) => Some(read),
        Ok(Err(_)) => Some((Vec::new(), false)),
        Err(_) => None,
    }
}

fn run_doctor(arguments: &[String]) -> Result<String, String> {
    let home = home_directory().ok_or_else(|| "HOME is not set".to_owned())?;
    let search = hide_platform::programs::account_path()
        .ok_or_else(|| "this account's program search could not be read".to_owned())?;
    let diagnosis = Diagnosis::read(&home, &search);
    if arguments.iter().any(|argument| argument == "--json") {
        serde_json::to_string_pretty(&diagnosis)
            .map_err(|error| format!("diagnosis could not be encoded: {error}"))
    } else {
        Ok(diagnosis.render())
    }
}

fn home_directory() -> Option<PathBuf> {
    hide_platform::host::home_dir().ok()
}

fn argument_value(flag: &str, arguments: &[String]) -> Option<String> {
    let index = arguments.iter().position(|argument| argument == flag)?;
    arguments.get(index + 1).cloned()
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::Write;
    use std::os::fd::AsRawFd;

    use super::*;

    /// A deadline that had passed before the read began, as a hook on a
    /// machine too busy to run it finds its own.
    fn passed() -> Instant {
        Instant::now().checked_sub(Duration::from_secs(1)).unwrap()
    }

    /// The mini's daily journey of 2026-11-30 lost two bells in a row to a
    /// prompt hook that named no prompt, on a machine another build was
    /// starving; a hook late to its read had dropped the input lying there.
    #[test]
    fn input_already_written_is_read_by_a_hook_that_reaches_its_read_late() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        // More than one read's worth, and less than the smallest pipe holds.
        let payload = vec![b'x'; 8192 + 1];
        writer.write_all(&payload).unwrap();
        drop(writer);
        assert_eq!(
            read_descriptor_before_deadline(reader.as_raw_fd(), passed()),
            Some((payload, false))
        );
    }

    #[test]
    fn a_producer_that_never_closes_its_input_costs_the_wait_and_no_more() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"{\"prompt\":").unwrap();
        assert_eq!(
            read_descriptor_before_deadline(reader.as_raw_fd(), passed()),
            None
        );
        drop(writer);
    }
}
