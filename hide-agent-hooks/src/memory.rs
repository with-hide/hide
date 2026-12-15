//! A hook's Project Memory, asked of the core (PRD core-host-node-move D-12,
//! B14). The core owns the one store and answers for the checkout the hook's
//! pane is attested to, whichever machine the agent runs on; the hook asks
//! with its own hook request (`crate::hook_request`, what `hide workspace
//! memory` sends), the same pane proof and node link its letters come by,
//! and fails open: no answer before its deadline is a turn without Memory.
//!
//! A session start is the one moment Claude Code, Codex and Antigravity are
//! given what a start gives (the Hide global instruction, Memory's index, the
//! Project's other sessions), so a start that missed some of it leaves that
//! owed ([`StartOwed`]) in the pane's record of the session, and the
//! session's next prompts ask for it again until it is given
//! ([`prompt_memory_until`]), as Pi's and omp's script keeps
//! asking with each prompt.

use crate::counters::{self, Reporter};
use crate::delivery::{self, Failure, Stages};
use crate::hook_request::HookCommand;
use crate::runtime::{AgentRuntime, HookEvent, hook_stdout_with_context};
use hide_memory::HOOK_INPUT_LIMIT_BYTES;
use hide_memory::hook::{HookContext, HookOutcome};
use serde::{Deserialize, Serialize};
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

/// What a session's start did not give its agent, which a later prompt still
/// owes it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StartOwed {
    /// The core answered the start without Memory's index, because its read
    /// did not end in time or its store could not be read then: the global
    /// instruction and the other sessions came with that answer.
    Index,
    /// The start's ask had no answer, so nothing of it came.
    Whole,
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
/// before `deadline`, and what the session's start owes it after this ask: a
/// start's own answer says it, and a prompt asks again for what the start
/// `owed` ([`prompt_memory_until`]). A failure is recorded under `home`.
pub fn project_memory_until(
    runtime: AgentRuntime,
    event: HookEvent,
    owed: Option<StartOwed>,
    bytes: &[u8],
    exceeded: bool,
    home: &Path,
    deadline: Instant,
) -> (MemoryContext, Option<StartOwed>) {
    let input = (!exceeded)
        .then(|| serde_json::from_slice::<HookInput>(bytes).ok())
        .flatten();
    let Some(input) = input else {
        let context = MemoryContext::without(if exceeded {
            HookMemoryOutcome::InputTooLarge
        } else {
            HookMemoryOutcome::Unavailable
        });
        let owed = match event {
            HookEvent::SessionStart => context.start_owed(),
            _ => owed,
        };
        return (context, owed);
    };
    let request = MemoryRequest {
        runtime_id: runtime.memory_id(),
        event,
        prompt: input.prompt,
        session_id: input.session_id,
    };
    match event {
        HookEvent::UserPromptSubmit => prompt_memory_until(request, owed, home, deadline),
        HookEvent::SessionStart => {
            let context = memory_context_until(request, home, deadline);
            let owed = context.start_owed();
            (context, owed)
        }
        // No other event asks Memory, and none changes what the start owes.
        _ => (memory_context_until(request, home, deadline), owed),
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
            None => crate::runtime::session_start_context(
                crate::runtime::Caller::current(),
                None,
                None,
                None,
                workspace,
            ),
        }),
        _ => memory.and_then(MemoryContext::joined),
    };
    hook_stdout_with_context(runtime, event, context.as_deref())
}

