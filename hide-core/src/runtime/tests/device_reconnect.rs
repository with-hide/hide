//! A device's link that went down and came back (mission-40 c3): the core
//! keeps nothing the device said while it was away, and reads the agents
//! there again from the next link's engine and their session files. A child
//! that finished while the link was down reads finished once it is back,
//! its parent sees that completion once, and a link that comes back again
//! raises nothing more.
//!
//! The device's passes run as its coordinator runs them: the engine's
//! payload, with the label worker's read of the child's Claude Code session
//! file laid on it, is observed and has the hook's facts laid on it in one
//! step (`observe_device_session`), then its rows are the device's session.
//! Each link has a worker of its own over the one store, as the core runs
//! them, and the link ends through the one place every link end goes
//! (`retire_own_device_engine`).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use super::device_catalog::{engine_workspace, session};
use super::*;
use crate::labels::store::LabelStore;
use crate::labels::tests::{Harness, observe, settle_with_ticks};
use crate::labels::worker::{LabelWorker, ObservedAgent};
use hide_node_link::panes::{HookStatusReport, HookTurn};
use serde_json::json;

const DEVICE: &str = "mini";
const PATH: &str = "/srv/repo";
const CHILD: &str = "remote:mini:pane:t1";
/// The child's pane as the device's engine names it.
const DEVICE_PANE: &str = "t1";
const SESSION: &str = "11111111-2222-3333-4444-555555555555";

/// This machine's parent agent in `w1:p1`, at rest.
fn ingest_parent(runtime: &mut Runtime) {
    runtime.ingest_session(Ok(crate::sidebar::owned_label_fixture(json!({
        "agents": [{"id": "agent-parent", "pane_id": "w1:p1", "agent": "claude",
            "agent_status": "idle", "state_change_seq": 1, "cwd": "/fixture",
            "workspace_label": "hide", "tokens": {"task": "Lead the work"}}],
        "panes": [{"pane_id": "w1:p1", "cwd": "/fixture"}],
        "tabs": [{"workspace_id": "w1", "tab_id": "t0", "label": ""}],
        "layouts": [{"workspace_id": "w1", "tab_id": "t0", "zoomed": false,
            "area": {"x": 0, "y": 0, "width": 120, "height": 40},
            "focused_pane_id": "w1:p1",
            "panes": [{"pane_id": "w1:p1", "rect": {"x": 0, "y": 0, "width": 120, "height": 40}}],
            "splits": []}]
    }))
    .expect("the parent's session")));
}

/// A core on its own engine whose dialed device `mini` is connected, with
/// the parent on this machine.
fn core_with_device(state: &std::path::Path) -> Runtime {
    let mut runtime = runtime();
    runtime.node = crate::node::NodeId::parse("machine-local").unwrap();
    // This Mac in front, under its own id: its focus counts only while it is.
    runtime.set_front_device(Some("machine-local".to_owned()));
    runtime
        .device_machine_ids
        .insert(DEVICE.to_owned(), "machine-mini".to_owned());
    runtime.run_devices_on_own_engine(state.to_path_buf());
    runtime
        .snapshot
        .ui_state
        .device_registrations
        .push(crate::model::DeviceRegistration {
            id: DEVICE.to_owned(),
            label: DEVICE.to_owned(),
            origin: crate::model::LinkOrigin::Dialed {
                ssh_alias: DEVICE.to_owned(),
                naming: crate::model::DeviceNaming::Named,
            },
            host_consent: None,
        });
    runtime.snapshot.status.remote.push(RemoteStatusSnapshot {
        target_id: DEVICE.to_owned(),
        state: "connected".to_owned(),
        message: None,
        session: None,
        files: RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        unreachable_since_unix_ms: None,
    });
    ingest_parent(&mut runtime);
    runtime
}

/// The hook in the child's pane reports `turn` for its session.
fn hook(runtime: &mut Runtime, turn: HookTurn) {
    runtime
        .ingest_hook_status(
            DEVICE,
            DEVICE_PANE,
            &HookStatusReport {
                runtime: "claude-code".to_owned(),
                version: hide_agent_hooks::HOOK_VERSION,
                session: Some(SESSION.to_owned()),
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
            },
        )
        .unwrap();
}

/// The child's session as Claude Code 2.1.319 writes it, read by the
/// device's label worker, one worker per link over the one store.
struct Labels {
    harness: Harness,
    store: Arc<LabelStore>,
    worker: Option<(LabelWorker, Receiver<()>)>,
    path: PathBuf,
    written: usize,
}

