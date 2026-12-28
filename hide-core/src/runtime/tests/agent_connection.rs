//! How many Claude Code and Codex sessions run on each machine, and whether
//! Hide hears each one's pane (PRD settings-cleanup B16, B19, B26 to B28,
//! D-23). Expected answers come from the PRD, not from the projector.

use super::*;
use crate::agent_sleep_engine::EndError;
use crate::model::{
    PaneConnectionReason, PaneConnectionSnapshot, PaneLayoutNodeSnapshot, PaneLayoutSnapshot,
    PaneReopenFailure, PaneReopenSnapshot,
};
use crate::pane_reopen::ReopenFailure;
use hide_agent_hooks::{AgentRuntime, HookStatus};

/// One engine session with one pane per `(pane id, agent, hook reported)`;
/// whether the pane's hook reported is the core's record, not the engine's
/// ([`feed`]).
fn session(panes: &[(&str, &str, bool)]) -> serde_json::Value {
    let agents = panes
        .iter()
        .enumerate()
        .map(|(index, (pane, agent, _))| {
            serde_json::json!({
                "id": format!("agent-{pane}"), "pane_id": pane, "agent": agent,
                "agent_status": "idle", "state_change_seq": index + 1,
                "cwd": "/fixture", "workspace_label": "Fixture",
                "agent_session": {"kind": "id", "value": format!("session-{pane}")},
                "tokens": {"task": format!("Task of {pane}")},
            })
        })
        .collect::<Vec<_>>();
    let pane_rows = panes
        .iter()
        .map(|(pane, _, _)| serde_json::json!({"pane_id": pane, "cwd": "/fixture", "tokens": {}}))
        .collect::<Vec<_>>();
    // One pane per tab: a tab of several panes needs an authoritative split.
    let tabs = (0..panes.len())
        .map(|index| serde_json::json!({"workspace_id": "w1", "tab_id": format!("t{index}"), "label": ""}))
        .collect::<Vec<_>>();
    let layouts = panes
        .iter()
        .enumerate()
        .map(|(index, (pane, _, _))| {
            serde_json::json!({
                "workspace_id": "w1", "tab_id": format!("t{index}"), "zoomed": false,
                "area": {"x": 0, "y": 0, "width": 80, "height": 24},
                "focused_pane_id": pane,
                "panes": [{"pane_id": pane, "rect": {"x": 0, "y": 0, "width": 80, "height": 24}}],
                "splits": [],
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "agents": agents,
        "panes": pane_rows,
        "tabs": tabs,
        "layouts": layouts,
    })
}

/// The hook in `pane` reported to the core for `agent` (the engine's agent name)
/// and its `session`, with `counts` when it counts subagents.
pub(super) fn hook_reported(
    runtime: &mut Runtime,
    pane: &str,
    agent: &str,
    session: &str,
    counts: Option<(u32, u32)>,
) {
    let report = hide_node_link::panes::HookStatusReport {
        runtime: hide_agent_adapter::adapter(agent)
            .expect("a known agent")
            .id
            .to_owned(),
        version: hide_agent_hooks::HOOK_VERSION,
        session: Some(session.to_owned()),
        turn: None,
        counts: counts.map(|(working, done)| hide_node_link::panes::HookCounts { working, done }),
        subagents: None,
        session_start: false,
        waiting: None,
        account: None,
        refused: None,
        asked: None,
        background: None,
        tells_cover: None,
    };
    runtime
        .ingest_hook_status(crate::node::TEST_NODE, pane, &report)
        .expect("the report is recorded");
}

pub(super) fn diagnosis(claude: HookStatus, codex: HookStatus) -> hide_agent_hooks::Diagnosis {
    let row = |runtime: AgentRuntime, status| hide_agent_hooks::diagnosis::RuntimeDiagnosis {
        runtime,
        label: runtime.label().to_owned(),
        path: "/fixture/hooks".to_owned(),
        status,
        current_version: hide_agent_hooks::HOOK_VERSION,
        memory_compatibility: hide_agent_hooks::MemoryCompatibility::Supported {
            version: "999.0.0".to_owned(),
        },
    };
    hide_agent_hooks::Diagnosis {
        runtimes: vec![
            row(AgentRuntime::ClaudeCode, claude),
            row(AgentRuntime::Codex, codex),
        ],
        last_report_failure: None,
        versions: Default::default(),
        records_error: None,
    }
}

pub(super) fn installed() -> HookStatus {
    HookStatus::Installed {
        version: hide_agent_hooks::HOOK_VERSION,
    }
}

/// This Mac's kit as the first check reported it: every adapter's row, on.
pub(super) fn kit_rows(runtime: &mut Runtime, codex_daemon_on: Option<bool>) {
    let mut kit = runtime.kit_state(crate::node::TEST_NODE);
    kit.codex_daemon = Some(true);
    kit.codex_daemon_on = codex_daemon_on;
    kit.agents = hide_kit::agents::ADAPTERS
        .iter()
        .map(|adapter| {
            let piece = crate::model::KitPieceSnapshot {
                state: hide_kit::ComponentState::Installed,
                why: None,
                location: None,
                settings: None,
                repairs: false,
            };
            crate::model::KitAgentSnapshot {
                id: adapter.id.to_owned(),
                label: adapter.label.to_owned(),
                availability: hide_kit::Availability::Available,
                enabled: true,
                chosen: false,
                skill: piece,
                hook: None,
                partial: adapter.partial(),
                features: Vec::new(),
                sessions: None,
                update: None,
                doc_url: String::new(),
            }
        })
        .collect();
    runtime.set_kit_state(crate::node::TEST_NODE, kit);
}

pub(super) fn sessions_of(runtime: &Runtime, agent: &str) -> Option<u32> {
    runtime.snapshot.navigator.devices[0]
        .kit
        .agents
        .iter()
        .find(|row| row.id == agent)
        .unwrap_or_else(|| panic!("no kit row for {agent}"))
        .sessions
}

pub(super) fn connection_of(runtime: &Runtime, pane_id: &str) -> Option<PaneConnectionSnapshot> {
    runtime
        .snapshot
        .navigator
        .workspaces
        .iter()
        .flat_map(|workspace| workspace.checkouts.iter())
        .flat_map(|checkout| checkout.tabs.iter())
        .flat_map(|tab| tab.panes.iter())
        .find(|pane| pane.id == pane_id)
        .and_then(|pane| pane.children.as_ref())
        .and_then(|children| children.connection.clone())
}

pub(super) fn feed(runtime: &mut Runtime, panes: &[(&str, &str, bool)]) {
    for (pane, agent, hooked) in panes {
        if *hooked {
            hook_reported(runtime, pane, agent, &format!("session-{pane}"), None);
        }
    }
    runtime.ingest_session(Ok(
        crate::sidebar::owned_label_fixture(session(panes)).expect("session payload")
    ));
}

#[test]
fn the_counts_follow_the_sessions_open_now_and_never_accumulate() {
    let mut runtime = runtime();
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));

    feed(
        &mut runtime,
        &[
            ("w1:p1", "claude", true),
            ("w1:p2", "claude", false),
            ("w1:p3", "claude", false),
        ],
    );
    assert_eq!(
        sessions_of(&runtime, "claude-code"),
        Some(3),
        "every running session counts, heard or not"
    );

    // Two sessions close: the count shrinks with them (D-23).
    feed(
        &mut runtime,
        &[("w1:p1", "claude", true), ("w1:p2", "claude", false)],
    );
    assert_eq!(sessions_of(&runtime, "claude-code"), Some(2));
    feed(&mut runtime, &[("w1:p1", "claude", true)]);
    assert_eq!(sessions_of(&runtime, "claude-code"), Some(1));
    feed(&mut runtime, &[("w1:p4", "claude", true)]);
    assert_eq!(
        sessions_of(&runtime, "claude-code"),
        Some(1),
        "a different open session replaces the closed one"
    );
}

#[test]
fn a_retired_cursor_session_does_not_create_a_supported_agent_or_hook_connection() {
    let mut runtime = runtime();
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    feed(
        &mut runtime,
        &[("w1:p1", "cursor", false), ("w1:p2", "claude", true)],
    );

    assert!(
        runtime.snapshot.navigator.devices[0]
            .kit
            .agents
            .iter()
            .all(|agent| agent.id != "cursor")
    );
    assert_eq!(connection_of(&runtime, "w1:p1"), None);
    // An on agent with no session is "Ready": a count of zero, not an absent one.
    assert_eq!(sessions_of(&runtime, "codex"), Some(0));
}

#[test]
fn an_agent_without_a_native_session_waits_without_a_connection_warning() {
    for kind in ["codex", "claude"] {
        let mut runtime = runtime();
        runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
        kit_rows(&mut runtime, Some(true));
        let mut starting = session(&[("w1:p1", kind, false)]);
        starting["agents"][0]["agent_session"] = serde_json::Value::Null;
        runtime.ingest_session(Ok(
            crate::sidebar::owned_label_fixture(starting).expect("starting agent")
        ));
        assert_eq!(
            connection_of(&runtime, "w1:p1"),
            None,
            "detecting {kind}'s process before its session is not a failed integration"
        );

        feed(&mut runtime, &[("w1:p1", kind, false)]);
        assert!(connection_of(&runtime, "w1:p1").is_some());
        feed(&mut runtime, &[("w1:p1", kind, true)]);
        assert_eq!(
            connection_of(&runtime, "w1:p1").map(|connection| connection.connected),
            Some(true)
        );
    }
}

