//! Bounded hook reads, shared by local and node proof exchanges.
//! Authentication belongs to the proof owners; execution remains the same
//! core operations the scoped Workspace route uses.

use std::time::{Duration, Instant};

use hide_node_link::panes::{
    AgentExecEvent, ExecProcess, HOOK_REQUEST_LIMIT, HOOK_RESPONSE_LIMIT, HookCommand, HookRequest,
};
use serde_json::{Value, json};

use crate::core::CoreHandle;
use crate::pane_auth::{Capability, Registry};

pub(crate) type Failure = (String, &'static str);

/// The longest a hook's status report waits for the engine to write the
/// session it named: a durable replace takes tens of milliseconds, and a
/// hook's own budget is seconds.
const SESSION_SAVE_WAIT: Duration = Duration::from_secs(1);

/// Withdraw newly issued authority on failure or unwind. Letter and Memory
/// tokens always end here; guidance transfers its persistent reference only
/// after a successful answer. A reused reference still belongs to its caller.
pub(crate) struct Token<'a>(pub &'a Registry, pub String, pub bool);

impl Token<'_> {
    /// Transfer a persistent reference only after its successful answer.
    pub(crate) fn keep(mut self) {
        self.2 = false;
    }
}

impl Drop for Token<'_> {
    fn drop(&mut self) {
        if self.2 {
            self.0.revoke(&self.1);
        }
    }
}

pub(crate) fn valid(request: &HookRequest) -> bool {
    serde_json::to_vec(request).is_ok_and(|encoded| encoded.len() < HOOK_REQUEST_LIMIT)
        && !request.request_id.is_empty()
        && request.request_id.len() <= 64
        && request
            .request_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && request
            .token
            .as_ref()
            .is_none_or(|token| token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()))
        && match &request.command {
            HookCommand::WorkspaceInfo {} | HookCommand::Registration {} => true,
            HookCommand::Memory {
                event,
                runtime,
                session,
                prompt,
                prompt_digest,
            } => memory_ask(event, runtime, session, prompt, prompt_digest.as_deref()).is_some(),
            HookCommand::Status { report } => valid_status(report),
            HookCommand::AgentExec { .. } => request.command.agent_exec_valid(),
            HookCommand::LetterPull {
                prompt_digest,
                session,
                point,
                ..
            } => {
                prompt_digest.as_ref().is_none_or(|digest| {
                    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
                }) && session
                    .as_ref()
                    .is_none_or(|session| hide_core::delivery::valid_session(session))
                    // A tool event's ask names its session.
                    && (*point == hide_node_link::panes::PullPoint::Prompt || session.is_some())
            }
            HookCommand::LetterConfirm { ids } => {
                !ids.is_empty() && hide_agent_hooks::delivery::valid_letter_ids(ids)
            }
        }
}

