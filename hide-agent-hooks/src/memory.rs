//! A hook's Project Memory, asked of the core (PRD core-host-node-move D-12,
//! B14). The core owns the one store and answers for the checkout the hook's
//! pane is attested to, whichever machine the agent runs on; the hook asks
//! with its own hook request (`crate::hook_request`, what `hide workspace
//! memory` sends), the same pane proof and node link its letters come by,
//! and fails open: no answer before its deadline is a turn without Memory.

use crate::delivery::{self, Failure, Stages};
use crate::hook_request::HookCommand;
use crate::runtime::{AgentRuntime, HookEvent, hook_stdout_with_context};
use hide_memory::HOOK_INPUT_LIMIT_BYTES;
use hide_memory::hook::{HookContext, HookOutcome};
use serde::Deserialize;
use std::io::{self, Read};
use std::path::Path;
use std::time::{Duration, Instant};

/// How long a hook waits for Memory, counted from the hook process's start,
/// so reading its input comes out of it (a plugin helper counts from its ask,
/// within its own deadline): inside the 2 s every hook has, and never past
/// the letter pull it runs beside.
pub const MEMORY_BUDGET: Duration = Duration::from_millis(1_250);

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum HookMemoryOutcome {
    Provided { count: usize },
    Empty,
    Disabled,
    Unavailable,
    Deadline,
    InputTooLarge,
    ProjectUnresolved,
}

#[derive(Debug, Deserialize)]
struct HookInput {
    prompt: Option<String>,
    session_id: Option<String>,
}

/// Retains only the bounded stdin prefix and stops as soon as overflow is
/// observed. The installed binary additionally puts this read behind the
/// hook's absolute process deadline.
pub fn read_bounded(mut input: impl Read) -> io::Result<(Vec<u8>, bool)> {
    let mut retained = Vec::with_capacity(HOOK_INPUT_LIMIT_BYTES.min(16 * 1024));
    let mut buffer = [0_u8; 8192];
    let mut exceeded = false;
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let remaining = HOOK_INPUT_LIMIT_BYTES.saturating_sub(retained.len());
        let keep = remaining.min(read);
        retained.extend_from_slice(&buffer[..keep]);
        exceeded |= keep < read;
        if exceeded {
            break;
        }
    }
    Ok((retained, exceeded))
}

/// The Memory the core gives the hook for `bytes`, the runtime's payload,
/// before `deadline`; a failure is recorded under `home`.
pub fn project_memory_until(
    runtime: AgentRuntime,
    event: HookEvent,
    bytes: &[u8],
    exceeded: bool,
    home: &Path,
    deadline: Instant,
) -> MemoryContext {
    if exceeded {
        MemoryContext::without(HookMemoryOutcome::InputTooLarge)
    } else {
        match serde_json::from_slice::<HookInput>(bytes) {
            Ok(input) => memory_context_until(
                MemoryRequest {
                    runtime_id: runtime.memory_id(),
                    event,
                    prompt: input.prompt,
                    session_id: input.session_id,
                },
                home,
                deadline,
            ),
            Err(_) => MemoryContext::without(HookMemoryOutcome::Unavailable),
        }
    }
}

/// The runtime's envelope for `event`, printed once with everything in it:
/// at a session start the one context [`MemoryContext::session_start`]
/// composes from `memory` (none when Memory was not asked) and `workspace`,
/// the Workspace note of a live pane; at a prompt Memory's joined context.
pub fn hook_output(
    runtime: AgentRuntime,
    event: HookEvent,
    memory: Option<&MemoryContext>,
    workspace: Option<&str>,
) -> Option<String> {
    let context = match event {
        HookEvent::SessionStart => Some(match memory {
            Some(memory) => memory.session_start(workspace),
            None => crate::runtime::session_start_context(None, None, None, workspace),
        }),
        _ => memory.and_then(MemoryContext::joined),
    };
    hook_stdout_with_context(runtime, event, context.as_deref())
}

/// What one hook asks Project Memory for, whatever runtime's payload it came in.
pub struct MemoryRequest<'a> {
    /// The provider id Memory keys sessions and receipts by: `claude`,
    /// `codex`, `opencode`, `pi` or `omp`.
    pub runtime_id: &'a str,
    /// `SessionStart` for a session's first context, `UserPromptSubmit` for a
    /// later prompt; any other event asks for nothing.
    pub event: HookEvent,
    pub prompt: Option<String>,
    pub session_id: Option<String>,
}