#[test]
fn a_codex_pane_on_the_shared_server_says_so_and_one_started_earlier_says_that() {
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    kit_rows(&mut runtime, Some(true));
    feed(&mut runtime, &[("w1:p1", "codex", false)]);
    assert_eq!(
        connection_of(&runtime, "w1:p1"),
        Some(PaneConnectionSnapshot {
            connected: false,
            can_reopen: true,
            reason: Some(PaneConnectionReason::CodexSharedServer),
            reopen: None,
            update: None,
        })
    );

    // The same pane with the shared server off is a session that started
    // before Hide's hook.
    kit_rows(&mut runtime, Some(false));
    feed(&mut runtime, &[("w1:p1", "codex", false)]);
    assert_eq!(
        connection_of(&runtime, "w1:p1").and_then(|connection| connection.reason),
        Some(PaneConnectionReason::StartedBeforeHide)
    );
}

#[test]
fn a_missing_hook_asks_for_setup_and_a_switched_off_agent_claims_nothing() {
    let mut runtime = runtime();
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(HookStatus::NotInstalled, installed()));
    feed(&mut runtime, &[("w1:p1", "claude", false)]);
    assert_eq!(
        connection_of(&runtime, "w1:p1").and_then(|connection| connection.reason),
        Some(PaneConnectionReason::SetupNeeded),
        "the fix is the agent's row in Settings, not Reopen"
    );

    runtime.ingest_hook_diagnosis(diagnosis(HookStatus::Off, installed()));
    feed(&mut runtime, &[("w1:p1", "claude", false)]);
    assert_eq!(
        connection_of(&runtime, "w1:p1"),
        None,
        "B16: off has no state"
    );
}

fn with_live(runtime: &mut Runtime) {
    // A worker started here finds no engine and no runtime to answer, so
    // each answer below is fed in the way a worker would.
    runtime.live = Some(FakeEngine::absent().live());
}

fn reopen(runtime: &mut Runtime, pane_id: &str) -> bool {
    runtime.dispatch_json(
        &serde_json::to_vec(&serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "kind": "pane_reopen",
            "payload": {"pane_id": pane_id}
        }))
        .unwrap(),
    )
}

fn reopen_of(runtime: &Runtime, pane_id: &str) -> Option<PaneReopenSnapshot> {
    connection_of(runtime, pane_id).and_then(|connection| connection.reopen)
}

/// B29: Reopen is pending while it runs, a second press is the same intent,
/// a refusal leaves the pane as it was with a code, and a start that landed
/// publishes nothing more once the session's own hook connects.
#[test]
fn reopen_runs_once_per_pane_and_a_refusal_leaves_the_pane_as_it_was() {
    let mut runtime = runtime();
    with_live(&mut runtime);
    kit_rows(&mut runtime, Some(true));
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    feed(&mut runtime, &[("w1:p1", "codex", false)]);
    assert_eq!(reopen_of(&runtime, "w1:p1"), None);

    assert!(reopen(&mut runtime, "w1:p1"));
    assert_eq!(
        reopen_of(&runtime, "w1:p1"),
        Some(PaneReopenSnapshot::Pending)
    );
    assert!(
        !reopen(&mut runtime, "w1:p1"),
        "a second press while one runs starts nothing"
    );

    assert!(runtime.ingest_pane_reopen(
        "w1:p1",
        Err(ReopenFailure {
            code: PaneReopenFailure::EndRefused,
            detail: "the agent did not hand the terminal back".into(),
            end: Some(Err(EndError::Failed("refused".into()))),
        }),
    ));
    assert_eq!(
        reopen_of(&runtime, "w1:p1"),
        Some(PaneReopenSnapshot::Failed {
            reason: PaneReopenFailure::EndRefused
        })
    );
    assert_eq!(
        connection_of(&runtime, "w1:p1").map(|connection| connection.connected),
        Some(false),
        "the pane stays as it was"
    );

    // Pressing again after a refusal is a new attempt; a start that landed
    // ends the attempt, and the pane's own hook ends the chip.
    assert!(reopen(&mut runtime, "w1:p1"));
    assert_eq!(
        reopen_of(&runtime, "w1:p1"),
        Some(PaneReopenSnapshot::Pending)
    );
    assert!(runtime.ingest_pane_reopen("w1:p1", Ok(())));
    assert_eq!(reopen_of(&runtime, "w1:p1"), None);
    feed(&mut runtime, &[("w1:p1", "codex", true)]);
    assert_eq!(
        connection_of(&runtime, "w1:p1"),
        Some(PaneConnectionSnapshot {
            connected: true,
            can_reopen: false,
            reason: None,
            reopen: None,
            update: None,
        })
    );
    assert!(
        !reopen(&mut runtime, "w1:p1"),
        "connected: nothing to reopen"
    );
    assert_eq!(runtime.pane_reopens.len(), 0, "no entry outlives its need");
}

/// with-hide/hide-private#646: a reopen's worker ends and starts its pane's
/// agent through the sleep's own input, which a sleeping pane takes, so the
/// pane does not go to sleep while one runs, and does once it is done.
#[test]
fn a_pane_whose_reopen_runs_goes_to_sleep_only_once_it_is_done() {
    let mut runtime = runtime();
    with_live(&mut runtime);
    kit_rows(&mut runtime, Some(true));
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    feed(&mut runtime, &[("w1:p1", "codex", false)]);
    let asleep = |runtime: &Runtime| {
        runtime
            .snapshot
            .ui_state
            .agent_sleep
            .records
            .contains_key("w1:p1")
    };
    assert!(reopen(&mut runtime, "w1:p1"));
    runtime.request_agent_sleep("w1:p1");
    assert!(!asleep(&runtime), "a reopen runs in the pane");
    assert!(runtime.ingest_pane_reopen("w1:p1", Ok(())));
    runtime.request_agent_sleep("w1:p1");
    assert!(asleep(&runtime), "the reopen is done");
}

/// An agent that was ended and could not be started again keeps its row,
/// asleep, and since the row does not say why, the failure is published once
/// as the snapshot's error; a refusal that left the agent in place is not.
#[test]
fn a_reopen_that_ended_the_agent_and_could_not_start_it_is_still_published() {
    let mut runtime = runtime();
    with_live(&mut runtime);
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    feed(&mut runtime, &[("w1:p1", "claude", false)]);
    assert!(reopen(&mut runtime, "w1:p1"));
    runtime
        .note_reopen("w1:p1")
        .expect("its row is put down before the end");

    // The engine ended the agent, and lists none in the pane.
    let mut ended = session(&[("w1:p1", "claude", false)]);
    ended["agents"] = serde_json::json!([]);
    runtime.ingest_session(Ok(
        crate::sidebar::owned_label_fixture(ended).expect("session payload")
    ));
    assert!(runtime.ingest_pane_reopen(
        "w1:p1",
        Err(ReopenFailure {
            code: PaneReopenFailure::StartRefused,
            detail: "agent_name_taken: name is used".into(),
            end: Some(Ok(1)),
        }),
    ));

    let slept = |runtime: &Runtime| {
        let agents = &runtime.snapshot.navigator.agents;
        let row = agents.iter().find(|agent| agent.pane_id == "w1:p1")?;
        row.sleep.as_ref().map(|sleep| sleep.state)
    };
    assert_eq!(slept(&runtime), Some(crate::model::SleepState::Sleeping));
    let error = runtime
        .snapshot
        .status
        .last_error
        .as_ref()
        .expect("the failure stays published");
    assert_eq!(error.kind, "pane_reopen.not_restarted");
    assert!(
        !error.message.contains("agent_name_taken"),
        "Herdr's words stay in the log: {}",
        error.message
    );

    // Pressing Reopen on a pane that kept its agent and was refused before
    // anything was ended publishes the pane's chip, not this.
    let mut runtime = self::runtime();
    with_live(&mut runtime);
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    feed(&mut runtime, &[("w1:p1", "claude", false)]);
    assert!(reopen(&mut runtime, "w1:p1"));
    assert!(runtime.ingest_pane_reopen(
        "w1:p1",
        Err(ReopenFailure {
            code: PaneReopenFailure::EndRefused,
            detail: "refused".into(),
            end: Some(Err(EndError::Failed("refused".into()))),
        }),
    ));
    assert!(runtime.snapshot.status.last_error.is_none());
}