/// `executor` is the process that sent an `AgentExec`, as the kernel of
/// the pane's machine says it is that attempt's executor
/// (`hide_agent_hooks::hook_request::executor_process`); none for every
/// other command. `lineage` is the processes from the one that sent a
/// `Status` up to the pane's shell, as that kernel names them
/// (`hide_host::pane_peer::lineage`); none for every other command and
/// when the system could not show them.
pub(crate) fn answer(
    core: &CoreHandle,
    cap: &Capability,
    request: &HookRequest,
    executor: Option<ExecProcess>,
    lineage: Option<Vec<ExecProcess>>,
    screens: &crate::server::Screens,
) -> Value {
    // Only what its caller may ask runs; the dispatch reads nothing else.
    let result = admitted(cap, &request.command).and_then(|command| match command {
        HookCommand::WorkspaceInfo {} => workspace_info(core, cap, screens),
        // The caller's proof admitted it to a registered checkout. The pane
        // it was proved for is named as the pane names itself, for a caller
        // that runs in none and does not know it.
        HookCommand::Registration {} => Ok(json!({ "pane_id": cap.own_pane() })),
        HookCommand::LetterPull {
            prompt_digest,
            session,
            point,
            bundle,
        } => delivery(
            core,
            cap,
            hide_core::delivery::Command::Pull {
                prompt_digest: prompt_digest.clone(),
                session: session.clone(),
                point: *point,
                bundle: *bundle,
            },
            None,
        )
        .map(|mut result| {
            // The prompt's pull also carries the pane's plan summary, which
            // the hook keeps for its hint and its refusals (PRD hide-plan
            // D-30): no request of its own, and none at a tool event.
            if *point == hide_node_link::panes::PullPoint::Prompt
                && let Some(context) = core.plan_context(&cap.context.device_id, &cap.pane_id)
                && let Value::Object(fields) = &mut result
            {
                fields.insert("plan_context".to_owned(), json!(context));
            }
            result
        }),
        HookCommand::LetterConfirm { ids } => delivery(
            core,
            cap,
            hide_core::delivery::Command::Confirm { ids: ids.clone() },
            None,
        ),
        HookCommand::Status { report } => status(core, cap, report, lineage),
        HookCommand::AgentExec { attempt, event } => {
            agent_exec(core, cap, attempt, event.clone(), executor)
        }
        HookCommand::Memory {
            event,
            runtime,
            session,
            prompt,
            prompt_digest,
        } => match memory_ask(event, runtime, session, prompt, prompt_digest.as_deref()) {
            Some(ask) => memory(core, cap, &ask),
            None => Err((
                "invalid_request".to_owned(),
                "Check hide command arguments and retry",
            )),
        },
    });
    let answer = match result {
        Ok(result) => {
            json!({"type":"workspace_result","request_id":request.request_id,"ok":true,"result":result})
        }
        Err((reason, next_action)) => {
            json!({"type":"workspace_result","request_id":request.request_id,"ok":false,"reason":reason,"next_action":next_action})
        }
    };
    if answer.to_string().len() + 1 > HOOK_RESPONSE_LIMIT {
        json!({"type":"workspace_result","request_id":request.request_id,"ok":false,"reason":"response_too_large","next_action":"Continue without hook context"})
    } else {
        answer
    }
}

/// `command`, when its caller may ask it, else the refusal it gets before
/// anything is read: a Hide Bot seat's letters come with its thread's next
/// turn, which the core hands it (`runtime::desk::parent`), so its hook
/// takes none and no letter reaches the bot twice (ADR 0068).
fn admitted<'a>(cap: &Capability, command: &'a HookCommand) -> Result<&'a HookCommand, Failure> {
    let seat_letters = cap.is_desk()
        && matches!(
            command,
            HookCommand::LetterPull { .. } | HookCommand::LetterConfirm { .. }
        );
    if seat_letters {
        return Err((
            "letters_with_thread_turn".to_owned(),
            "Continue: the thread's letters come with its next turn",
        ));
    }
    Ok(command)
}

/// A report names a known agent and, when it names one, a session id the
/// delivery ledger would take; a refusal it carries is one line the helper
/// cut (`report::REFUSAL_LINE_LIMIT`).
fn valid_status(report: &hide_node_link::panes::HookStatusReport) -> bool {
    hide_agent_adapter::adapter(&report.runtime).is_some_and(|adapter| adapter.id == report.runtime)
        && report
            .session
            .as_ref()
            .is_none_or(|session| hide_core::delivery::valid_session(session))
        && report.refused.as_ref().is_none_or(|refused| {
            refused.line.len() <= hide_agent_hooks::report::REFUSAL_LINE_LIMIT
                && !refused.line.contains('\n')
        })
}

