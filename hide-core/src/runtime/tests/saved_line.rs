//! A waiting line read back from its file at a start of the core, over the
//! passes a start really has: the doorbell looks at the line's agent before the
//! worker has read the session again, so the turn the agent rests in is found
//! interrupted only after the first look.

use super::*;
use crate::input_queue::{InputQueueStore, Queues};
use crate::labels::overlay::LabelOverlay;
use crate::labels::store::{LabelStore, PaneRecord};
use crate::model::InputQueueState;
use hide_session::turns::{TurnMark, TurnTracker};
use serde_json::json;

const SESSION: &str = "11111111-1111-4111-8111-111111111111";
const RAW_PANE: &str = "w1:p1";

fn turns_ending(ended: &TurnMark) -> TurnTracker {
    let mut turns = TurnTracker::default();
    turns.fold(0, &TurnMark::Prompt);
    turns.fold(5, &TurnMark::Reply);
    turns.fold(10, ended);
    turns
}

/// A core started over the files of an earlier run: a line waiting for an
/// agent that rests since `rested`, whose last turn ended as `ended`.
struct Start {
    runtime: Runtime,
    pane: &'static str,
    device: bool,
    record: PaneRecord,
}

impl Start {
    /// `baseline` is the key an older Hide saved with the line: 1.5.6 its
    /// engine's count of states, and a build after it a time.
    fn over(device: bool, baseline: Option<u64>, rested: u64, ended: &TurnMark) -> Self {
        let pane = if device {
            "remote:mini:pane:w1:p1"
        } else {
            RAW_PANE
        };
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("input-queue.json");
        let mut queues = Queues::default();
        queues
            .push(
                pane,
                "claude",
                "이어서 해줘".into(),
                vec![],
                0,
                "s".into(),
                Some(rested),
                rested,
            )
            .unwrap();
        InputQueueStore::new(path.clone())
            .save_written(queues)
            .wait(Duration::from_secs(10))
            .unwrap();
        if let Some(baseline) = baseline {
            let mut file: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            file["panes"][pane]["baseline_seq"] = baseline.into();
            std::fs::write(&path, file.to_string()).unwrap();
        }

        // What the label store gives back differs: a device's record says
        // nothing of where its agent stood.
        let target = if device {
            "device:mini"
        } else {
            crate::node::TEST_NODE
        };
        let record = PaneRecord {
            owner: hide_session::label_reference_token("claude", "id", SESSION),
            turns: Some(turns_ending(ended)),
            turns_seq: Some(41),
            state_change_seq: 41,
            changed_unix_ms: rested,
            analysis_turn_start: Some(7),
            analysis_turn_end: Some(7),
            agent_status: Some(serde_json::from_value(json!("idle")).unwrap()),
            ..PaneRecord::default()
        };
        let labels = |record: Option<PaneRecord>| {
            let store = LabelStore::open(Some(root.path()), None, crate::node::TEST_NODE);
            if let Some(record) = record {
                store.save_target(target, &BTreeMap::from([(RAW_PANE.to_owned(), record)]));
                store.flush();
            }
            store.target(target).remove(RAW_PANE).unwrap()
        };
        labels(Some(record));
        let mut record = labels(None);
        record.forget_engine_state();

        let mut runtime = runtime();
        let store = InputQueueStore::new(path);
        let restored = store.restore();
        assert!(restored.waits(pane), "the line came back waiting");
        runtime.install_input_queue(store, restored);
        runtime.test_dirs.push(root);
        Self {
            runtime,
            pane,
            device,
            record,
        }
    }

    /// The worker read the session under the engine's state `seq`.
    fn read(&mut self, seq: u64, ended: &TurnMark) {
        self.record.turns = Some(turns_ending(ended));
        self.record.turns_seq = Some(seq);
        self.record.turns_at_rest = true;
        self.record.first_read_owed = false;
    }

    /// One pass of the coordinator and the doorbell's look after it.
    fn look(&mut self, status: &str, seq: u64) -> Option<InputQueueState> {
        let mut payload: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"id": "worker", "pane_id": RAW_PANE, "agent": "claude",
                "agent_status": status, "state_change_seq": seq, "cwd": "/tmp/project",
                "agent_session": {"kind": "id", "value": SESSION}}],
            "panes": [{"pane_id": RAW_PANE, "terminal_id": "t1", "cwd": "/tmp/project"}],
            "tabs": [{"workspace_id": "w1", "tab_id": "t0", "label": ""}],
            "layouts": [{"workspace_id": "w1", "tab_id": "t0", "zoomed": false,
                "area": {"x": 0, "y": 0, "width": 120, "height": 40},
                "focused_pane_id": RAW_PANE,
                "panes": [{"pane_id": RAW_PANE,
                    "rect": {"x": 0, "y": 0, "width": 120, "height": 40}}],
                "splits": []}],
        }))
        .unwrap();
        let overlay = LabelOverlay::of_records([(&RAW_PANE.to_owned(), &self.record)], true, false);
        if self.device {
            self.runtime
                .observe_device_session("mini", &mut payload, Some(&overlay));
        } else {
            let _ = self
                .runtime
                .ingest_observed_session(payload, None, None, Some(overlay));
        }
        // The worker follows the turn it is handed (`LabelWorker::observe`).
        if let Some(turn) = self.runtime.delivery_observations[self.pane].projected {
            self.record.restoring = false;
            self.record.turn_phase = Some(turn.phase);
            self.record.changed_unix_ms = turn.since.unwrap_or(self.record.changed_unix_ms);
        }
        self.runtime.send_queued_lines(unix_milliseconds());
        self.runtime
            .input_queue_snapshot(self.pane)
            .map(|queue| queue.state)
    }
}

/// The interruption an agent rests in when the core starts came before the
/// line it reads back, whenever that is learned, and one after the start still
/// pauses the line: for a line this Hide saved and an older one, on this
/// machine and on a device.
#[test]
fn a_line_read_back_at_a_start_pauses_only_for_an_interruption_after_it() {
    const WAITING: Option<InputQueueState> = Some(InputQueueState::Waiting);
    let rested = unix_milliseconds() - 60_000;
    let completed = TurnMark::Completed { turn: None };
    for device in [false, true] {
        for baseline in [Some(41), Some(rested), None] {
            let case = format!("device: {device}, baseline_seq: {baseline:?}");
            // The session read before the first look, after it, and after a
            // first look that finds the screen unread.
            for before in [None, Some(("idle", 1)), Some(("unknown", 0))] {
                let mut start = Start::over(device, baseline, rested, &TurnMark::Interrupted);
                if let Some((status, seq)) = before {
                    assert_eq!(start.look(status, seq), WAITING, "{case}, {before:?}");
                }
                start.read(1, &TurnMark::Interrupted);
                for _ in 0..2 {
                    assert_eq!(start.look("idle", 1), WAITING, "{case}, {before:?}");
                }
            }

            let mut start = Start::over(device, baseline, rested, &completed);
            assert_eq!(start.look("working", 1), WAITING, "{case}");
            start.read(2, &TurnMark::Interrupted);
            assert_eq!(
                start.look("idle", 2),
                Some(InputQueueState::Paused),
                "{case}, interrupted after the start"
            );
        }
    }
}