/// A refusal known under the lock is published at once and starts no worker;
/// each one is a code, never the engine's words.
#[test]
fn reopen_refuses_what_it_cannot_do_with_a_code_and_never_for_a_missing_hook() {
    let mut runtime = runtime();
    with_live(&mut runtime);
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));

    // An agent working now is not ended.
    let mut working = session(&[("w1:p1", "claude", false)]);
    working["agents"][0]["agent_status"] = "working".into();
    runtime.ingest_session(Ok(
        crate::sidebar::owned_label_fixture(working).expect("session payload")
    ));
    assert!(reopen(&mut runtime, "w1:p1"));
    assert_eq!(
        reopen_of(&runtime, "w1:p1"),
        Some(PaneReopenSnapshot::Failed {
            reason: PaneReopenFailure::AgentBusy
        })
    );

    // A Codex whose capability was never read does not know whether to leave
    // the shared server, so when no kit worker can refresh it it starts nothing.
    let mut kit = runtime.kit_state(crate::node::TEST_NODE);
    kit.codex_daemon = None;
    runtime.set_kit_state(crate::node::TEST_NODE, kit);
    feed(&mut runtime, &[("w1:p2", "codex", false)]);
    assert!(reopen(&mut runtime, "w1:p2"));
    assert_eq!(
        reopen_of(&runtime, "w1:p2"),
        Some(PaneReopenSnapshot::Failed {
            reason: PaneReopenFailure::CodexUnread
        })
    );
    // When the machine's kit worker is running, reopen hands off to the worker
    // so it can refresh the capability through the kit before judging CodexUnread.
    runtime.set_local_kit_running(true);
    assert!(reopen(&mut runtime, "w1:p2"));
    assert_eq!(
        reopen_of(&runtime, "w1:p2"),
        Some(PaneReopenSnapshot::Pending)
    );
    runtime.pane_reopens.remove("w1:p2");
    runtime.set_local_kit_running(false);

    // Before the engine reports a native session there is no warning or recovery
    // control; even a stale request must not start a reopen.
    let mut anonymous = session(&[("w1:p3", "claude", false)]);
    anonymous["agents"][0]
        .as_object_mut()
        .unwrap()
        .remove("agent_session");
    runtime.ingest_session(Ok(
        crate::sidebar::owned_label_fixture(anonymous).expect("session payload")
    ));
    assert!(!reopen(&mut runtime, "w1:p3"));
    assert_eq!(connection_of(&runtime, "w1:p3"), None);
    assert!(runtime.pane_reopens.is_empty());

    // A hook that is missing is Settings' to fix; Reopen would change nothing.
    runtime.ingest_hook_diagnosis(diagnosis(
        HookStatus::NotInstalled,
        HookStatus::NotInstalled,
    ));
    feed(&mut runtime, &[("w1:p4", "claude", false)]);
    assert_eq!(
        connection_of(&runtime, "w1:p4"),
        Some(PaneConnectionSnapshot {
            connected: false,
            can_reopen: false,
            reason: Some(PaneConnectionReason::SetupNeeded),
            reopen: None,
            update: None,
        })
    );
    reopen(&mut runtime, "w1:p4");
    assert_eq!(reopen_of(&runtime, "w1:p4"), None);
    assert!(runtime.pane_reopens.is_empty());
}

fn disable(runtime: &mut Runtime, device: &str) -> bool {
    runtime.dispatch_json(
        &serde_json::to_vec(&serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "kind": "codex_daemon_disable",
            "payload": {"device_id": device}
        }))
        .unwrap(),
    )
}

fn off_of(runtime: &Runtime) -> Option<crate::model::CodexDaemonOffSnapshot> {
    runtime.snapshot.navigator.devices[0].kit.codex_daemon_off
}

fn report_with(on: bool, off: Option<hide_kit::CodexDaemonOff>) -> hide_kit::KitReport {
    hide_kit::KitReport {
        codex_daemon: Some(true),
        codex_daemon_on: Some(on),
        codex_daemon_running: None,
        codex_daemon_unreadable: None,
        codex_capability_unread: None,
        codex_daemon_off: off,
        ..hide_kit::KitReport::default()
    }
}

/// B27: the link on a Codex pane's popover turns the shared server off on
/// this Mac through the kit worker. It is pending until the pass that
/// carried it answers, nothing is queued twice, a failure is a code and
/// leaves the setting, and a success re-judges the panes at once.
#[test]
fn the_shared_server_off_request_is_one_queued_pass_and_its_answer_is_a_code() {
    use crate::model::CodexDaemonOffSnapshot as Off;
    let mut runtime = runtime();
    kit_rows(&mut runtime, Some(true));
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    feed(&mut runtime, &[("w1:p1", "codex", false)]);
    assert_eq!(
        connection_of(&runtime, "w1:p1").and_then(|connection| connection.reason),
        Some(PaneConnectionReason::CodexSharedServer)
    );

    assert!(disable(&mut runtime, crate::node::TEST_NODE));
    assert_eq!(off_of(&runtime), Some(Off::Pending));
    assert_eq!(
        runtime.local_kit_pending,
        Some(hide_kit::Scope::codex_daemon_off())
    );
    assert!(
        !disable(&mut runtime, crate::node::TEST_NODE),
        "the same intent runs once"
    );

    // A read that lands first says nothing about the request.
    runtime.ingest_kit_report(crate::node::TEST_NODE, &report_with(true, None));
    assert_eq!(off_of(&runtime), Some(Off::Pending));

    runtime.ingest_kit_report(
        crate::node::TEST_NODE,
        &report_with(
            true,
            Some(hide_kit::CodexDaemonOff::Failed {
                reason: hide_kit::CodexDaemonOffFailure::TimedOut,
                detail: "codex features disable did not answer".to_owned(),
            }),
        ),
    );
    assert_eq!(
        off_of(&runtime),
        Some(Off::Failed {
            reason: hide_kit::CodexDaemonOffFailure::TimedOut
        })
    );
    assert_eq!(
        connection_of(&runtime, "w1:p1").and_then(|connection| connection.reason),
        Some(PaneConnectionReason::CodexSharedServer),
        "a failure leaves the pane as it was"
    );

    // Trying again is a new attempt; a success turns the pane's reason into
    // the one a session started before the hook has.
    assert!(disable(&mut runtime, crate::node::TEST_NODE));
    assert_eq!(off_of(&runtime), Some(Off::Pending));
    runtime.ingest_kit_report(
        crate::node::TEST_NODE,
        &report_with(
            false,
            Some(hide_kit::CodexDaemonOff::Done { no_daemon: None }),
        ),
    );
    assert_eq!(off_of(&runtime), Some(Off::Done));
    assert_eq!(
        connection_of(&runtime, "w1:p1").and_then(|connection| connection.reason),
        Some(PaneConnectionReason::StartedBeforeHide)
    );
    assert!(
        !disable(&mut runtime, crate::node::TEST_NODE),
        "already off: nothing to turn off"
    );
}

/// PRD codex-daemon-apply D-07, B7, B9: with autostart already off, a daemon
/// that still answers keeps a Codex pane on the shared server and keeps the
/// turn-off on offer; a stop that did not take effect is its own code and
/// can be asked again; once no daemon answers the pane reads as a session
/// started before the hook.
#[test]
fn a_daemon_still_answering_with_autostart_off_keeps_the_shared_server_and_its_turn_off() {
    use crate::model::CodexDaemonOffSnapshot as Off;
    let local = crate::node::TEST_NODE;
    let read = |running: Option<bool>, off: Option<hide_kit::CodexDaemonOff>| hide_kit::KitReport {
        codex_daemon_running: running,
        ..report_with(false, off)
    };
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    kit_rows(&mut runtime, Some(false));
    feed(&mut runtime, &[("w1:p1", "codex", false)]);
    let reason = |runtime: &Runtime| {
        connection_of(runtime, "w1:p1").and_then(|connection| connection.reason)
    };
    assert_eq!(
        reason(&runtime),
        Some(PaneConnectionReason::StartedBeforeHide)
    );
    assert!(
        !disable(&mut runtime, crate::node::TEST_NODE),
        "nothing answers: nothing to turn off"
    );

    runtime.ingest_kit_report(local, &read(Some(true), None));
    assert_eq!(
        reason(&runtime),
        Some(PaneConnectionReason::CodexSharedServer)
    );
    assert!(disable(&mut runtime, crate::node::TEST_NODE));
    assert_eq!(off_of(&runtime), Some(Off::Pending));

    runtime.ingest_kit_report(
        local,
        &read(
            Some(true),
            Some(hide_kit::CodexDaemonOff::Failed {
                reason: hide_kit::CodexDaemonOffFailure::StopFailed,
                detail: "the shared Codex daemon still answers".to_owned(),
            }),
        ),
    );
    assert_eq!(
        off_of(&runtime),
        Some(Off::Failed {
            reason: hide_kit::CodexDaemonOffFailure::StopFailed
        })
    );
    assert_eq!(
        reason(&runtime),
        Some(PaneConnectionReason::CodexSharedServer)
    );
    assert!(
        disable(&mut runtime, crate::node::TEST_NODE),
        "a failed stop can be asked again"
    );

    runtime.ingest_kit_report(
        local,
        &read(
            Some(false),
            Some(hide_kit::CodexDaemonOff::Done { no_daemon: None }),
        ),
    );
    assert_eq!(off_of(&runtime), Some(Off::Done));
    assert_eq!(
        reason(&runtime),
        Some(PaneConnectionReason::StartedBeforeHide)
    );
    assert!(!disable(&mut runtime, crate::node::TEST_NODE));
}