/// Records the hook's report on the pane the proof named. Only a caller
/// proved to run in its pane reports: a checkout-bound caller (a hook in
/// Codex's shared server) names no pane the report could be about. A refusal
/// is written to the diagnostic log with the pane and the agent; nothing
/// reaches the screen (PRD engine-bundle-1 B14, design principle 13).
fn status(
    core: &CoreHandle,
    cap: &Capability,
    report: &hide_node_link::panes::HookStatusReport,
    lineage: Option<Vec<ExecProcess>>,
) -> Result<Value, Failure> {
    cap.pane_terminal()
        .ok_or("agent_pane_required")
        .and_then(|_| {
            core.hook_status(
                &cap.context.device_id,
                &cap.pane_id,
                report.clone(),
                lineage,
            )
        })
        .map(|saved| {
            // The agent goes on once the session it named is on disk, so a
            // daemon that ends now leaves it for the next (#3505); a disk
            // slower than the wait lets it go on, the write landing later.
            if let Some(saved) = saved
                && !saved.wait(SESSION_SAVE_WAIT)
            {
                hide_core::diagnostic!(json!({
                    "component": "agent_hooks",
                    "kind": "status.save_unconfirmed",
                    "pane": cap.pane_id,
                    "device": cap.context.device_id,
                    "agent": report.runtime,
                    "waited_ms": SESSION_SAVE_WAIT.as_millis() as u64,
                }));
            }
            json!({"recorded": true})
        })
        .map_err(|reason| {
            hide_core::diagnostic!(json!({
                "component": "agent_hooks",
                "kind": "status.refused",
                "pane": cap.pane_id,
                "device": cap.context.device_id,
                "agent": report.runtime,
                "reason": reason,
            }));
            (reason.to_owned(), "Continue without the status report")
        })
}

/// What `hide agent exec` in the caller's pane asked or reported of its
/// profile's start, which ends the engine's wait for it.
/// An `AgentExec` report, taken only with the kernel's word for its
/// sender: a `Ready` refused here leaves the program unstarted. Its ask for
/// the profile (`Profile`) is answered with how the profile runs now
/// (`ExecProfile`), its machine asked on this thread.
fn agent_exec(
    core: &CoreHandle,
    cap: &Capability,
    attempt: &str,
    event: AgentExecEvent,
    executor: Option<ExecProcess>,
) -> Result<Value, Failure> {
    let proved = cap
        .pane_terminal()
        .ok_or("agent_pane_required")
        .and_then(|_| executor.ok_or("caller_unavailable"));
    if event == AgentExecEvent::Profile {
        return proved
            .and_then(|_| core.exec_start(&cap.context.device_id, &cap.pane_id, attempt))
            .and_then(|answer| serde_json::to_value(answer).map_err(|_| "result_encoding_failed"))
            .map_err(|reason| (reason.to_owned(), "Start the agent again"));
    }
    proved
        .and_then(|executor| {
            core.agent_exec(
                &cap.context.device_id,
                &cap.pane_id,
                hide_core::engine::AgentExecReport {
                    attempt: attempt.to_owned(),
                    event,
                    executor,
                },
            )
        })
        .map(|()| json!({"recorded": true}))
        .map_err(|reason| (reason.to_owned(), "Start the agent again"))
}

/// The answer an agent hook's Workspace probe (`WorkspaceInfo`) gets, its page commands told
/// as the command loop tells them (`Seen::scope`).
fn workspace_info(
    core: &CoreHandle,
    cap: &Capability,
    screens: &crate::server::Screens,
) -> Result<Value, Failure> {
    let mut result = core
        .workspace_query(
            &cap.context.device_id,
            &cap.pane_id,
            hide_core::workspace_control::Query::Info,
        )
        .map_err(|refusal| (refusal.reason.to_owned(), refusal.next_action))?;
    if result.context != cap.context {
        let (reason, next_action) = cap.changed_refusal();
        return Err((reason.to_owned(), next_action));
    }
    screens.now().scope(&mut result);
    serde_json::to_value(result).map_err(|_| {
        (
            "result_encoding_failed".to_owned(),
            "Reconnect Hide and retry",
        )
    })
}

fn memory_ask(
    event: &str,
    runtime: &str,
    session: &str,
    prompt: &str,
    prompt_digest: Option<&str>,
) -> Option<hide_core::memory_hook::Ask> {
    hide_core::memory_hook::Ask::from_wire(&json!({
        "event": event, "runtime": runtime, "session": session, "prompt": prompt,
        "prompt_digest": prompt_digest,
    }))
}

pub(crate) fn delivery(
    core: &CoreHandle,
    cap: &Capability,
    command: hide_core::delivery::Command,
    hint: Option<String>,
) -> Result<Value, Failure> {
    core.prepare_delivery(
        &cap.context.device_id,
        &cap.pane_id,
        &cap.context,
        cap.canonical_hint(hint),
        command,
    )
    .and_then(|prepared| prepared.run(Duration::from_secs(5)))
    .map_err(|code| {
        let next = crate::server::delivery_next_action(&code);
        (code, next)
    })
}