/// The Memory context for one hook, with its receipt, or none.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct MemoryContext {
    pub context: Option<String>,
    pub outcome: HookMemoryOutcome,
    /// The Hide global instruction a session start carries, in its own slot
    /// and under its own cap, whether or not Memory answered (PRD
    /// memory-self-improve D-31).
    pub global: Option<String>,
    /// The session's open questions a prompt gives its agent, with their
    /// receipt line, in their own slot outside Memory's quota and whether or
    /// not Memory answered (docs/status-model.md, A question still waiting).
    pub asks: Option<String>,
    /// The Project's other sessions a session start gives its agent, in
    /// their own slot outside Memory's quota and whether or not Memory
    /// answered (docs/agent-hooks.md, The Project's other sessions).
    pub sessions: Option<String>,
}

impl MemoryContext {
    fn without(outcome: HookMemoryOutcome) -> Self {
        Self {
            context: None,
            outcome,
            global: None,
            asks: None,
            sessions: None,
        }
    }

    /// A session start's whole context: the global instruction, Memory's
    /// index and the start text, then `workspace`, the Workspace note of a
    /// live pane, and the open sessions, under one limit
    /// ([`crate::runtime::session_start_context`]).
    pub fn session_start(&self, workspace: Option<&str>) -> String {
        crate::runtime::session_start_context(
            self.global.as_deref(),
            self.context.as_deref(),
            self.sessions.as_deref(),
            workspace,
        )
    }

    /// The global instruction first, then Memory's context, then the
    /// Project's other sessions, then the open questions, or none.
    pub fn joined(&self) -> Option<String> {
        let parts = [&self.global, &self.context, &self.sessions, &self.asks];
        parts.iter().any(|part| part.is_some()).then(|| {
            parts
                .iter()
                .filter_map(|part| part.as_deref())
                .collect::<String>()
        })
    }
}

/// The core's outcome as the hook records it.
impl From<HookOutcome> for HookMemoryOutcome {
    fn from(outcome: HookOutcome) -> Self {
        match outcome {
            HookOutcome::Provided { count } => Self::Provided { count },
            HookOutcome::Empty => Self::Empty,
            HookOutcome::Disabled => Self::Disabled,
            HookOutcome::Unavailable => Self::Unavailable,
            HookOutcome::Deadline => Self::Deadline,
            HookOutcome::ProjectUnresolved => Self::ProjectUnresolved,
        }
    }
}

/// [`MemoryContext`] for `request` from the core, bounded by `deadline` and
/// failing open; a failure to ask is recorded under `home` (`memory_hook`
/// `memory.unavailable` or `memory.deadline`; a panic on the thread that
/// asks is the caller's to record, with [`record_panic`]).
pub fn memory_context_until(
    request: MemoryRequest<'_>,
    home: &Path,
    deadline: Instant,
) -> MemoryContext {
    let MemoryRequest {
        runtime_id,
        event,
        prompt,
        session_id,
    } = request;
    if !matches!(event, HookEvent::SessionStart | HookEvent::UserPromptSubmit) {
        return MemoryContext::without(HookMemoryOutcome::Unavailable);
    }
    let Some(session) = session_id.filter(|session| delivery::valid_session(session)) else {
        return MemoryContext::without(HookMemoryOutcome::Unavailable);
    };
    // The digest is of the whole prompt, as the letter pull's is: a brief
    // longer than the prefix is still known for what it is.
    let (prompt, prompt_digest) = match event {
        HookEvent::UserPromptSubmit => (
            prompt
                .as_deref()
                .map(hide_memory::hook::prompt_prefix)
                .unwrap_or_default()
                .to_owned(),
            prompt.as_deref().map(delivery::prompt_digest),
        ),
        _ => (String::new(), None),
    };
    let budget_start = deadline
        .checked_sub(MEMORY_BUDGET)
        .unwrap_or_else(Instant::now);
    let asked = Instant::now();
    let (answer, timing) = delivery::ask_timed(
        HookCommand::Memory {
            event: event.name().to_owned(),
            runtime: runtime_id.to_owned(),
            session,
            prompt,
            prompt_digest,
        },
        deadline,
    );
    let answer = answer.and_then(|value| {
        serde_json::from_value::<HookContext>(value).map_err(|_| "format".into())
    });
    let answer = match answer {
        Ok(answer) => answer,
        Err(failure) => {
            let since = |at: Instant| at.saturating_duration_since(budget_start).as_millis() as u64;
            let stages = Stages {
                asked_ms: since(asked),
                connected_ms: timing.connected.map(|took| since(asked + took)),
                answered_ms: timing.answered.map(|took| since(asked + took)),
                ended_ms: since(Instant::now()),
            };
            let deadline = matches!(failure.code, "deadline" | "timeout");
            record(home, &failure, stages);
            return MemoryContext::without(if deadline {
                HookMemoryOutcome::Deadline
            } else {
                HookMemoryOutcome::Unavailable
            });
        }
    };
    MemoryContext {
        context: answer.context,
        outcome: answer.outcome.into(),
        global: answer.global,
        asks: answer.asks,
        sessions: answer.sessions,
    }
}