/// B7: a stop that failed because the daemon's answer could not be read
/// leaves nothing known about the daemon; the retry stays on offer until a
/// read says no daemon answers.
#[test]
fn a_stop_that_failed_on_an_unreadable_answer_keeps_the_retry_until_no_daemon_answers() {
    let local = crate::node::TEST_NODE;
    let read = |running: Option<bool>, off: Option<hide_kit::CodexDaemonOff>| hide_kit::KitReport {
        codex_daemon_running: running,
        ..report_with(false, off)
    };
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    kit_rows(&mut runtime, Some(false));
    feed(&mut runtime, &[("w1:p1", "codex", false)]);
    let reason = |runtime: &Runtime| {
        connection_of(runtime, "w1:p1").and_then(|connection| connection.reason)
    };
    runtime.ingest_kit_report(local, &read(Some(true), None));
    assert!(disable(&mut runtime, crate::node::TEST_NODE));

    runtime.ingest_kit_report(
        local,
        &read(
            None,
            Some(hide_kit::CodexDaemonOff::Failed {
                reason: hide_kit::CodexDaemonOffFailure::StopFailed,
                detail: "codex app-server daemon version printed an answer Hide cannot read"
                    .to_owned(),
            }),
        ),
    );
    assert_eq!(
        reason(&runtime),
        Some(PaneConnectionReason::CodexSharedServer)
    );
    runtime.ingest_kit_report(local, &read(None, None));
    assert_eq!(
        reason(&runtime),
        Some(PaneConnectionReason::CodexSharedServer),
        "a later read that still cannot tell keeps the retry"
    );
    assert!(
        disable(&mut runtime, crate::node::TEST_NODE),
        "the retry is accepted"
    );

    runtime.ingest_kit_report(local, &read(Some(false), None));
    assert_eq!(
        reason(&runtime),
        Some(PaneConnectionReason::StartedBeforeHide)
    );
}

/// An answer about the daemon the kit could not read reads as no answer and
/// goes to the log once, not on every read (B13).
#[test]
fn an_unreadable_daemon_answer_is_no_answer_and_is_logged_once() {
    let local = crate::node::TEST_NODE;
    let mut runtime = runtime();
    let unreadable = hide_kit::KitReport {
        codex_daemon_unreadable: Some("codex answered `daemon: ok?`".to_owned()),
        ..report_with(false, None)
    };
    let ((), records) = crate::diagnostics::capture(|| {
        for _ in 0..3 {
            runtime.ingest_kit_report(local, &unreadable);
        }
    });
    let logged: Vec<_> = records
        .iter()
        .filter(|record| record["kind"] == "codex_daemon.unreadable")
        .collect();
    assert_eq!(logged.len(), 1, "{records:?}");
    assert_eq!(logged[0]["device_id"], local);
    assert!(!runtime.kit_state(local).shares_codex_server());
}

/// A Codex the kit could not read goes to the log once per cause, with the
/// machine it was on and the cause and exit code alone (engineering rule 9).
#[test]
fn an_unread_codex_is_logged_once_with_its_machine_cause_and_exit_code() {
    let local = crate::node::TEST_NODE;
    let mut runtime = runtime();
    let unread = hide_kit::KitReport {
        codex_daemon: None,
        codex_capability_unread: Some(hide_kit::CodexReadFailure::Exited { code: 134 }),
        ..report_with(false, None)
    };
    let ((), records) = crate::diagnostics::capture(|| {
        for _ in 0..3 {
            runtime.ingest_kit_report(local, &unread);
        }
    });
    let logged: Vec<_> = records
        .iter()
        .filter(|record| record["kind"] == "codex_capability_unread")
        .collect();
    assert_eq!(logged.len(), 1, "{records:?}");
    assert_eq!(logged[0]["device_id"], local);
    assert_eq!(logged[0]["agent"], "codex");
    assert_eq!(
        logged[0]["failure"],
        serde_json::json!({"cause": "exited", "code": 134})
    );
}

#[test]
fn a_machine_with_no_kit_or_no_such_device_refuses_the_request_with_an_error() {
    let mut runtime = runtime();
    runtime.set_local_kit_unavailable(
        crate::model::KitUnavailable::Standalone,
        "standalone daemon",
    );
    assert!(disable(&mut runtime, crate::node::TEST_NODE));
    assert_eq!(
        runtime
            .snapshot()
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("kit.unavailable")
    );
    assert!(disable(&mut runtime, "nowhere"));
    assert_eq!(
        runtime
            .snapshot()
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("kit.unknown_machine")
    );
}

/// B29 end to end through the runtime and its worker: the agent's process
/// ends, the engine still holds its name for two answers, and the reopen settles
/// as done, with nothing left published and the calls in the order that
/// never mutates before the engine has confirmed.
#[test]
fn a_reopen_through_the_worker_waits_for_the_engine_to_release_the_name() {
    use hide_platform::process;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const SESSION_ID: &str = "11111111-1111-4111-8111-111111111111";
    let mut child = process::OwnedChild::spawn(std::process::Command::new("/bin/sleep").arg("60"))
        .expect("sleep starts");
    let pid = child.id();
    let exited = Arc::new(AtomicBool::new(false));
    let gone_flag = Arc::clone(&exited);
    let starts = Arc::new(AtomicUsize::new(0));
    let attempts = Arc::clone(&starts);
    let engine_session = FakeEngine::start(move |method, params| {
        let info = |shell: u32, foreground: u32| {
            reply(fake::processes(&json!({
                "shell_pid": shell, "foreground_process_group_id": foreground,
                "foreground_processes": [{"pid": shell, "name": "zsh"}]
            })))
        };
        match method {
            "agent_state" => reply(crate::engine::fake::agent_state(&reopened_agent())),
            "delivery_agent" => reply(fake::delivery_agent(&reopened_agent())),
            "pane_processes" => {
                let shell = std::process::id();
                let gone = !process::is_alive(pid) || gone_flag.load(Ordering::SeqCst);
                info(shell, if gone { shell } else { pid })
            }
            // The agent quits on its own key, so the node never ends it.
            "read_screen" => reply(crate::engine::PaneText {
                text: "\u{203a} \n".to_owned(),
                truncated: false,
            }),
            "send_keys" => {
                let _ = process::terminate(pid);
                reply(())
            }
            "start_agent" => {
                assert_eq!(
                    params["args"],
                    json!(
                        [
                            &["--resume", SESSION_ID][..],
                            &crate::agent_permission::CLAUDE_FULL_ACCESS
                        ]
                        .concat()
                    )
                );
                if attempts.fetch_add(1, Ordering::SeqCst) < 2 {
                    refused("agent_name_taken", "agent name agent-w1:p2 is already used")
                } else {
                    reopened_start()
                }
            }
            "renew_holder" => reply(hide_node_link::holders::HolderRenewal::Current),
            other => panic!("unexpected {other}"),
        }
    });
    let reaper = std::thread::spawn(move || {
        let _ = child.wait();
        exited.store(true, Ordering::SeqCst);
    });

    let mut runtime = runtime();
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let mut payload = session(&[("w1:p1", "claude", true), ("w1:p2", "claude", false)]);
    payload["agents"][1]["agent_session"]["value"] = json!(SESSION_ID);
    runtime.ingest_session(Ok(
        crate::sidebar::owned_label_fixture(payload).expect("native session fixture")
    ));
    // The reopen starts in the pane's own folder, which must exist.
    for pane in runtime
        .snapshot
        .navigator
        .workspaces
        .iter_mut()
        .flat_map(|workspace| workspace.checkouts.iter_mut())
        .flat_map(|checkout| checkout.tabs.iter_mut())
        .flat_map(|tab| tab.panes.iter_mut())
    {
        pane.cwd = std::env::temp_dir().to_string_lossy().into_owned();
    }
    let shared = Arc::new(Mutex::new(runtime));
    {
        let mut runtime = shared.lock().unwrap();
        runtime.live = Some(crate::live::LiveContext {
            socket_path: engine_session.scope(),
            runtime: Arc::downgrade(&shared),
            notifier: crate::handle::ChangeNotifier::noop(),
            engine: engine_session.engine(),
            node: Arc::new(hide_node::Local::of_process()),
        });
        assert!(reopen(&mut runtime, "w1:p2"));
        assert_eq!(
            reopen_of(&runtime, "w1:p2"),
            Some(PaneReopenSnapshot::Pending)
        );
    }
    wait(&shared, "the reopen to settle", |runtime| {
        runtime.pane_reopens.is_empty() || {
            matches!(
                reopen_of(runtime, "w1:p2"),
                Some(PaneReopenSnapshot::Failed { .. })
            )
        }
    });
    reaper.join().expect("reaped");
    assert_eq!(
        reopen_of(&shared.lock().unwrap(), "w1:p2"),
        None,
        "the name was released, so the session started and nothing is left to say"
    );
    assert_eq!(starts.load(Ordering::SeqCst), 3);
    let methods = engine_session.methods();
    assert_eq!(
        methods[0], "agent_state",
        "the agent is read before it is touched"
    );
    let first_start = methods.iter().position(|m| *m == "start_agent").unwrap();
    assert!(methods[..first_start].iter().all(|m| *m != "start_agent"));
}