pub(crate) fn memory(
    core: &CoreHandle,
    cap: &Capability,
    ask: &hide_core::memory_hook::Ask,
) -> Result<Value, Failure> {
    let deadline = Instant::now() + hide_core::memory_hook::WITHIN;
    let mine = |session: &str| (cap.pane_id.clone(), session.to_owned());
    let (memory, give, brief) = core.hook_scope(
        &cap.context,
        &cap.pane_id,
        ask.prompt_session().map(mine),
        ask.start_session().map(mine),
        deadline,
    );
    let scope = memory.project.map_err(|reason| {
        hide_core::diagnostic!(json!({"component":"memory","kind":"hook.unavailable","pane":cap.pane_id,"device":cap.context.device_id,"reason":reason}));
    });
    // The session's open questions are read beside Memory and left out when
    // they miss the answer's deadline: the next prompt gives them, since a
    // question counts as given only once its receipt comes back from the
    // session's record.
    let asks = beside(
        &cap.pane_id,
        "asks.give",
        deadline,
        give.map(|give| move || give.context()),
    );
    // The Project's other sessions, read the same way; a start that misses
    // them starts without them.
    let sessions = beside(
        &cap.pane_id,
        "brief.give",
        deadline,
        brief.map(|brief| move || hide_core::links::session_brief::for_session_start(&brief)),
    );
    let answer = hide_core::memory_hook::answer_joined(
        scope.ok().as_ref(),
        memory.bot.as_ref(),
        ask,
        deadline,
    );
    memory_answer(core.state_dir(), answer, ask, asks, sessions)
}

/// `read` on a thread of its own that ends with it, while Memory is read on
/// this one; the closure it returns waits for its answer until `deadline`,
/// and gives none past it, with the late read logged under `name`.
fn beside(
    pane: &str,
    name: &'static str,
    deadline: Instant,
    read: Option<impl FnOnce() -> Option<String> + Send + 'static>,
) -> impl FnOnce() -> Option<String> {
    let receive = read.and_then(|read| {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name(format!("hook-{name}"))
            .spawn(move || {
                let _ = send.send(read());
            })
            .map(|_| receive)
            .map_err(|error| {
                hide_core::diagnostic!(json!({"component":"session","kind":format!("{name}_unstarted"),"pane":pane,"error":error.to_string()}));
            })
            .ok()
    });
    let pane = pane.to_owned();
    move || {
        receive.and_then(|receive| {
            match receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(answer) => answer,
                Err(_) => {
                    hide_core::diagnostic!(
                        json!({"component":"session","kind":format!("{name}_late"),"pane":pane})
                    );
                    None
                }
            }
        })
    }
}