impl Labels {
    /// The child's prompt and its first reply: the turn runs.
    fn new() -> Self {
        let harness = Harness::new();
        let folder = harness.home().join(".claude/projects/-srv-repo");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{SESSION}.jsonl"));
        std::fs::write(&path, "").unwrap();
        let store = harness.store();
        let mut labels = Self {
            harness,
            store,
            worker: None,
            path,
            written: 0,
        };
        labels.write(&[
            json!({"type": "user", "promptId": "prompt-1",
                "message": {"role": "user", "content": "Finish on the device"}}),
            json!({"type": "assistant", "message": {"role": "assistant",
                "content": [{"type": "text", "text": "Working on it."}]}}),
        ]);
        labels.next_link();
        labels
    }

    fn write(&mut self, records: &[serde_json::Value]) {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&self.path)
            .unwrap();
        for record in records {
            let mut record = record.clone();
            record["version"] = json!("2.1.319");
            record["sessionId"] = json!(SESSION);
            record["cwd"] = json!(PATH);
            record["isSidechain"] = json!(false);
            record["timestamp"] = json!(format!("2026-11-08T12:00:{:02}.000Z", self.written));
            self.written += 1;
            writeln!(file, "{record}").unwrap();
        }
    }

    /// The turn ends while the link is down: the reply, the Stop hooks'
    /// summary and Claude Code's end of the turn.
    fn finish(&mut self) {
        self.write(&[
            json!({"type": "assistant", "message": {"role": "assistant",
                "content": [{"type": "text", "text": "Finished."}]}}),
            json!({"type": "system", "subtype": "stop_hook_summary", "isMeta": false,
                "hookCount": 1, "preventedContinuation": false}),
            json!({"type": "system", "subtype": "turn_duration", "isMeta": false,
                "durationMs": 1200, "messageCount": 4}),
        ]);
    }

    /// The worker of the device's next link, over the same store.
    fn next_link(&mut self) {
        self.worker = None;
        let (mut worker, woken, _) = self.harness.worker(Arc::clone(&self.store));
        worker.set_summaries(false, std::time::Instant::now());
        self.worker = Some((worker, woken));
    }

    /// The worker follows the engine's read of the child and answers what
    /// it lays on the device's payload.
    fn read(&mut self, status: &str, seq: u64) -> crate::labels::overlay::LabelOverlay {
        let (worker, woken) = self.worker.as_mut().unwrap();
        let child = ObservedAgent {
            account: Default::default(),
            pane_id: DEVICE_PANE.to_owned(),
            agent: Some("claude".to_owned()),
            status: status.into(),
            reference: Some(("id".to_owned(), SESSION.to_owned())),
            cwd: Some(PATH.to_owned()),
            state_change_seq: seq,
            turn: crate::labels::tests::stands(status, seq),
        };
        observe(worker, &child);
        settle_with_ticks(worker, woken);
        worker.overlay()
    }
}

/// One pass of the device's coordinator: its engine reads the child
/// `status` at state `seq`, the label worker reads the session under that
/// state, and the core publishes the device's session.
fn device_pass(runtime: &mut Runtime, labels: &mut Labels, status: &str, seq: u64) {
    let parent_session = parent(runtime)
        .lineage_session
        .clone()
        .expect("the parent's session digest");
    let mut payload: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
        "agents": [{"id": "agent-child", "pane_id": DEVICE_PANE, "agent": "claude",
            "agent_status": status, "state_change_seq": seq,
            "completion_seq": (status == "done").then_some(seq), "cwd": PATH,
            "agent_session": {"kind": "id", "value": SESSION},
            "spawned_from_pane_id": "w1:p1", "spawned_from_machine_id": "machine-local",
            "declared_parent_session": parent_session,
            "tokens": {"task": "Finish on the device"}}],
        "panes": [{"pane_id": DEVICE_PANE, "cwd": PATH}],
    }))
    .unwrap();
    let overlay = labels.read(status, seq);
    runtime.observe_device_session(DEVICE, &mut payload, Some(&overlay));
    // The device's rows, by the ids the core gives its panes.
    for agent in &mut payload.agents {
        agent.pane_id = Some(CHILD.to_owned());
        agent.id = Some(CHILD.to_owned());
    }
    let mut reported = session(vec![engine_workspace(
        DEVICE,
        "w1",
        PATH,
        &[(DEVICE_PANE, PATH)],
    )]);
    reported.agents = crate::sidebar::project_agents(payload).agents;
    runtime.ingest_remote_session(DEVICE, Ok(reported));
    // This machine's next pass reads the lineage across both.
    ingest_parent(runtime);
}

/// The device's link ends, and the next one connects with a worker of its
/// own.
fn reconnect(runtime: &mut Runtime, labels: &mut Labels) {
    runtime.retire_own_device_engine(DEVICE, "The device helper disconnected: test");
    runtime.begin_read_connection(Some(DEVICE));
    labels.next_link();
}