/// Two Claude panes, the second with a conversation a reopen resumes.
fn resumable() -> serde_json::Value {
    let mut payload = session(&[("w1:p1", "claude", true), ("w1:p2", "claude", false)]);
    payload["agents"][1]["agent_session"]["value"] = "11111111-1111-4111-8111-111111111111".into();
    payload
}

/// [`resumable`] with neither pane heard, ready to be reopened on `engine`
/// with its state saved on the save thread, as a running daemon does.
fn unheard_on(engine: &Fake) -> SharedRuntime {
    let mut runtime = runtime();
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    runtime.ingest_session(Ok(
        crate::sidebar::owned_label_fixture(resumable()).expect("session payload")
    ));
    for pane in runtime
        .snapshot
        .navigator
        .workspaces
        .iter_mut()
        .flat_map(|workspace| workspace.checkouts.iter_mut())
        .flat_map(|checkout| checkout.tabs.iter_mut())
        .flat_map(|tab| tab.panes.iter_mut())
    {
        pane.cwd = std::env::temp_dir().to_string_lossy().into_owned();
    }
    let shared = SharedRuntime::new(runtime);
    {
        let mut guard = shared.lock().unwrap();
        let mut live = engine.live();
        live.runtime = shared.weak();
        guard.live = Some(live);
        guard.install_worker_context(shared.weak(), crate::handle::ChangeNotifier::noop());
    }
    shared
}

/// The daemon dies at any moment of a reopen, from the key that ends the
/// agent to the start of the new one: what the disk held then draws the
/// agent's row, whether or not the engine still lists it.
#[test]
fn a_daemon_that_dies_at_any_moment_of_a_reopen_starts_again_with_the_row() {
    let read = Arc::new(Mutex::new(None::<PathBuf>));
    let state = Arc::clone(&read);
    let (tell, moments) = std::sync::mpsc::channel();
    let mut ended = false;
    let fake = FakeEngine::start(move |method, _| {
        let disk = state
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|path| std::fs::read(path).ok());
        tell.send((method, disk)).unwrap();
        match method {
            "agent_state" => reply(fake::agent_state(&reopened_agent())),
            "delivery_agent" => reply(fake::delivery_agent(&reopened_agent())),
            "pane_processes" => reply(fake::processes(&serde_json::json!({
                "shell_pid": 42, "foreground_process_group_id": if ended { 42 } else { 4242 },
                "foreground_processes": [{"pid": 42, "name": "zsh"}]
            }))),
            "read_screen" => reply(crate::engine::PaneText {
                text: String::new(),
                truncated: false,
            }),
            "send_keys" => {
                ended = true;
                reply(())
            }
            "start_agent" => reopened_start(),
            "renew_holder" => reply(hide_node_link::holders::HolderRenewal::Current),
            other => panic!("unexpected {other}"),
        }
    });
    let shared = unheard_on(&fake);
    *read.lock().unwrap() = Some(shared.lock().unwrap().state_path.clone());
    assert!(reopen(&mut shared.lock().unwrap(), "w1:p2"));
    wait(&shared, "the reopen to settle", |runtime| {
        !matches!(
            runtime.pane_reopens.get("w1:p2"),
            Some(PaneReopenSnapshot::Pending)
        )
    });
    {
        let guard = shared.lock().unwrap();
        assert_eq!(guard.pane_reopens.get("w1:p2"), None, "it was reopened");
        assert!(guard.snapshot.ui_state.agent_sleep.records.is_empty());
        assert!(guard.input_gate().admit("w1:p2").is_ok(), "it takes input");
    }

    let moments = moments
        .try_iter()
        .skip_while(|(method, _)| *method != "send_keys")
        .collect::<Vec<_>>();
    assert!(moments.iter().any(|(method, _)| *method == "start_agent"));
    for (moment, disk) in moments {
        for listed in [false, true] {
            let place = tempfile::tempdir().unwrap();
            let state = place.path().join("core-state.json");
            if let Some(disk) = &disk {
                std::fs::write(&state, disk).unwrap();
            }
            let mut payload = resumable();
            if !listed {
                payload["agents"].as_array_mut().unwrap().truncate(1);
            }
            let mut restarted = super::agent_sleep::restarted_on(&state);
            restarted.begin_read_connection(None);
            restarted.ingest_session(Ok(
                crate::sidebar::owned_label_fixture(payload).expect("session payload")
            ));
            assert!(
                restarted
                    .snapshot
                    .navigator
                    .agents
                    .iter()
                    .any(|agent| agent.pane_id == "w1:p2"),
                "no row after a daemon that died at {moment}, the engine listing it: {listed}"
            );
        }
    }
}

/// A reopen the disk refuses to note ends nothing: the agent runs on, its
/// pane takes input and says the reopen failed.
#[test]
fn a_reopen_that_cannot_be_noted_leaves_the_agent_running() {
    let fake = FakeEngine::absent();
    let shared = unheard_on(&fake);
    // A file stands where the state's folder has to be.
    let place = tempfile::tempdir().unwrap();
    let blocked = place.path().join("not-a-folder");
    std::fs::write(&blocked, b"").unwrap();
    {
        let mut guard = shared.lock().unwrap();
        guard.state_path = blocked.join("core-state.json");
        assert!(reopen(&mut guard, "w1:p2"));
    }
    wait(&shared, "the reopen to settle", |runtime| {
        reopen_of(runtime, "w1:p2")
            == Some(PaneReopenSnapshot::Failed {
                reason: PaneReopenFailure::EndRefused,
            })
    });
    assert!(
        !fake.methods().contains(&"agent_state"),
        "the end's first step reads the agent"
    );
    let guard = shared.lock().unwrap();
    assert!(guard.snapshot.ui_state.agent_sleep.records.is_empty());
    assert!(guard.input_gate().admit("w1:p2").is_ok(), "it takes input");
}

/// The pane's agent as the reopen reads it before touching it.
fn reopened_agent() -> serde_json::Value {
    serde_json::json!({"pane_id": "w1:p2", "agent": "claude", "agent_status": "idle",
        "state_change_seq": 2, "interactive_ready": true})
}

fn reopened_start() -> Reply {
    reply(crate::engine::StartedAgent {
        pane_id: "w1:p2".into(),
        terminal_id: Some("term_1".into()),
    })
}

/// A reopen in the pane resumes the conversation with the model and effort
/// Hide started the agent with, which a bare resume would leave to the CLI's
/// configured default (`launch_choice.rs` holds the other restarts).
#[test]
fn a_reopen_in_its_pane_resumes_with_the_choice_the_agent_was_started_with() {
    use hide_platform::process;
    use serde_json::json;

    const SESSION_ID: &str = "11111111-1111-4111-8111-111111111111";
    let mut child = process::OwnedChild::spawn(std::process::Command::new("/bin/sleep").arg("60"))
        .expect("sleep starts");
    let pid = child.id();
    let (sent, starts) = std::sync::mpsc::channel();
    let engine_session = FakeEngine::start(move |method, params| match method {
        "agent_state" => reply(crate::engine::fake::agent_state(&reopened_agent())),
        "delivery_agent" => reply(fake::delivery_agent(&reopened_agent())),
        "pane_processes" => {
            let shell = std::process::id();
            let foreground = if process::is_alive(pid) { pid } else { shell };
            reply(fake::processes(&json!({
                "shell_pid": shell, "foreground_process_group_id": foreground,
                "foreground_processes": [{"pid": shell, "name": "zsh"}]
            })))
        }
        "read_screen" => reply(crate::engine::PaneText {
            text: "\u{203a} \n".to_owned(),
            truncated: false,
        }),
        "send_keys" => {
            let _ = process::terminate(pid);
            reply(())
        }
        "start_agent" => {
            sent.send(params["args"].clone()).unwrap();
            reopened_start()
        }
        "renew_holder" => reply(hide_node_link::holders::HolderRenewal::Current),
        other => panic!("unexpected {other}"),
    });
    let reaper = std::thread::spawn(move || {
        let _ = child.wait();
    });

    let mut runtime = runtime();
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let launch = hide_agent_adapter::LaunchChoice {
        model: Some("sonnet".into()),
        effort: Some("high".into()),
    };
    runtime.record_pane_launch("w1:p2", "claude", "agent-w1:p2", &launch, None, None);
    let mut payload = session(&[("w1:p1", "claude", true), ("w1:p2", "claude", false)]);
    payload["agents"][1]["agent_session"]["value"] = json!(SESSION_ID);
    payload["agents"][1]["name"] = json!("agent-w1:p2");
    runtime.ingest_session(Ok(
        crate::sidebar::owned_label_fixture(payload).expect("native session fixture")
    ));
    for pane in runtime
        .snapshot
        .navigator
        .workspaces
        .iter_mut()
        .flat_map(|workspace| workspace.checkouts.iter_mut())
        .flat_map(|checkout| checkout.tabs.iter_mut())
        .flat_map(|tab| tab.panes.iter_mut())
    {
        pane.cwd = std::env::temp_dir().to_string_lossy().into_owned();
    }
    let shared = SharedRuntime::new(runtime);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.live = Some(crate::live::LiveContext {
            socket_path: engine_session.scope(),
            runtime: shared.weak(),
            notifier: crate::handle::ChangeNotifier::noop(),
            engine: engine_session.engine(),
            node: Arc::new(hide_node::Local::of_process()),
        });
        assert!(reopen(&mut runtime, "w1:p2"));
    }
    assert_eq!(
        starts
            .recv_timeout(Duration::from_secs(10))
            .expect("the reopen started the agent"),
        json!(
            [
                &["--resume", SESSION_ID][..],
                &crate::agent_permission::CLAUDE_FULL_ACCESS,
                &["--model", "sonnet", "--effort", "high"]
            ]
            .concat()
        )
    );
    wait(&shared, "the reopen to settle", |runtime| {
        runtime.pane_reopens.is_empty()
    });
    reaper.join().expect("reaped");
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .snapshot()
            .ui_state
            .pane_launches
            .get("w1:p2")
            .map(|record| &record.choice),
        Some(&launch),
        "the same conversation keeps its choice for the next restart"
    );
}