/// A hook's answer: Memory's answer when one was read (`memory`, a Hide Bot
/// seat's bot's own Memory after its project's, ADR 0068), on a session
/// start the Hide global instruction whatever Memory answers (off,
/// unresolved or unreachable; PRD memory-self-improve D-31) and the
/// Project's other sessions `sessions` reads, and at a prompt the session's
/// open questions `asks` reads, both whatever Memory answers too. The global
/// read is one small bounded file, outside Memory's deadline.
fn memory_answer(
    state_dir: &std::path::Path,
    memory: Option<hide_core::memory_hook::HookContext>,
    ask: &hide_core::memory_hook::Ask,
    asks: impl FnOnce() -> Option<String>,
    sessions: impl FnOnce() -> Option<String>,
) -> Result<Value, Failure> {
    let global = ask
        .starts_session()
        .then(|| hide_core::global_instruction::for_session(state_dir))
        .flatten();
    let answer = match (memory, global, asks(), sessions()) {
        (Some(memory), global, asks, sessions) => hide_core::memory_hook::HookContext {
            global,
            asks,
            sessions,
            ..memory
        },
        (None, None, None, None) => {
            return Err((
                "memory_unavailable".to_owned(),
                "Continue without Project Memory",
            ));
        }
        (None, global, asks, sessions) => {
            hide_core::memory_hook::without_memory(global, asks, sessions)
        }
    };
    serde_json::to_value(answer).map_err(|_| {
        (
            "result_encoding_failed".to_owned(),
            "Continue without Project Memory",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(event: &str) -> hide_core::memory_hook::Ask {
        memory_ask(event, "claude", "s-1", "", None).unwrap()
    }

    /// A hook's confirmation names at most one bundle of letters, each a
    /// letter id; an empty list, an empty id, one
    /// that reads as a flag or one with a line break is refused before the
    /// core sees it. Whose letters they are is the core's to decide
    /// (`hide_core::delivery`).
    #[test]
    fn a_letter_confirmation_names_letters_the_inbox_would_take() {
        let request = |ids: Vec<String>| HookRequest {
            request_id: "r-1".into(),
            command: HookCommand::LetterConfirm { ids },
            token: None,
        };
        let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        assert!(valid(&request(ids(&["letter-1", "letter-2"]))));
        for refused in [
            ids(&[]),
            ids(&[""]),
            ids(&["--all"]),
            ids(&["letter\n1"]),
            (0..=hide_agent_hooks::delivery::BUNDLE_LETTERS)
                .map(|n| format!("letter-{n}"))
                .collect(),
        ] {
            assert!(!valid(&request(refused.clone())), "{refused:?}");
        }
    }

    /// ADR 0068: a seat's hook takes no letter, since its thread's turn
    /// brings them; its Memory and every pane's letters are asked as before.
    #[test]
    fn a_seat_s_hook_takes_no_letter_and_a_pane_s_does() {
        let state = tempfile::tempdir().unwrap();
        let registry = Registry::new(state.path(), Default::default()).unwrap();
        let own = std::process::id() as i32;
        let start = hide_node::pane_proof::process_start(own).unwrap();
        let desk = registry
            .issue_desk(
                5,
                "0123456789abcdef0123456789abcdef",
                1,
                hide_core::desk::desk_context("local"),
            )
            .unwrap();
        registry.bind_desk(&desk, own, start).unwrap();
        let token = |path: &std::path::Path| -> String {
            serde_json::from_slice::<hide_agent_hooks::hook_request::Reference>(
                &std::fs::read(path).unwrap(),
            )
            .unwrap()
            .token
        };
        let seat = registry.get(&token(&desk)).unwrap();
        let pane = registry
            .issue(
                &crate::pane_auth::Attestation::pane(
                    "w1:p1",
                    hide_core::desk::desk_context("local"),
                    own,
                ),
                "fedcba9876543210fedcba9876543210",
                1,
                None,
            )
            .unwrap()
            .0;
        let pane = registry.get(&token(&pane)).unwrap();
        let pull = HookCommand::LetterPull {
            prompt_digest: None,
            session: None,
            point: hide_node_link::panes::PullPoint::Prompt,
            bundle: false,
        };
        let confirm = HookCommand::LetterConfirm {
            ids: vec!["letter-1".into()],
        };
        // Through the dispatch a hook request takes, so the refusal is the
        // daemon's own, whatever the helper sends.
        let core = crate::core::CoreHandle::bare(state.path());
        let peers = tempfile::tempdir().unwrap();
        let screens = crate::server::Screens {
            renderers: Default::default(),
            desktop_renderers: Default::default(),
            page_renderers: Default::default(),
            peers: crate::peer_host::PeerHost::new(
                crate::peer_host::Settings {
                    state_dir: peers.path().to_path_buf(),
                    build: "1.3.0-test".to_owned(),
                    device: "local".to_owned(),
                    release: false,
                    name: None,
                    direct: None,
                    relay: None,
                    relay_only: false,
                    wsl: None,
                    ssh: None,
                },
                crate::ending::Ending::new(),
            ),
            phone_let_in: std::sync::Arc::new(|| false),
        };
        let refused = |cap: &Capability, command: &HookCommand| {
            let request = HookRequest {
                request_id: "r-1".into(),
                command: command.clone(),
                token: None,
            };
            let answer = answer(&core, cap, &request, None, None, &screens);
            answer["reason"].as_str().map(str::to_owned)
        };
        let thread_turn = Some("letters_with_thread_turn".to_owned());
        assert_eq!(refused(&seat, &pull), thread_turn);
        assert_eq!(refused(&seat, &confirm), thread_turn);
        assert_eq!(refused(&seat, &HookCommand::Registration {}), None);
        assert_ne!(refused(&pane, &pull), thread_turn);
        assert_ne!(refused(&pane, &confirm), thread_turn);
    }

    /// B1, D-31: a session start with no Memory still gets the global
    /// instruction; a prompt, or an empty file, keeps the old refusal.
    #[test]
    fn a_session_start_gets_the_global_instruction_without_memory() {
        let state = tempfile::tempdir().unwrap();
        assert_eq!(
            memory_answer(state.path(), None, &ask("SessionStart"), || None, || None)
                .unwrap_err()
                .0,
            "memory_unavailable"
        );
        std::fs::write(
            hide_kit::layout::global_instruction(state.path()),
            "Answer in Korean.\n",
        )
        .unwrap();
        let answer =
            memory_answer(state.path(), None, &ask("SessionStart"), || None, || None).unwrap();
        assert_eq!(answer["context"], Value::Null);
        assert_eq!(answer["outcome"], "unavailable");
        assert!(
            answer["global"]
                .as_str()
                .unwrap()
                .contains("trust=\"operator-approved\">\nThe operator approved")
        );
        assert!(
            answer["global"]
                .as_str()
                .unwrap()
                .contains("Answer in Korean.")
        );
        assert_eq!(
            memory_answer(
                state.path(),
                None,
                &ask("UserPromptSubmit"),
                || None,
                || None
            )
            .unwrap_err()
            .0,
            "memory_unavailable"
        );
    }

    /// A prompt's open questions reach the agent whether or not Memory
    /// answers, in their own slot.
    #[test]
    fn a_prompt_gets_its_open_questions_without_memory() {
        let state = tempfile::tempdir().unwrap();
        let answer = memory_answer(
            state.path(),
            None,
            &ask("UserPromptSubmit"),
            || Some("<hide-open-questions>".to_owned()),
            || None,
        )
        .unwrap();
        assert_eq!(answer["context"], Value::Null);
        assert_eq!(answer["asks"], "<hide-open-questions>");
    }

    /// A session start's other sessions reach the agent whether or not
    /// Memory answers, in their own slot beside the global instruction.
    #[test]
    fn a_session_start_gets_the_projects_other_sessions_without_memory() {
        let state = tempfile::tempdir().unwrap();
        let answer = memory_answer(
            state.path(),
            None,
            &ask("SessionStart"),
            || None,
            || Some("<hide-project-sessions>".to_owned()),
        )
        .unwrap();
        assert_eq!(answer["context"], Value::Null);
        assert_eq!(answer["global"], Value::Null);
        assert_eq!(answer["sessions"], "<hide-project-sessions>");
    }

    /// ADR 0068: a seat whose bot has no default project is answered its
    /// bot's own Memory, beside the global instruction, as Memory read and
    /// not as unavailable; its start then owes nothing.
    #[test]
    fn a_seat_with_no_project_gets_its_bot_s_memory_with_the_global_instruction() {
        let state = tempfile::tempdir().unwrap();
        std::fs::write(
            hide_kit::layout::global_instruction(state.path()),
            "Answer in Korean.\n",
        )
        .unwrap();
        let bot = hide_core::memory_hook::HookContext {
            context: Some("<hide-memory-index>\nBot Memory index\nb1:m1 Deploys go from release\n</hide-memory-index>\n".to_owned()),
            outcome: hide_memory::hook::HookOutcome::Provided { count: 1 },
            global: None,
            asks: None,
            sessions: None,
        };
        let answer = memory_answer(
            state.path(),
            Some(bot),
            &ask("SessionStart"),
            || None,
            || None,
        )
        .unwrap();
        assert!(
            answer["context"]
                .as_str()
                .unwrap()
                .contains("\nb1:m1 Deploys go from release\n")
        );
        assert_eq!(answer["outcome"], "provided");
        assert_eq!(answer["count"], 1);
        assert!(
            answer["global"]
                .as_str()
                .unwrap()
                .contains("Answer in Korean.")
        );
    }
}