/// What one hook asks Project Memory for, whatever runtime's payload it came in.
pub struct MemoryRequest<'a> {
    /// The provider id Memory keys sessions and receipts by: `claude`,
    /// `codex`, `pi` or `omp`.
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
    /// Whether the core answered the ask: false for one the hook could not
    /// send, or that had no answer by its deadline.
    pub answered: bool,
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
            answered: false,
            global: None,
            asks: None,
            sessions: None,
        }
    }

    /// What a session start that got this answer still owes the session:
    /// everything when the ask had no answer, the index when the core
    /// answered without reading Memory, and nothing once Memory answered,
    /// with its index, with none to give or as off for the Project.
    pub fn start_owed(&self) -> Option<StartOwed> {
        match self.outcome {
            _ if !self.answered => Some(StartOwed::Whole),
            HookMemoryOutcome::Provided { .. }
            | HookMemoryOutcome::Empty
            | HookMemoryOutcome::Disabled => None,
            HookMemoryOutcome::Unavailable
            | HookMemoryOutcome::Deadline
            | HookMemoryOutcome::InputTooLarge
            | HookMemoryOutcome::ProjectUnresolved => Some(StartOwed::Index),
        }
    }

    /// This prompt's context with `start`, the answer to the session start
    /// asked again for what the start `owed`, and what the start owes after
    /// it. The index and the prompt's cards share Memory's one quota
    /// ([`bounded_capsule`]), where an index that does not fit stays owed;
    /// the global instruction and the other sessions come only to a session
    /// whose start gave none of it.
    fn with_owed_start(self, start: Self, owed: StartOwed) -> (Self, Option<StartOwed>) {
        if !start.answered {
            return (self, Some(owed));
        }
        let still = start.start_owed();
        let whole = owed == StartOwed::Whole;
        let (context, index_kept) = bounded_capsule(
            start.context.as_deref().unwrap_or_default(),
            self.context.as_deref().unwrap_or_default(),
        );
        let global = start.global.filter(|_| whole);
        let sessions = crate::runtime::open_sessions_within_limit(
            global.as_deref(),
            start.context.as_deref(),
            start.sessions.as_deref().filter(|_| whole),
        )
        .map(str::to_owned);
        (
            Self {
                context,
                global: global.or(self.global),
                sessions: sessions.or(self.sessions),
                ..self
            },
            still.or((!index_kept).then_some(StartOwed::Index)),
        )
    }

    /// A session start's whole context: the global instruction, Memory's
    /// index and the start text, then `workspace`, the Workspace note of a
    /// live pane, and the open sessions, under one limit
    /// ([`crate::runtime::session_start_context`]).
    pub fn session_start(&self, workspace: Option<&str>) -> String {
        crate::runtime::session_start_context(
            crate::runtime::Caller::current(),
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
        answered: true,
        global: answer.global,
        asks: answer.asks,
        sessions: answer.sessions,
    }
}

/// A prompt's Memory for `request`, and with it what the session's start
/// still `owed` it, asked again as a session start; the second value is what
/// the start owes after this prompt, for [`keep_start_owed`] once the context
/// reached the agent. The prompt is asked first, since its cards come before
/// the index in Memory's quota and both asks share `deadline`.
pub fn prompt_memory_until(
    request: MemoryRequest<'_>,
    owed: Option<StartOwed>,
    home: &Path,
    deadline: Instant,
) -> (MemoryContext, Option<StartOwed>) {
    let Some(owed) = owed else {
        return (memory_context_until(request, home, deadline), None);
    };
    let start = MemoryRequest {
        runtime_id: request.runtime_id,
        event: HookEvent::SessionStart,
        prompt: None,
        session_id: request.session_id.clone(),
    };
    let prompt = memory_context_until(request, home, deadline);
    prompt.with_owed_start(memory_context_until(start, home, deadline), owed)
}

/// Keeps what the start of `who`'s session in `pane` still owes it, in the
/// pane's record of the session ([`counters::owe_start`]). A record that
/// could not be written is `memory_owed_record`: the session goes on without
/// what its start missed.
pub fn keep_start_owed(home: &Path, pane: &str, who: Reporter<'_>, owed: Option<StartOwed>) {
    if counters::owe_start(home, pane, who, owed).is_err() {
        delivery::diagnose(home, "memory_owed_record");
    }
    // A seat's record is its own; writing it also drops those of seats whose
    // process ended, so the records stay as many as the seats that run.
    if let Some(references) = crate::pane::seat_reference()
        .as_deref()
        .and_then(Path::parent)
        && counters::forget_ended_seats(home, references).is_err()
    {
        delivery::diagnose(home, "memory_owed_record");
    }
}