/// B10, from the report to the row: a permission wait the hook reports asks
/// the coordinator to publish again, the next session lays it on the agent,
/// and the row reads an approval while the engine still reads the agent working;
/// the tool call after the answer reports it working and takes the approval
/// back.
#[test]
fn a_waiting_hook_report_reaches_the_row_as_an_approval_until_the_turn_runs_again() {
    use hide_node_link::panes::HookTurn;
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let mut working = session(&[("w1:p1", "claude", false)]);
    working["agents"][0]["agent_status"] = "working".into();
    let publish = |runtime: &mut Runtime| {
        runtime.ingest_session(Ok(
            crate::sidebar::owned_label_fixture(working.clone()).expect("session payload")
        ));
    };
    let turn = |runtime: &mut Runtime, turn| {
        let report = hide_node_link::panes::HookStatusReport {
            runtime: "claude-code".to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: Some("session-w1:p1".to_owned()),
            turn: Some(turn),
            counts: None,
            subagents: None,
            session_start: false,
            waiting: None,
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        };
        runtime
            .ingest_hook_status(crate::node::TEST_NODE, "w1:p1", &report)
            .expect("the report is recorded");
    };
    let row = |runtime: &Runtime| {
        let row = runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == "w1:p1")
            .expect("the agent is a row");
        (row.demand.clone(), row.activity.clone())
    };
    publish(&mut runtime);
    assert_eq!(row(&runtime), ("none".into(), "working".into()));

    turn(&mut runtime, HookTurn::Waiting);
    assert!(
        runtime.take_republish_request(),
        "the report asks for a publish"
    );
    publish(&mut runtime);
    assert_eq!(row(&runtime), ("approval".into(), "stopped".into()));

    // The same report again changes nothing and asks for nothing.
    turn(&mut runtime, HookTurn::Waiting);
    assert!(!runtime.take_republish_request());

    turn(&mut runtime, HookTurn::Working);
    assert!(runtime.take_republish_request());
    publish(&mut runtime);
    assert_eq!(row(&runtime), ("none".into(), "working".into()));
}

/// mission-115: a second message showed the last turn's time until the session
/// read landed. The row's time is the running turn's start, dated in the
/// publish that shows the row working, here by the hook alone while the
/// engine still reads the pane idle.
#[test]
fn a_hook_started_turn_dates_the_row_in_the_publish_that_shows_it_working() {
    use hide_node_link::panes::HookTurn;
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let idle = session(&[("w1:p1", "claude", false)]);
    let publish = |runtime: &mut Runtime| {
        runtime.ingest_session(Ok(
            crate::sidebar::owned_label_fixture(idle.clone()).expect("session payload")
        ));
    };
    let turn = |runtime: &mut Runtime, turn| {
        let report = hide_node_link::panes::HookStatusReport {
            runtime: "claude-code".to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: Some("session-w1:p1".to_owned()),
            turn: Some(turn),
            counts: None,
            subagents: None,
            session_start: false,
            waiting: None,
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        };
        runtime
            .ingest_hook_status(crate::node::TEST_NODE, "w1:p1", &report)
            .expect("the report is recorded");
    };
    let row = |runtime: &Runtime| {
        let row = runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == "w1:p1")
            .expect("the agent is a row");
        (row.activity.clone(), row.last_prompt_at_unix_ms)
    };
    publish(&mut runtime);
    assert_eq!(row(&runtime), ("stopped".into(), None));

    turn(&mut runtime, HookTurn::Working);
    let before = crate::links::now_ms();
    publish(&mut runtime);
    let after = crate::links::now_ms();
    let (activity, started) = row(&runtime);
    assert_eq!(activity, "working");
    assert!(
        started.is_some_and(|at| (before..=after).contains(&at)),
        "{started:?} not in {before}..={after}"
    );
    // A later publish of the same turn keeps its start.
    publish(&mut runtime);
    assert_eq!(row(&runtime).1, started);

    // At rest the row counts from the turn it rested from (mission-115
    // turn-readers, the one rule for every agent and screen).
    turn(&mut runtime, HookTurn::Done);
    publish(&mut runtime);
    assert_eq!(row(&runtime), ("stopped".into(), started));
}

/// D-10: an approval is a call's, not the turn's. A background subagent's
/// dialog stays in Needs You through the main session's `Stop` (Claude Code
/// 2.1.314 runs the Agent in the background) and leaves it when the hook
/// says that call ended, showing the turn the main session ended.
#[test]
fn an_open_approval_outlives_the_main_turns_end_and_closes_with_its_call() {
    use hide_node_link::panes::HookTurn;
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let mut engine_session = session(&[("w1:p1", "claude", false)]);
    engine_session["agents"][0]["agent_status"] = "working".into();
    let publish = |runtime: &mut Runtime, status: &str| {
        let mut engine_session = engine_session.clone();
        engine_session["agents"][0]["agent_status"] = status.into();
        runtime.ingest_session(Ok(
            crate::sidebar::owned_label_fixture(engine_session).expect("session payload")
        ));
    };
    let report = |runtime: &mut Runtime, turn, waiting: &[&str]| {
        let report = hide_node_link::panes::HookStatusReport {
            runtime: "claude-code".to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: Some("session-w1:p1".to_owned()),
            turn: Some(turn),
            counts: None,
            subagents: None,
            session_start: false,
            waiting: Some(waiting.iter().map(|call| (*call).to_owned()).collect()),
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        };
        runtime
            .ingest_hook_status(crate::node::TEST_NODE, "w1:p1", &report)
            .expect("the report is recorded");
    };
    let row = |runtime: &Runtime| {
        let row = runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == "w1:p1")
            .expect("the agent is a row");
        (row.demand.clone(), row.activity.clone())
    };
    let call = "Bash:0123456789abcdef";

    report(&mut runtime, HookTurn::Working, &[]);
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), ("none".into(), "working".into()));
    report(&mut runtime, HookTurn::Working, &[call]);
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), ("approval".into(), "stopped".into()));
    // The main session's turn ends while the subagent's dialog is open.
    report(&mut runtime, HookTurn::Done, &[call]);
    publish(&mut runtime, "idle");
    assert_eq!(row(&runtime), ("approval".into(), "stopped".into()));
    // That call ended.
    report(&mut runtime, HookTurn::Done, &[]);
    publish(&mut runtime, "idle");
    assert_eq!(row(&runtime), ("none".into(), "stopped".into()));
}

/// The operator allowed a call, and it runs for a minute: no hook event comes
/// until it ends, and the row left Needs You only then. The engine reads the
/// dialog on the screen and then the agent going on past it, so the row
/// leaves Needs You at the answer; a dialog on the screen again holds it
/// again, and the next call's request waits for its own dialog's answer.
#[test]
fn an_approval_leaves_needs_you_once_the_screen_shows_its_dialog_answered() {
    use hide_node_link::panes::HookTurn;
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let publish = |runtime: &mut Runtime, status: &str| {
        let mut engine_session = session(&[("w1:p1", "claude", false)]);
        engine_session["agents"][0]["agent_status"] = status.into();
        runtime.ingest_session(Ok(
            crate::sidebar::owned_label_fixture(engine_session).expect("session payload")
        ));
    };
    let report = |runtime: &mut Runtime, waiting: &[&str]| {
        let report = hide_node_link::panes::HookStatusReport {
            runtime: "claude-code".to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: Some("session-w1:p1".to_owned()),
            turn: Some(HookTurn::Working),
            counts: None,
            subagents: None,
            session_start: false,
            waiting: Some(waiting.iter().map(|call| (*call).to_owned()).collect()),
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        };
        runtime
            .ingest_hook_status(crate::node::TEST_NODE, "w1:p1", &report)
            .expect("the report is recorded");
    };
    let row = |runtime: &Runtime| {
        let row = runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == "w1:p1")
            .expect("the agent is a row");
        (row.demand.clone(), row.activity.clone(), row.blocked)
    };
    let approval = || ("approval".to_owned(), "stopped".to_owned(), true);
    let working = || ("none".to_owned(), "working".to_owned(), false);
    let call = "Bash:0123456789abcdef";

    report(&mut runtime, &[call]);
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), approval(), "before the dialog is drawn");
    publish(&mut runtime, "blocked");
    assert_eq!(row(&runtime), approval());
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), working(), "answered while the call runs");
    // Another hook event while the call runs names it again.
    report(&mut runtime, &[call]);
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), working());
    publish(&mut runtime, "blocked");
    assert_eq!(row(&runtime), approval(), "a dialog is on the screen again");
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), working());
    // The call ended, and the next one asks.
    report(&mut runtime, &[]);
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), working());
    report(&mut runtime, &["Bash:fedcba9876543210"]);
    publish(&mut runtime, "working");
    assert_eq!(
        row(&runtime),
        approval(),
        "the next call's dialog is not answered yet"
    );
}