fn parent(runtime: &Runtime) -> &SidebarAgentSnapshot {
    runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|row| row.pane_id == "w1:p1")
        .expect("the parent's row")
}

fn child(runtime: &Runtime) -> &SidebarAgentSnapshot {
    runtime
        .snapshot
        .status
        .remote
        .iter()
        .find(|status| status.target_id == DEVICE)
        .and_then(|status| status.session.as_ref())
        .and_then(|session| session.agents.iter().find(|row| row.pane_id == CHILD))
        .expect("the child's row")
}

/// The operator looks at the parent and moves on.
fn read_parent(runtime: &mut Runtime) {
    runtime.set_operator_focus(Some("w1:p1".to_owned()));
    runtime.set_operator_focus(None);
}

/// The child's hook said its turn was running when the link went down, and
/// its `Stop` was lost with the link while Claude Code wrote the turn's end
/// in the session file. Back on the next link's engine, which counts its
/// states from the start again, the restore's unknown step changes nothing;
/// the engine reading it at rest with the next worker's read saying the turn
/// completed makes the child finished, and its parent sees one finished
/// child and turns unread. Once the operator has read the parent, the same
/// pass again and another reconnect leave it read, with the one finished
/// child.
#[test]
fn a_device_child_that_finished_while_its_link_was_down_reads_finished_once_it_is_back() {
    let state = tempfile::tempdir().unwrap();
    let mut runtime = core_with_device(state.path());
    let mut labels = Labels::new();
    runtime.begin_read_connection(Some(DEVICE));
    hook(&mut runtime, HookTurn::Working);
    device_pass(&mut runtime, &mut labels, "working", 57);
    assert!(child(&runtime).state.working, "working on the first link");
    assert_eq!(parent(&runtime).descendant_counts.done, 0);
    read_parent(&mut runtime);
    assert!(!parent(&runtime).unread);

    labels.finish();
    reconnect(&mut runtime, &mut labels);
    device_pass(&mut runtime, &mut labels, "unknown", 0);
    assert!(
        child(&runtime).state.working,
        "a pane not yet read at rest is still the hook's turn"
    );
    device_pass(&mut runtime, &mut labels, "done", 2);
    assert!(
        !child(&runtime).state.working,
        "the next engine and the session read end the turn"
    );
    assert_eq!(parent(&runtime).descendant_counts.done, 1);
    assert!(parent(&runtime).unread, "the child's completion is news");

    read_parent(&mut runtime);
    device_pass(&mut runtime, &mut labels, "done", 2);
    assert!(!parent(&runtime).unread, "the same pass is no news");
    reconnect(&mut runtime, &mut labels);
    device_pass(&mut runtime, &mut labels, "unknown", 0);
    device_pass(&mut runtime, &mut labels, "done", 1);
    assert!(!child(&runtime).state.working);
    assert_eq!(parent(&runtime).descendant_counts.done, 1);
    assert!(!parent(&runtime).unread, "another reconnect is no news");
}

/// mission-115: the device's agent began a turn while its link was down. The
/// next link's engine counts its states from the start again, here past the
/// last link's count, so nothing in its numbers says the turn began before
/// it; the link's end does. The row's time stays the session's, never the
/// reconnect, and the next turn the core sees begin dates the row.
#[test]
fn a_device_turn_begun_while_its_link_was_down_is_not_dated_by_the_reconnect() {
    let state = tempfile::tempdir().unwrap();
    let mut runtime = core_with_device(state.path());
    let mut labels = Labels::new();
    runtime.begin_read_connection(Some(DEVICE));
    device_pass(&mut runtime, &mut labels, "idle", 1);
    let at_rest = child(&runtime).last_prompt_at_unix_ms;

    reconnect(&mut runtime, &mut labels);
    device_pass(&mut runtime, &mut labels, "working", 2);
    assert!(child(&runtime).state.working);
    assert_eq!(child(&runtime).last_prompt_at_unix_ms, at_rest);

    device_pass(&mut runtime, &mut labels, "idle", 3);
    let before = crate::links::now_ms();
    device_pass(&mut runtime, &mut labels, "working", 4);
    let after = crate::links::now_ms();
    let started = child(&runtime).last_prompt_at_unix_ms;
    assert!(
        started.is_some_and(|at| (before..=after).contains(&at)),
        "{started:?} not in {before}..={after}"
    );
}