/// Keep complete envelopes so a signed receipt never names a cut card.
/// Prompt bodies take priority; a deferred index is asked again next turn.
/// Letters are appended by the caller after this Memory-only quota.
pub fn bounded_capsule(index: &str, bodies: &str) -> (Option<String>, bool) {
    use hide_memory::hook::{RENDERED_TOKEN_LIMIT, estimated_tokens};
    if estimated_tokens(bodies) > RENDERED_TOKEN_LIMIT {
        return (
            (!index.is_empty() && estimated_tokens(index) <= RENDERED_TOKEN_LIMIT)
                .then(|| index.to_owned()),
            true,
        );
    }
    let combined = format!("{index}{bodies}");
    if estimated_tokens(&combined) <= RENDERED_TOKEN_LIMIT {
        ((!combined.is_empty()).then_some(combined), true)
    } else {
        ((!bodies.is_empty()).then(|| bodies.to_owned()), false)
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
            answered: true,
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
    fn a_first_prompt_keeps_its_whole_signed_body_within_the_shared_quota() {
        let index = format!(
            "<hide-memory-index>{}</hide-memory-index>",
            "index ".repeat(600)
        );
        let bodies = format!(
            "<hide-memory-context>{}</hide-memory-context><hide-memory-receipt items=\"m1@2\" auth=\"synthetic\" />",
            "body ".repeat(600)
        );
        let (capsule, index_kept) = bounded_capsule(&index, &bodies);
        let capsule = capsule.unwrap();
        assert!(!index_kept);
        assert_eq!(capsule, bodies);
        assert!(hide_memory::hook::estimated_tokens(&capsule) <= 1200);
        let (capsule, index_kept) = bounded_capsule(
            "<hide-memory-index>one</hide-memory-index>",
            "<hide-memory-context>two</hide-memory-context>",
        );
        assert!(index_kept);
        assert!(
            capsule
                .unwrap()
                .contains("one</hide-memory-index><hide-memory-context>two")
        );
    }

    /// A start owes its session what its answer did not give: nothing once
    /// Memory answered, the index when the core answered without reading
    /// it, and everything when the ask had no answer.
    #[test]
    fn a_start_owes_what_its_answer_did_not_give() {
        let answered = |outcome| MemoryContext {
            answered: true,
            ..MemoryContext::without(outcome)
        };
        for given in [
            HookMemoryOutcome::Provided { count: 1 },
            HookMemoryOutcome::Empty,
            HookMemoryOutcome::Disabled,
        ] {
            assert_eq!(answered(given.clone()).start_owed(), None, "{given:?}");
        }
        for unread in [HookMemoryOutcome::Unavailable, HookMemoryOutcome::Deadline] {
            assert_eq!(
                answered(unread.clone()).start_owed(),
                Some(StartOwed::Index),
                "{unread:?}"
            );
            assert_eq!(
                MemoryContext::without(unread).start_owed(),
                Some(StartOwed::Whole)
            );
        }
    }

    /// A prompt carries what its session's start owed once the start's ask
    /// is answered: the index beside the prompt's own cards, and the global
    /// instruction and the other sessions only for a start that gave none.
    #[test]
    fn a_prompt_carries_what_the_start_owed_once_it_is_answered() {
        const INDEX: &str = "<hide-memory-index>index</hide-memory-index>\n";
        const CARDS: &str = "<hide-memory-context>cards</hide-memory-context>\n";
        let prompt = MemoryContext {
            context: Some(CARDS.into()),
            outcome: HookMemoryOutcome::Provided { count: 1 },
            answered: true,
            global: None,
            asks: Some("<asks/>\n".into()),
            sessions: None,
        };
        let start = MemoryContext {
            context: Some(INDEX.into()),
            outcome: HookMemoryOutcome::Provided { count: 1 },
            answered: true,
            global: Some("<global/>\n".into()),
            asks: None,
            sessions: Some("<sessions/>\n".into()),
        };
        let (given, still) = prompt
            .clone()
            .with_owed_start(start.clone(), StartOwed::Index);
        assert_eq!(still, None);
        assert_eq!(
            given.joined(),
            Some(format!("{INDEX}{CARDS}<asks/>\n")),
            "the start already gave the instruction and the sessions"
        );
        let (given, still) = prompt
            .clone()
            .with_owed_start(start.clone(), StartOwed::Whole);
        assert_eq!(still, None);
        assert_eq!(
            given.joined(),
            Some(format!("<global/>\n{INDEX}{CARDS}<sessions/>\n<asks/>\n"))
        );
        // No answer again: the prompt is its own, and the start owes the same.
        let unanswered = MemoryContext::without(HookMemoryOutcome::Deadline);
        assert_eq!(
            prompt.clone().with_owed_start(unanswered, StartOwed::Whole),
            (prompt.clone(), Some(StartOwed::Whole))
        );
        // Answered without Memory: what came is given, and the index is owed.
        let unread = MemoryContext {
            context: None,
            outcome: HookMemoryOutcome::Deadline,
            ..start.clone()
        };
        let (given, still) = prompt.clone().with_owed_start(unread, StartOwed::Whole);
        assert_eq!(still, Some(StartOwed::Index));
        assert_eq!(
            given.joined(),
            Some(format!("<global/>\n{CARDS}<sessions/>\n<asks/>\n"))
        );
        // An index that does not fit beside the prompt's cards waits.
        let large = |name: &str| format!("<{name}>{}</{name}>", "word ".repeat(600));
        let (given, still) = MemoryContext {
            context: Some(large("hide-memory-context")),
            ..prompt.clone()
        }
        .with_owed_start(
            MemoryContext {
                context: Some(large("hide-memory-index")),
                ..start
            },
            StartOwed::Index,
        );
        assert_eq!(still, Some(StartOwed::Index));
        assert_eq!(given.context, Some(large("hide-memory-context")));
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

        let (memory, owed) = project_memory_until(
            AgentRuntime::Codex,
            HookEvent::SessionStart,
            None,
            &payload,
            false,
            temp.path(),
            Instant::now(),
        );
        // Nothing of the start came, so all of it is still owed.
        assert_eq!(owed, Some(StartOwed::Whole));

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