/// Codex's permission request names no call, so the turn itself waits, from
/// the dialog on its screen on: the request comes before its own reviewer,
/// which may answer it with no dialog. The dialog answered on the screen sets
/// the turn going again before the call it allowed ends.
#[test]
fn a_waiting_turn_goes_on_once_the_screen_shows_its_dialog_answered() {
    use hide_node_link::panes::HookTurn;
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let publish = |runtime: &mut Runtime, status: &str| {
        let mut engine_session = session(&[("w1:p1", "codex", false)]);
        engine_session["agents"][0]["agent_status"] = status.into();
        runtime.ingest_session(Ok(
            crate::sidebar::owned_label_fixture(engine_session).expect("session payload")
        ));
    };
    let report = |runtime: &mut Runtime, turn| {
        let report = hide_node_link::panes::HookStatusReport {
            runtime: "codex".to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: Some("session-w1:p1".to_owned()),
            turn: Some(turn),
            counts: None,
            subagents: None,
            session_start: false,
            waiting: None,
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        };
        runtime
            .ingest_hook_status(crate::node::TEST_NODE, "w1:p1", &report)
            .expect("the report is recorded");
    };
    let row = |runtime: &Runtime| {
        let row = runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == "w1:p1")
            .expect("the agent is a row");
        (row.demand.clone(), row.activity.clone())
    };

    report(&mut runtime, HookTurn::Working);
    publish(&mut runtime, "working");
    report(&mut runtime, HookTurn::Waiting);
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), ("none".into(), "working".into()));
    publish(&mut runtime, "blocked");
    assert_eq!(row(&runtime), ("approval".into(), "stopped".into()));
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), ("none".into(), "working".into()));
    // The call ended.
    report(&mut runtime, HookTurn::Working);
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), ("none".into(), "working".into()));
    // The next request waits again, until its own dialog is answered.
    report(&mut runtime, HookTurn::Waiting);
    publish(&mut runtime, "blocked");
    assert_eq!(row(&runtime), ("approval".into(), "stopped".into()));
}

/// Claude Code opens its question dialog (`AskUserQuestion`) with the same
/// permission request a call's approval takes. The engine's state moves as
/// the operator answers, before that state's session read or the call's end
/// reaches the core, and meanwhile no read words the question: the row stays
/// the question it was and never turns into an approval.
#[test]
fn a_wait_on_the_question_dialog_stays_a_question_until_its_call_ends() {
    use crate::agent_state::escalation::Verb;
    use hide_node_link::panes::HookTurn;
    use hide_session::turns::UserTurnKind;
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let publish = |runtime: &mut Runtime, status: &str| {
        let mut engine_session = session(&[("w1:p1", "claude", false)]);
        engine_session["agents"][0]["agent_status"] = status.into();
        runtime.ingest_session(Ok(
            crate::sidebar::owned_label_fixture(engine_session).expect("session payload")
        ));
    };
    let report = |runtime: &mut Runtime, waiting: &[&str]| {
        let report = hide_node_link::panes::HookStatusReport {
            runtime: "claude-code".to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: Some("session-w1:p1".to_owned()),
            turn: Some(HookTurn::Working),
            counts: None,
            subagents: None,
            session_start: false,
            waiting: Some(waiting.iter().map(|call| (*call).to_owned()).collect()),
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        };
        runtime
            .ingest_hook_status(crate::node::TEST_NODE, "w1:p1", &report)
            .expect("the report is recorded");
    };
    let row = |runtime: &Runtime| {
        let row = runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == "w1:p1")
            .expect("the agent is a row");
        (
            row.demand.clone(),
            row.blocked,
            row.user_turn.as_ref().map(|turn| turn.kind),
            crate::agent_state::demand_verb(row),
        )
    };
    let question = "AskUserQuestion:0123456789abcdef";

    report(&mut runtime, &[question]);
    publish(&mut runtime, "working");
    assert_eq!(
        row(&runtime),
        (
            "question".into(),
            true,
            Some(UserTurnKind::Question),
            Some(Verb::Answer)
        )
    );
    // A call's approval beside the question is the operator's to grant.
    report(&mut runtime, &[question, "Bash:0123456789abcdef"]);
    publish(&mut runtime, "working");
    assert_eq!(
        row(&runtime),
        ("approval".into(), true, None, Some(Verb::Approval))
    );
    // The answered question's call ended.
    report(&mut runtime, &[]);
    publish(&mut runtime, "working");
    assert_eq!(row(&runtime), ("none".into(), false, None, None));
}

/// An agent exited and started again in the same pane: the engine dropped the
/// agent, then lists it again under the session that ended, and the new
/// session's hook, proven to run in the pane, decides the row.
#[test]
fn an_agent_started_again_in_its_pane_follows_its_hook_over_the_engine_s_earlier_session() {
    use hide_node_link::panes::HookTurn;
    let mut runtime = runtime();
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let listed = |runtime: &mut Runtime, status: &str| {
        let mut engine_session = session(&[("w1:p1", "claude", false)]);
        engine_session["agents"][0]["agent_status"] = status.into();
        engine_session["agents"][0]["agent_session"]["value"] = "session-old".into();
        runtime.ingest_session(Ok(
            crate::sidebar::owned_label_fixture(engine_session).expect("session payload")
        ));
    };
    let report = |runtime: &mut Runtime, session: &str, turn| {
        let report = hide_node_link::panes::HookStatusReport {
            runtime: "claude-code".to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: Some(session.to_owned()),
            turn,
            counts: None,
            subagents: None,
            session_start: turn.is_none(),
            waiting: None,
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        };
        runtime
            .ingest_hook_status(crate::node::TEST_NODE, "w1:p1", &report)
            .expect("the report is recorded");
    };
    let activity = |runtime: &Runtime| {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == "w1:p1")
            .expect("the agent is a row")
            .activity
            .clone()
    };
    report(&mut runtime, "session-old", Some(HookTurn::Done));
    listed(&mut runtime, "idle");
    // The agent exits: the engine lists no agent, and its facts go.
    let mut gone = session(&[("w1:p1", "claude", false)]);
    gone["agents"] = serde_json::json!([]);
    runtime.ingest_session(Ok(
        crate::sidebar::owned_label_fixture(gone).expect("session payload")
    ));
    // Started again: the new session reports, the engine names the old one and
    // reads it idle.
    report(&mut runtime, "session-new", None);
    report(&mut runtime, "session-new", Some(HookTurn::Working));
    listed(&mut runtime, "idle");
    assert_eq!(activity(&runtime), "working");
    report(&mut runtime, "session-new", Some(HookTurn::Done));
    listed(&mut runtime, "working");
    assert_eq!(activity(&runtime), "stopped");
}

/// A session Hide cannot read holds the letters and mission answers to it,
/// whatever its hooks say and for any agent whose read reports turns, so
/// its pane says so; neither Reopen nor Settings fixes it, and a read that
/// lands takes the mark away.
#[test]
fn a_session_hide_cannot_read_marks_its_pane_until_a_read_lands() {
    let mut runtime = runtime();
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let panes = [("w1:p1", "claude", true), ("w1:p2", "grok", false)];
    let observe = |runtime: &mut Runtime, refused: bool| {
        let payload: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(session(&panes)).unwrap();
        let labels = crate::labels::overlay::LabelOverlay::default().with_refusals(
            panes.iter().filter(|_| refused).map(|(pane, agent, _)| {
                (
                    (*pane).to_owned(),
                    hide_session::label_reference_token(agent, "id", &format!("session-{pane}")),
                    "session_capacity:line_bytes:262144".to_owned(),
                )
            }),
        );
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, Some(&labels));
        feed(runtime, &panes);
    };
    observe(&mut runtime, true);
    for (pane, _, _) in panes {
        assert_eq!(
            connection_of(&runtime, pane),
            Some(PaneConnectionSnapshot {
                connected: false,
                can_reopen: false,
                reason: Some(PaneConnectionReason::SessionUnreadable),
                reopen: None,
                update: None,
            }),
            "{pane}"
        );
    }
    observe(&mut runtime, false);
    assert_eq!(
        connection_of(&runtime, "w1:p1").map(|connection| connection.connected),
        Some(true)
    );
    assert_eq!(connection_of(&runtime, "w1:p2"), None);
}