/// Records a failed request with the stages it reached: an answer that did
/// not come in time, before the hook's deadline or the request's, is
/// `memory_deadline`, and every other failure is `memory_unavailable` with
/// the step it stopped at kept beside it, so the record says where.
fn record(home: &Path, failure: &Failure, stages: Stages) {
    if matches!(failure.code, "deadline" | "timeout") {
        note(
            home,
            "memory_deadline",
            "memory.deadline",
            failure.code,
            false,
            Some(stages),
        );
    } else {
        note(
            home,
            "memory_unavailable",
            "memory.unavailable",
            failure.code,
            true,
            Some(stages),
        );
    }
}

/// Records that the thread asking for Memory panicked, which the turn goes
/// on without: the hook's other work never waits on it.
pub fn record_panic(home: &Path) {
    note(
        home,
        "memory_panicked",
        "memory.panicked",
        "panicked",
        false,
        None,
    );
}

#[allow(
    clippy::disallowed_macros,
    reason = "a hook's standard error is what the agent runtime shows the agent, so printing to it is the hook's output"
)]
fn note(home: &Path, cause: &str, kind: &str, code: &str, step: bool, stages: Option<Stages>) {
    if delivery::claim_at(home, cause, step.then_some(code), stages) {
        eprintln!(
            "{}",
            serde_json::json!({"component":"memory_hook","kind":kind,"code":code,"stages":stages,"diagnostic_saved":true})
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B1, D-31: the global instruction rides beside Memory's context, first,
    /// and alone when Memory gave nothing; a start's other sessions follow
    /// Memory, a prompt's open questions come last, and each comes alone too.
    #[test]
    fn the_global_instruction_comes_before_memory_and_without_it() {
        let parts = |context: Option<&str>,
                     global: Option<&str>,
                     sessions: Option<&str>,
                     asks: Option<&str>| MemoryContext {
            context: context.map(Into::into),
            outcome: HookMemoryOutcome::Empty,
            global: global.map(Into::into),
            asks: asks.map(Into::into),
            sessions: sessions.map(Into::into),
        };
        assert_eq!(
            parts(
                Some("<memory/>\n"),
                Some("<global/>\n"),
                Some("<sessions/>\n"),
                Some("<asks/>\n")
            )
            .joined()
            .as_deref(),
            Some("<global/>\n<memory/>\n<sessions/>\n<asks/>\n")
        );
        assert_eq!(
            parts(None, Some("<global/>\n"), None, None)
                .joined()
                .as_deref(),
            Some("<global/>\n")
        );
        assert_eq!(
            parts(None, None, None, Some("<asks/>\n"))
                .joined()
                .as_deref(),
            Some("<asks/>\n")
        );
        assert_eq!(
            parts(None, None, Some("<sessions/>\n"), None)
                .joined()
                .as_deref(),
            Some("<sessions/>\n")
        );
        assert_eq!(
            MemoryContext::without(HookMemoryOutcome::Disabled).joined(),
            None
        );
    }

    /// A hook asks Memory only for a session it read, so a request whose
    /// session it could not take records nothing at all.
    ///
    /// The Windows hook tests read a Memory diagnostic as proof that their
    /// payload crossed the shell, in either of the two causes a failed ask
    /// leaves (`memory_unavailable`, `memory_deadline`; with-hide/hide-private
    /// #852). That reading holds only while no record is written for a
    /// session the hook never read, which is what this case keeps true: a
    /// session of no valid id is turned away before the ask, and the
    /// diagnostics file is not made.
    #[test]
    fn a_session_the_hook_never_read_records_no_memory_cause() {
        let home = tempfile::tempdir().unwrap();
        let path = home
            .path()
            .join(".hide/agent-hooks/delivery-diagnostics.json");
        for session in [None, Some(String::new()), Some("-not-a-session".to_owned())] {
            let context = memory_context_until(
                MemoryRequest {
                    runtime_id: "antigravity",
                    event: HookEvent::SessionStart,
                    prompt: None,
                    session_id: session.clone(),
                },
                home.path(),
                Instant::now() + MEMORY_BUDGET,
            );
            assert_eq!(context.outcome, HookMemoryOutcome::Unavailable);
            assert!(
                !path.exists(),
                "{session:?} recorded a cause for a session it never read"
            );
        }
    }

    #[test]
    fn oversized_input_is_drained_but_never_parsed() {
        let bytes = vec![b'x'; HOOK_INPUT_LIMIT_BYTES + 7];
        let (retained, exceeded) = read_bounded(bytes.as_slice()).unwrap();
        assert_eq!(retained.len(), HOOK_INPUT_LIMIT_BYTES);
        assert!(exceeded);
    }

    /// A Memory request that failed is one cause, with the step it stopped
    /// at kept beside it; a panic and an answer that did not come in time
    /// name themselves, and each keeps the stages its request reached.
    #[test]
    fn a_failed_memory_request_records_the_step_it_stopped_at() {
        let home = tempfile::tempdir().unwrap();
        let stages = Stages {
            asked_ms: 4,
            connected_ms: Some(9),
            answered_ms: None,
            ended_ms: 1_250,
        };
        record(home.path(), &Failure::from("connect"), stages);
        record(home.path(), &Failure::from("timeout"), stages);
        record_panic(home.path());
        let path = home
            .path()
            .join(".hide/agent-hooks/delivery-diagnostics.json");
        let recorded: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for cause in ["memory_unavailable", "memory_deadline", "memory_panicked"] {
            assert!(recorded["last"][cause].is_u64(), "{cause}: {recorded}");
        }
        assert_eq!(
            recorded["step"],
            serde_json::json!({"memory_unavailable": "connect"})
        );
        // The record names the stage the time went to: connected at 9 ms,
        // no answer by the end of the budget.
        assert_eq!(
            recorded["stages"]["memory_deadline"],
            serde_json::json!({"asked_ms": 4, "connected_ms": 9, "ended_ms": 1_250})
        );
    }

    /// A panic on the Memory thread leaves its record, once per ten minutes
    /// like every other hook failure.
    #[test]
    fn a_memory_thread_panic_is_recorded_once() {
        let home = tempfile::tempdir().unwrap();
        record_panic(home.path());
        let path = home
            .path()
            .join(".hide/agent-hooks/delivery-diagnostics.json");
        let recorded: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(recorded["last"]["memory_panicked"].is_u64(), "{recorded}");
        assert!(!delivery::claim(home.path(), "memory_panicked"));
    }

    #[test]
    fn the_core_s_answer_reads_as_the_hook_s_outcome() {
        let answer = |value: serde_json::Value| {
            let answer = serde_json::from_value::<HookContext>(value).unwrap();
            (answer.context, HookMemoryOutcome::from(answer.outcome))
        };
        let (context, outcome) = answer(serde_json::json!({
            "context": "Project Memory:\n- Keep it.\n", "outcome": "provided", "count": 1,
        }));
        assert_eq!(outcome, HookMemoryOutcome::Provided { count: 1 });
        assert_eq!(context.as_deref(), Some("Project Memory:\n- Keep it.\n"));
        let (context, outcome) =
            answer(serde_json::json!({"context": null, "outcome": "project_unresolved"}));
        assert_eq!(outcome, HookMemoryOutcome::ProjectUnresolved);
        assert!(context.is_none());
    }

    #[test]
    fn current_runtime_prompt_fixtures_parse_and_use_the_verified_context_envelope() {
        for (runtime, bytes) in [
            (
                AgentRuntime::ClaudeCode,
                include_bytes!("../tests/fixtures/claude-user-prompt-submit.json").as_slice(),
            ),
            (
                AgentRuntime::Codex,
                include_bytes!("../tests/fixtures/codex-user-prompt-submit.json").as_slice(),
            ),
        ] {
            let input: HookInput = serde_json::from_slice(bytes).unwrap();
            assert_eq!(
                input.prompt.as_deref(),
                Some("Inspect the project memory boundary")
            );
            let output = hook_stdout_with_context(
                runtime,
                HookEvent::UserPromptSubmit,
                Some("Project Memory:\n- Keep the boundary local.\n"),
            )
            .unwrap();
            let value: serde_json::Value = serde_json::from_str(&output).unwrap();
            assert_eq!(
                value["hookSpecificOutput"]["hookEventName"],
                "UserPromptSubmit"
            );
            assert_eq!(
                value["hookSpecificOutput"]["additionalContext"],
                "Project Memory:\n- Keep the boundary local.\n"
            );
        }
    }

    #[test]
    fn an_expired_hook_keeps_only_its_base_context() {
        let temp = tempfile::tempdir().unwrap();
        let payload = serde_json::to_vec(&serde_json::json!({
            "cwd": temp.path(),
            "session_id": "expired-session"
        }))
        .unwrap();

        let memory = project_memory_until(
            AgentRuntime::Codex,
            HookEvent::SessionStart,
            &payload,
            false,
            temp.path(),
            Instant::now(),
        );

        assert_eq!(memory.outcome, HookMemoryOutcome::Deadline);
        let output = hook_output(
            AgentRuntime::Codex,
            HookEvent::SessionStart,
            Some(&memory),
            None,
        );
        let output: serde_json::Value = serde_json::from_str(output.as_ref().unwrap()).unwrap();
        assert_eq!(
            output["hookSpecificOutput"]["additionalContext"],
            crate::runtime::START_CONTEXT
        );
    }
}