/// Review round 2 (turn-one): a device's turn that rests waiting and works
/// again keeps its start, as this machine's does. The device's rows are
/// published under the device's status, and the next device pass reads the
/// wait from there. The turn here began while the link was down, so its
/// start is the session's; going on after the wait keeps that, and a rest
/// that was no wait ends the turn.
#[test]
fn a_device_turn_that_works_again_after_a_wait_keeps_its_start() {
    let state = tempfile::tempdir().unwrap();
    let mut runtime = core_with_device(state.path());
    let mut labels = Labels::new();
    runtime.begin_read_connection(Some(DEVICE));
    device_pass(&mut runtime, &mut labels, "idle", 1);
    let session_time = child(&runtime).last_prompt_at_unix_ms;
    reconnect(&mut runtime, &mut labels);
    device_pass(&mut runtime, &mut labels, "working", 2);
    let unseen = child(&runtime).turn;
    assert_eq!(unseen.phase, crate::model::TurnPhase::Working);
    assert_eq!(unseen.started_at_unix_ms, session_time);

    device_pass(&mut runtime, &mut labels, "idle", 3);
    // The device's published row settled the rest as a wait
    // (`agent_turn::settle`, tested beside it).
    for remote in &mut runtime.snapshot.status.remote {
        for row in remote
            .session
            .iter_mut()
            .flat_map(|session| session.agents.iter_mut())
        {
            row.turn.phase = crate::model::TurnPhase::Waiting;
        }
    }
    device_pass(&mut runtime, &mut labels, "working", 4);
    assert_eq!(child(&runtime).turn.started_at_unix_ms, session_time);

    device_pass(&mut runtime, &mut labels, "idle", 5);
    let before = crate::links::now_ms();
    device_pass(&mut runtime, &mut labels, "working", 6);
    let after = crate::links::now_ms();
    let started = child(&runtime).turn.started_at_unix_ms;
    assert!(
        started.is_some_and(|at| (before..=after).contains(&at)),
        "{started:?} not in {before}..={after}"
    );
}

/// The device's agent finished a turn, its link went, and a prompt began
/// another while no report could reach the core: the hook's own file keeps
/// that turn as running, so no later call of it reports, and the next engine
/// reads the agent at work.
#[test]
fn a_device_turn_begun_while_its_link_was_down_works_over_the_finished_one() {
    let state = tempfile::tempdir().unwrap();
    let mut runtime = core_with_device(state.path());
    let mut labels = Labels::new();
    runtime.begin_read_connection(Some(DEVICE));
    hook(&mut runtime, HookTurn::Working);
    device_pass(&mut runtime, &mut labels, "working", 1);
    hook(&mut runtime, HookTurn::Done);
    device_pass(&mut runtime, &mut labels, "done", 2);
    assert!(!child(&runtime).state.working);

    reconnect(&mut runtime, &mut labels);
    device_pass(&mut runtime, &mut labels, "unknown", 0);
    device_pass(&mut runtime, &mut labels, "working", 1);
    assert!(child(&runtime).state.working, "the agent works");
}

/// The device's agent rests on a command it left running, its link goes, the
/// command ends and wakes the agent, and the woken turn ends too, all while
/// no report could reach the core. Its session file says each of it.
#[test]
fn a_command_that_ended_while_the_link_was_down_is_waited_on_no_more() {
    let state = tempfile::tempdir().unwrap();
    let mut runtime = core_with_device(state.path());
    let mut labels = Labels::new();
    runtime.begin_read_connection(Some(DEVICE));
    hook(&mut runtime, HookTurn::Working);
    device_pass(&mut runtime, &mut labels, "working", 1);
    labels.finish();
    runtime
        .ingest_hook_status(
            DEVICE,
            DEVICE_PANE,
            &HookStatusReport {
                runtime: "claude-code".to_owned(),
                version: hide_agent_hooks::HOOK_VERSION,
                session: Some(SESSION.to_owned()),
                turn: Some(HookTurn::Done),
                counts: None,
                subagents: None,
                session_start: false,
                waiting: None,
                account: None,
                refused: None,
                asked: None,
                background: Some(1),
                tells_cover: None,
            },
        )
        .unwrap();
    device_pass(&mut runtime, &mut labels, "done", 2);
    assert_eq!(child(&runtime).wait_count, 1, "it waits on its command");

    labels.write(&[
        json!({"type": "user", "origin": {"kind": "task-notification"},
            "message": {"role": "user", "content":
                "<task-notification>\n<task-id>bg1</task-id>\n<status>completed</status>\n</task-notification>"}}),
    ]);
    labels.finish();
    reconnect(&mut runtime, &mut labels);
    device_pass(&mut runtime, &mut labels, "unknown", 0);
    device_pass(&mut runtime, &mut labels, "done", 1);
    let row = child(&runtime);
    assert_eq!((row.wait, row.wait_count), (None, 0), "nothing runs");
}