/// A pane whose agent moved its conversation to its own background session
/// (with-hide/hide#4066) says no letter reaches it, whatever its hooks say,
/// while it runs the agent's own process or a client of the background
/// session that reports no session (`claude attach`); a new session started
/// in the pane before its read lands runs another conversation and wears no
/// such mark. It offers no Reopen, and taking the session up in the pane
/// again takes the mark away. Another pane is untouched.
#[test]
fn a_pane_whose_conversation_moved_to_the_background_says_so_until_it_is_taken_up_again() {
    use super::agent_background::{moved, read_overlay};
    /// What `w1:p1` runs while its read still names the moved session.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Runs {
        Own,
        Client,
        Another,
    }
    let mut runtime = runtime();
    kit_rows(&mut runtime, None);
    runtime.ingest_hook_diagnosis(diagnosis(installed(), installed()));
    let panes = [("w1:p1", "claude", true), ("w1:p2", "claude", true)];
    let observe = |runtime: &mut Runtime, resumed: bool, runs: Runs| {
        let mut listed = session(&panes);
        for (index, (pane, _, _)) in panes.iter().enumerate() {
            let session = match (index, runs) {
                (0, Runs::Client) => None,
                (0, Runs::Another) => Some("session-new".to_owned()),
                _ => Some(format!("session-{pane}")),
            };
            let agent = listed["agents"][index].as_object_mut().unwrap();
            match session {
                Some(session) => {
                    agent.insert(
                        "lineage_session".into(),
                        serde_json::json!(crate::engine::tokens::session_digest(&session)),
                    );
                    agent.insert(
                        "agent_session".into(),
                        serde_json::json!({"kind": "id", "value": session}),
                    );
                }
                // The engine names no session for a process that reports
                // none (`engine::tokens::lineage`); the fixture would give it
                // one of its own.
                None => {
                    agent.remove("agent_session");
                    agent.insert("lineage_session".into(), serde_json::Value::Null);
                }
            }
        }
        let payload: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(listed.clone()).unwrap();
        let labels = read_overlay("w1:p1", "session-w1:p1", &moved(resumed));
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, Some(&labels));
        for (pane, agent, _) in panes {
            hook_reported(runtime, pane, agent, &format!("session-{pane}"), None);
        }
        runtime.ingest_session(Ok(
            crate::sidebar::owned_label_fixture(listed).expect("session payload")
        ));
    };
    for runs in [Runs::Own, Runs::Client] {
        observe(&mut runtime, false, runs);
        assert_eq!(
            connection_of(&runtime, "w1:p1"),
            Some(PaneConnectionSnapshot {
                connected: false,
                can_reopen: false,
                reason: Some(PaneConnectionReason::InBackground),
                reopen: None,
                update: None,
            }),
            "{runs:?}"
        );
        assert_eq!(
            connection_of(&runtime, "w1:p2").map(|connection| connection.connected),
            Some(true)
        );
    }
    observe(&mut runtime, false, Runs::Another);
    assert_ne!(
        connection_of(&runtime, "w1:p1").and_then(|connection| connection.reason),
        Some(PaneConnectionReason::InBackground),
        "another session in the pane is not the one that moved"
    );
    observe(&mut runtime, true, Runs::Own);
    assert_eq!(
        connection_of(&runtime, "w1:p1").map(|connection| connection.connected),
        Some(true)
    );
}

/// A turn an agent's hook reports asks the label reader to read the pane's
/// session again, since the engine may not have moved: omp, which has no
/// screen rules, reads at rest on the core's own engine through its turns,
/// and the session it reported before writing its file is confirmed only by
/// such a read. Turns reported before the reader takes the list wait as one
/// read per pane, a report that moves nothing or carries no turn asks for
/// nothing, and a pane that closed before the reader came leaves the list.
#[test]
fn turns_a_hook_reports_ask_for_one_read_of_each_open_pane() {
    let mut runtime = runtime();
    let only = |panes: &[&str]| -> Vec<PaneLayoutSnapshot> {
        panes
            .iter()
            .enumerate()
            .map(|(index, pane)| PaneLayoutSnapshot {
                workspace_id: "w1".to_owned(),
                tab_id: format!("w1:t{index}"),
                focused_pane_id: (*pane).to_owned(),
                zoomed: false,
                root: PaneLayoutNodeSnapshot::Pane {
                    pane_id: (*pane).to_owned(),
                },
            })
            .collect()
    };
    runtime.snapshot.pane_layouts = only(&["w1:p1", "w1:p2", "w1:p3"]);
    let report = |turn| hide_node_link::panes::HookStatusReport {
        runtime: "omp".to_owned(),
        version: hide_agent_hooks::HOOK_VERSION,
        session: Some("/home/me/.omp/agent/sessions/--w--/s.jsonl".to_owned()),
        turn,
        counts: None,
        subagents: None,
        session_start: false,
        waiting: None,
        account: None,
        refused: None,
        asked: None,
        background: None,
        tells_cover: None,
    };
    let ingest = |runtime: &mut Runtime, pane: &str, turn| {
        runtime
            .ingest_hook_status(crate::node::TEST_NODE, pane, &report(turn))
            .expect("the report is recorded");
    };
    let working = Some(hide_node_link::panes::HookTurn::Working);
    let idle = Some(hide_node_link::panes::HookTurn::Idle);
    ingest(&mut runtime, "w1:p3", None);
    ingest(&mut runtime, "w1:p1", working);
    ingest(&mut runtime, "w1:p2", working);
    ingest(&mut runtime, "w1:p1", idle);
    ingest(&mut runtime, "w1:p1", working);
    assert_eq!(
        runtime.take_session_rereads(),
        vec!["w1:p1".to_owned(), "w1:p2".to_owned()],
        "a session alone is no turn, and three turns of one pane are one read"
    );
    ingest(&mut runtime, "w1:p1", working);
    assert!(runtime.take_session_rereads().is_empty(), "nothing moved");

    ingest(&mut runtime, "w1:p2", idle);
    runtime.snapshot.pane_layouts = only(&["w1:p1", "w1:p3"]);
    ingest(&mut runtime, "w1:p1", idle);
    assert_eq!(
        runtime.take_session_rereads(),
        vec!["w1:p1".to_owned()],
        "the closed pane left the list"
    );
}

/// A records folder the diagnosis could not resolve is logged once, with the
/// machine and the cause, so the operator can act on it: the snapshot's
/// "nothing failed" note is not the whole answer when the failure record was
/// never read (engineering rules 4 and 10).
#[test]
fn a_hook_diagnosis_whose_records_folder_did_not_read_is_logged_once() {
    let mut runtime = runtime();
    let unreadable = hide_agent_hooks::Diagnosis {
        versions: Default::default(),
        records_error: Some(
            "the hooks' records folder could not be read: \
             the hooks' state folder /nowhere does not exist"
                .to_owned(),
        ),
        ..diagnosis(installed(), installed())
    };
    let ((), records) = crate::diagnostics::capture(|| {
        runtime.ingest_hook_diagnosis(unreadable.clone());
        runtime.ingest_hook_diagnosis(unreadable);
    });
    let logged: Vec<_> = records
        .iter()
        .filter(|record| record["kind"] == "records.unreadable")
        .collect();
    assert_eq!(logged.len(), 1, "{records:?}");
    assert_eq!(logged[0]["component"], "agent_hooks");
    assert_eq!(logged[0]["node"], crate::node::TEST_NODE);
    assert!(
        logged[0]["cause"]
            .as_str()
            .is_some_and(|cause| cause.contains("/nowhere")),
        "{:?}",
        logged[0]["cause"]
    );
    assert_eq!(
        diagnostic_count(&runtime, "records.unreadable"),
        0,
        "the operator's status list carries the note, not this"
    );
}

/// Nothing takes the list on a machine whose label reader never started, so
/// it is capped: past `SESSION_REREADS_LIMIT` panes a new one is refused,
/// the ones already waiting stay, and once the reader takes the list a pane
/// is queued again.
#[test]
fn panes_waiting_for_a_session_read_are_capped() {
    use crate::runtime::typed_input::SESSION_REREADS_LIMIT;
    let mut runtime = runtime();
    runtime.snapshot.pane_layouts.clear();
    for index in 0..SESSION_REREADS_LIMIT + 3 {
        runtime.queue_session_reread(format!("w1:p{index}"));
    }
    let taken = runtime.take_session_rereads();
    assert_eq!(taken.len(), SESSION_REREADS_LIMIT);
    assert_eq!(taken.first().map(String::as_str), Some("w1:p0"));
    assert!(!taken.contains(&format!("w1:p{SESSION_REREADS_LIMIT}")));
    runtime.queue_session_reread(format!("w1:p{SESSION_REREADS_LIMIT}"));
    assert_eq!(
        runtime.take_session_rereads(),
        vec![format!("w1:p{SESSION_REREADS_LIMIT}")]
    );
}
