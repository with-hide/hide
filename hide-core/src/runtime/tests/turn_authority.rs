//! The row and the letter doorbell read one turn: when the hook, the engine and
//! the session read disagree, what the screen shows and why a letter waits
//! come from the same decision (`agent_state::turn_projection`), while
//! whether the pane takes input stays its own gate (`docs/delivery.md`, Safe
//! intake). Each case is driven through the path the core takes in a sync
//! pass: the hook's report, the delivery observation of the engine's list, then
//! the session ingest that lays the hook's and the session read's facts.
//! The expected answers are the documented ranks (`docs/status-model.md`,
//! Where each axis comes from), not the projector's output.

use super::*;
use crate::delivery::doorbell::{Hold, Patience};
use hide_node_link::panes::HookTurn;
use hide_session::turns::{ToolTurnMark, TurnMark, TurnMode};

const PANE: &str = "w1:p1";
const NATIVE: &str = "native-1";

/// What one pane shows the engine, its hook and its session read.
struct Witnesses {
    kind: &'static str,
    engine_status: &'static str,
    hook: Option<HookTurn>,
    /// The session read's records, for the engine state the pane is in.
    session: &'static [Read],
}

#[derive(Clone, Copy)]
enum Read {
    /// A turn that ran and finished.
    Finished,
    /// A plan-mode turn that proposed a plan and finished.
    PlanProposed,
    /// An asynchronous question the agent asked and went on working past.
    AsyncQuestion,
    /// A turn that ran and was interrupted.
    Interrupted,
    /// A turn that began and has written nothing of the agent's yet.
    Begun,
    /// A turn stopped before anything of the agent's was written: Codex
    /// records it aborted with no reply, a turn that never ran.
    StoppedUnanswered,
}

fn marks(reads: &[Read]) -> Vec<TurnMark> {
    let turn = Some("turn-1".to_owned());
    reads
        .iter()
        .flat_map(|read| match read {
            Read::Finished => vec![
                TurnMark::Started {
                    turn: turn.clone(),
                    mode: TurnMode::Other,
                },
                TurnMark::Completed { turn: turn.clone() },
            ],
            Read::PlanProposed => vec![
                TurnMark::Started {
                    turn: turn.clone(),
                    mode: TurnMode::Plan,
                },
                TurnMark::Plan { turn: turn.clone() },
                TurnMark::Completed { turn: turn.clone() },
            ],
            Read::Interrupted => vec![
                TurnMark::Started {
                    turn: turn.clone(),
                    mode: TurnMode::Other,
                },
                TurnMark::Reply,
                TurnMark::Aborted { turn: turn.clone() },
            ],
            Read::Begun => vec![TurnMark::Started {
                turn: turn.clone(),
                mode: TurnMode::Other,
            }],
            Read::StoppedUnanswered => vec![
                TurnMark::Started {
                    turn: turn.clone(),
                    mode: TurnMode::Other,
                },
                TurnMark::Aborted { turn: turn.clone() },
            ],
            Read::AsyncQuestion => vec![
                TurnMark::Started {
                    turn: turn.clone(),
                    mode: TurnMode::Other,
                },
                TurnMark::Tools(vec![ToolTurnMark::AskedAsync {
                    call: "call-1".to_owned(),
                    questions: 1,
                    content: None,
                }]),
            ],
        })
        .collect()
}

/// The pane's state after one sync pass, seen by the row and the doorbell.
struct Seen {
    activity: String,
    demand: String,
    blocked: bool,
    /// The doorbell's verdict for a letter that arrived just now.
    fresh: Result<(), Hold>,
    /// The verdict for a letter that has waited out a working agent.
    waited: Result<(), Hold>,
}

/// One sync pass over `witnesses`, then an hour with no key and no change
/// of the engine's state; the runtime and the pane's agent as the ledger names it.
fn synced(witnesses: &Witnesses) -> (Runtime, crate::delivery::Actor) {
    synced_on(witnesses, None)
}

/// [`synced`] on a node whose session reader advertises `readers`, as a
/// node of another build does; `None` keeps this build's.
fn synced_on(
    witnesses: &Witnesses,
    readers: Option<hide_node_link::sessions::ReaderFeatures>,
) -> (Runtime, crate::delivery::Actor) {
    let mut runtime = runtime();
    if let Some(readers) = readers {
        let node = runtime.own_node();
        runtime.use_own_node(Arc::new(Readers { node, readers }));
    }
    if let Some(turn) = witnesses.hook {
        hook_reports(&mut runtime, witnesses.kind, turn);
    }
    let (payload, overlay) = sync_inputs(witnesses);
    // A sync pass's ingest observes the engine's list for delivery and lays the
    // facts and the turn in the same step.
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    // Nobody has typed for an hour and the engine's state is old news.
    let long_ago = unix_milliseconds() - 3_600_000;
    let observation = runtime
        .delivery_observations
        .get_mut(PANE)
        .expect("the pane is observed");
    observation.status_changed_at_unix_ms = long_ago;
    observation.last_input_at_unix_ms = long_ago - 2;
    observation.last_submit_at_unix_ms = long_ago - 1;
    observation.turn_started(long_ago);
    observation.turn_moved(long_ago);
    assert!(
        observation.projected_turn().is_some(),
        "the ingest after an observation lays its turn"
    );
    let actor = observation.actor.clone();
    (runtime, actor)
}

/// This machine's node, advertising the session readers of another build.
struct Readers {
    node: Arc<dyn crate::node_access::NodeLink>,
    readers: hide_node_link::sessions::ReaderFeatures,
}

impl crate::node_access::NodeLink for Readers {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        timeout: std::time::Duration,
    ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
        self.node.call(call, timeout)
    }

    fn reader_features(&self) -> Option<&hide_node_link::sessions::ReaderFeatures> {
        Some(&self.readers)
    }

    fn in_process(&self) -> bool {
        self.node.in_process()
    }
}

/// The pane's hook reports `turn` for `kind`'s session.
fn hook_reports(runtime: &mut Runtime, kind: &str, turn: HookTurn) {
    let report = hide_node_link::panes::HookStatusReport {
        runtime: hide_agent_adapter::adapter(kind)
            .expect("a known agent")
            .id
            .to_owned(),
        version: hide_agent_hooks::HOOK_VERSION,
        session: Some(NATIVE.to_owned()),
        turn: Some(turn),
        counts: None,
        subagents: None,
        session_start: false,
        waiting: None,
        account: None,
        refused: None,
        asked: None,
    };
    runtime
        .ingest_hook_status(crate::node::TEST_NODE, PANE, &report)
        .expect("the report is recorded");
}

/// The engine's list and the session read's overlay one sync pass reads for
/// `witnesses`, at the engine's state sequence 4.
fn sync_inputs(
    witnesses: &Witnesses,
) -> (SessionSnapshotPayload, crate::labels::overlay::LabelOverlay) {
    sync_inputs_at(witnesses, 4, false)
}

/// The same at the engine's state `seq`; `unrecorded` says the read under it
/// found no session file, which no read had found before (`read_no_record`).
fn sync_inputs_at(
    witnesses: &Witnesses,
    seq: u64,
    unrecorded: bool,
) -> (SessionSnapshotPayload, crate::labels::overlay::LabelOverlay) {
    sync_inputs_read_at(witnesses, seq, seq, unrecorded)
}

/// The same, with the session read made under the engine's earlier state
/// `read_seq`: the read of `seq` is still to land.
fn sync_inputs_read_at(
    witnesses: &Witnesses,
    seq: u64,
    read_seq: u64,
    unrecorded: bool,
) -> (SessionSnapshotPayload, crate::labels::overlay::LabelOverlay) {
    sync_inputs_of(
        witnesses,
        seq,
        read_record(witnesses, seq, read_seq, unrecorded),
    )
}

/// What the label worker keeps of the session read made under the engine's
/// state `read_seq`, with the engine now at `seq`. A read of the state the
/// engine is in is made now, after every stop the hook reported so far, and
/// has answered; one of an earlier state is still to be followed by it.
fn read_record(
    witnesses: &Witnesses,
    seq: u64,
    read_seq: u64,
    unrecorded: bool,
) -> crate::labels::store::PaneRecord {
    let mut turns = hide_session::turns::TurnTracker::default();
    for (offset, mark) in marks(witnesses.session).iter().enumerate() {
        turns.fold(offset as u64 * 10, mark);
    }
    let owner = hide_session::label_reference_token(witnesses.kind, "id", NATIVE);
    crate::labels::store::PaneRecord {
        unrecorded: unrecorded.then(|| (owner.clone().expect("a reference"), read_seq)),
        owner,
        turns: Some(turns),
        turns_seq: Some(read_seq),
        turns_at_rest: read_seq == seq && matches!(witnesses.engine_status, "idle" | "done"),
        read_answered: if read_seq == seq {
            crate::read_order::next()
        } else {
            0
        },
        ..Default::default()
    }
}

/// The engine's list at `seq` and the overlay of what the worker keeps in
/// `record`.
fn sync_inputs_of(
    witnesses: &Witnesses,
    seq: u64,
    record: crate::labels::store::PaneRecord,
) -> (SessionSnapshotPayload, crate::labels::overlay::LabelOverlay) {
    let overlay = crate::labels::overlay::LabelOverlay::of_records(
        [(&PANE.to_owned(), &record)],
        true,
        false,
    );
    let engine_session = serde_json::json!({
        "agents": [{
            "id": "agent-1", "pane_id": PANE, "agent": witnesses.kind,
            "agent_status": witnesses.engine_status, "state_change_seq": seq,
            "cwd": "/fixture", "workspace_label": "Fixture",
            "agent_session": {"kind": "id", "value": NATIVE},
            "lineage_session": "lineage-1",
        }],
        "panes": [{"pane_id": PANE, "cwd": "/fixture", "tokens": {}}],
        "tabs": [{"workspace_id": "w1", "tab_id": "t0", "label": ""}],
        "layouts": [{
            "workspace_id": "w1", "tab_id": "t0", "zoomed": false,
            "area": {"x": 0, "y": 0, "width": 80, "height": 24},
            "focused_pane_id": PANE,
            "panes": [{"pane_id": PANE, "rect": {"x": 0, "y": 0, "width": 80, "height": 24}}],
            "splits": [],
        }],
    });
    (
        crate::sidebar::owned_label_fixture(engine_session).expect("session payload"),
        overlay,
    )
}

/// The doorbell's verdict at `now` for a letter that arrived at `arrived`.
fn verdict(
    runtime: &Runtime,
    actor: &crate::delivery::Actor,
    arrived_at_unix_ms: u64,
    now: u64,
) -> Result<(), Hold> {
    verdict_with(runtime, actor, arrived_at_unix_ms, now, (false, false))
}

/// The verdict for a letter sent with `(now, forced)`.
fn verdict_with(
    runtime: &Runtime,
    actor: &crate::delivery::Actor,
    arrived_at_unix_ms: u64,
    now: u64,
    (due, forced): (bool, bool),
) -> Result<(), Hold> {
    runtime
        .delivery_bell_verdict(
            actor,
            Patience {
                arrived_at_unix_ms,
                now: due,
                forced,
            },
            now,
        )
        .map(|_| ())
}

fn pass(witnesses: &Witnesses) -> Seen {
    let (runtime, actor) = synced(witnesses);
    let now = unix_milliseconds();
    let fresh = verdict(&runtime, &actor, now, now);
    let waited = verdict(&runtime, &actor, now - 3_600_000, now);
    let row = runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|row| row.pane_id == PANE)
        .expect("the agent is a row");
    Seen {
        activity: row.activity.clone(),
        demand: row.demand.clone(),
        blocked: row.blocked,
        fresh,
        waited,
    }
}

/// Mission-23 disagreement 1: the hook says the turn ended while the engine still
/// reads the screen as working. The row is stopped, so a letter is rung at
/// rest instead of waiting out five minutes of work the engine no longer does.
#[test]
fn a_turn_the_hook_ended_while_the_engine_reads_work_is_stopped_and_rings_at_rest() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "working",
        hook: Some(HookTurn::Done),
        session: &[Read::Finished],
    });
    assert_eq!(seen.activity, "stopped");
    assert_eq!(seen.fresh, Ok(()));
}

/// Mission-23 disagreement 2 (#348): the hook's turn runs while the engine reads
/// a quiet screen. The row works, and a letter waits for the mid-turn wait
/// rather than being rung as if the agent rested.
#[test]
fn a_hook_turn_the_engine_reads_as_a_stop_works_and_holds_a_fresh_letter_as_working() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "idle",
        hook: Some(HookTurn::Working),
        session: &[Read::Finished],
    });
    assert_eq!(seen.activity, "working");
    assert_eq!(seen.fresh, Err(Hold::Working));
    assert_eq!(seen.waited, Ok(()), "the mid-turn wait is over");
}

/// Mission-23 disagreement 3: a hook that reported the turn outranks
/// the engine's blocked prompt on the screen, yet the engine refuses input there, so
/// the letter waits on the engine's readiness, named apart from the turn.
#[test]
fn the_engine_blocked_under_a_reported_turn_shows_no_approval_and_holds_as_not_ready() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "blocked",
        hook: Some(HookTurn::Done),
        session: &[Read::Finished],
    });
    assert_eq!((seen.activity.as_str(), seen.blocked), ("stopped", false));
    assert_eq!(seen.fresh, Err(Hold::NotReady));
}

/// With no hook turn, the engine's blocked prompt is the approval on both sides.
#[test]
fn the_engine_blocked_with_no_hook_turn_is_an_approval_on_the_row_and_for_the_letter() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "blocked",
        hook: None,
        session: &[Read::Finished],
    });
    assert_eq!((seen.demand.as_str(), seen.blocked), ("approval", true));
    assert_eq!(seen.waited, Err(Hold::Blocked));
}

/// The hook's permission wait outranks the engine's stop on both sides.
#[test]
fn a_hook_permission_wait_the_engine_reads_as_a_stop_is_an_approval_on_both_sides() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "idle",
        hook: Some(HookTurn::Waiting),
        session: &[Read::Finished],
    });
    assert_eq!((seen.demand.as_str(), seen.blocked), ("approval", true));
    assert_eq!(seen.waited, Err(Hold::Blocked));
}

/// A question the agent asked and worked past stays the operator's on the
/// row, and the letter waits for it, whatever the hook and the engine say of the
/// work.
#[test]
fn an_open_async_question_under_a_working_hook_is_a_question_and_holds_the_letter() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "working",
        hook: Some(HookTurn::Working),
        session: &[Read::AsyncQuestion],
    });
    assert_eq!(
        (seen.activity.as_str(), seen.demand.as_str()),
        ("working", "question")
    );
    assert_eq!(seen.waited, Err(Hold::AwaitingOperator));
}

/// Mission-23 disagreement 4: a plan approval read from how the last turn
/// ended is over once the hook says the agent works again; the row shows no
/// approval and the letter follows the work.
#[test]
fn a_plan_approval_read_under_a_working_hook_is_over_on_both_sides() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "done",
        hook: Some(HookTurn::Working),
        session: &[Read::PlanProposed],
    });
    assert_eq!((seen.activity.as_str(), seen.blocked), ("working", false));
    assert_eq!(seen.fresh, Err(Hold::Working));
    // With no hook turn, the same read holds both.
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "done",
        hook: None,
        session: &[Read::PlanProposed],
    });
    assert!(seen.blocked);
    assert_eq!(seen.waited, Err(Hold::AwaitingOperator));
}

/// Disagreement 1 rings a pane the engine still reads as working, so the gates
/// that keep the operator's composer whole are the engine's and Hide's own
/// clocks, never the turn: a key routed since the last submission and since
/// the engine's start of work holds the letter as a draft, a change of the engine's
/// state within the quiet period holds it as quiet, and a kind that takes
/// letters at its tools is not rung while the engine reads work, since the engine
/// reads Grok's plan review as work.
#[test]
fn a_stop_the_hook_reports_under_the_engine_s_work_still_keeps_the_draft_quiet_and_tool_gates() {
    let witnesses = Witnesses {
        kind: "codex",
        engine_status: "working",
        hook: Some(HookTurn::Done),
        session: &[Read::Finished],
    };
    let now = unix_milliseconds();
    let (mut runtime, actor) = synced(&witnesses);
    runtime
        .delivery_observations
        .get_mut(PANE)
        .unwrap()
        .last_input_at_unix_ms = now - 60_000;
    assert_eq!(verdict(&runtime, &actor, now, now), Err(Hold::Draft));
    let (mut runtime, actor) = synced(&witnesses);
    runtime
        .delivery_observations
        .get_mut(PANE)
        .unwrap()
        .status_changed_at_unix_ms = now - 5_000;
    assert_eq!(verdict(&runtime, &actor, now, now), Err(Hold::Quiet));
    let (runtime, actor) = synced(&Witnesses {
        kind: "grok",
        ..witnesses
    });
    assert_eq!(verdict(&runtime, &actor, now, now), Err(Hold::Working));
}

/// The turn the core decides stands only for the engine state it was laid
/// under, and the pass that observes a newer state lays its turn in the same
/// step: the letter never meets that observation without a turn
/// (`turn_unprojected`), and what holds it then is the session read, which
/// has not read the new state yet.
#[test]
fn a_newer_state_is_observed_and_laid_in_one_step() {
    let (mut runtime, actor) = synced(&Witnesses {
        kind: "codex",
        engine_status: "idle",
        hook: None,
        session: &[],
    });
    let now = unix_milliseconds();
    let engine_session: SessionSnapshotPayload =
        crate::sidebar::owned_label_fixture(serde_json::json!({
            "agents": [{
                "id": "agent-1", "pane_id": PANE, "agent": "codex",
                "agent_status": "idle", "state_change_seq": 5,
                "cwd": "/fixture", "workspace_label": "Fixture",
                "agent_session": {"kind": "id", "value": NATIVE},
                "lineage_session": "lineage-1",
            }],
            "panes": [{"pane_id": PANE, "cwd": "/fixture", "tokens": {}}],
            "tabs": [{"workspace_id": "w1", "tab_id": "t0", "label": ""}],
            "layouts": [{
                "workspace_id": "w1", "tab_id": "t0", "zoomed": false,
                "area": {"x": 0, "y": 0, "width": 80, "height": 24},
                "focused_pane_id": PANE,
                "panes": [{"pane_id": PANE, "rect": {"x": 0, "y": 0, "width": 80, "height": 24}}],
                "splits": [],
            }],
        }))
        .unwrap();
    let _ = runtime.ingest_observed_session(engine_session, None, None, None);
    // The turn is laid with the observation; what holds now is the session
    // read, which has not read the new state.
    assert_eq!(
        verdict(&runtime, &actor, now, now),
        Err(Hold::SessionUnread)
    );
}

/// An agent whose screen the engine has not read yet (`unknown`: a pane just
/// started, or restored until its holder reads the screen again) is still
/// observed, so its own commands (`hide inbox`) answer from its pane.
#[test]
fn an_agent_whose_screen_reads_unknown_is_observed() {
    let (_, actor) = synced(&Witnesses {
        kind: "omp",
        engine_status: "unknown",
        hook: None,
        session: &[],
    });
    assert_eq!(actor.pane_id, PANE);
}

/// Codex reports its own interrupt (`Interrupt`, the hook's idle) before
/// the session read of the stop lands, and that read finds the turn aborted
/// with nothing of the agent's in it, a turn that never ran. In the live check
/// of #3298 the row's end said interrupted, then never ran, from one stop. The
/// end waits for the read made after the stop: none, then never ran.
#[test]
fn a_stop_the_agent_s_hook_reports_ends_once_when_its_read_lands() {
    use crate::model::{TurnEnd, TurnPhase};
    let working = Witnesses {
        kind: "codex",
        engine_status: "working",
        hook: Some(HookTurn::Working),
        session: &[Read::Begun],
    };
    let (mut runtime, _) = synced(&working);
    assert_eq!(shown_turn(&runtime).phase, TurnPhase::Working);
    hook_reports(&mut runtime, "codex", HookTurn::Idle);
    let stopped = Witnesses {
        engine_status: "idle",
        ..working
    };
    let (payload, overlay) = sync_inputs_read_at(&stopped, 5, 4, false);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    let before_read = shown_turn(&runtime);
    assert_eq!(
        (before_read.phase, before_read.ended),
        (TurnPhase::Working, None),
        "the stop's read is still to land"
    );
    ingest_at(
        &mut runtime,
        &Witnesses {
            session: &[Read::StoppedUnanswered],
            ..stopped
        },
        5,
        false,
    );
    assert_eq!(shown_turn(&runtime).ended, Some(TurnEnd::NeverRan));
}

/// Review of #3298, verify F1: Claude Code's `Stop` reaches the core before
/// the session read that says the turn goes on to wait on its background
/// shell or its children. Said finished in that gap, the turn's one notice
/// went out before the wait, and a parent counting the child read it at
/// rest. Until a read made after the stop lands the turn still works: no
/// end, no Done group and no notice key; the read then settles it.
#[test]
fn a_stop_the_agent_s_hook_reports_is_no_finish_until_its_read_lands() {
    use crate::model::{TurnEnd, TurnPhase};
    let working = Witnesses {
        kind: "claude",
        engine_status: "working",
        hook: Some(HookTurn::Working),
        session: &[Read::Begun],
    };
    let (mut runtime, _) = synced(&working);
    hook_reports(&mut runtime, "claude", HookTurn::Done);
    let stopped = Witnesses {
        engine_status: "idle",
        ..working
    };
    let (payload, overlay) = sync_inputs_read_at(&stopped, 5, 4, false);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    let row = |runtime: &Runtime| {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == PANE)
            .expect("the agent is a row")
            .clone()
    };
    let gap = row(&runtime);
    assert_eq!((gap.turn.phase, gap.turn.ended), (TurnPhase::Working, None));
    assert!(gap.group != "done" && gap.state.ask_keys.is_empty());
    // Live (verify round 2), the stop reached the core before the engine's
    // state moved, and the session was last read under that same state while
    // the turn worked: that read is no read of the stop either.
    let (mut same_state, _) = synced(&working);
    hook_reports(&mut same_state, "claude", HookTurn::Done);
    ingest_at(&mut same_state, &working, 4, false);
    let unmoved = row(&same_state);
    assert_eq!(
        (unmoved.turn.phase, unmoved.turn.ended),
        (TurnPhase::Working, None)
    );
    assert!(unmoved.group != "done" && unmoved.state.ask_keys.is_empty());
    // The engine reads the agent at rest; until the read it asks for lands,
    // the stop is still unread, and that read settles it.
    let (payload, overlay) = sync_inputs_read_at(&stopped, 5, 4, false);
    let _ = same_state.ingest_observed_session(payload, None, None, Some(overlay));
    assert_eq!(row(&same_state).turn.phase, TurnPhase::Working);
    ingest_at(
        &mut same_state,
        &Witnesses {
            session: &[Read::Finished],
            ..stopped
        },
        5,
        false,
    );
    let settled = row(&same_state);
    assert_eq!(
        (
            settled.turn.phase,
            settled.turn.ended,
            settled.group.as_str()
        ),
        (TurnPhase::Resting, Some(TurnEnd::Done), "done")
    );
    ingest_at(
        &mut runtime,
        &Witnesses {
            session: &[Read::Finished],
            ..stopped
        },
        5,
        false,
    );
    let read = row(&runtime);
    assert_eq!(
        (read.turn.phase, read.turn.ended),
        (TurnPhase::Resting, Some(TurnEnd::Done))
    );
    assert_eq!(read.group, "done");
    let finished = |row: &crate::model::SidebarAgentSnapshot| {
        row.state
            .ask_keys
            .iter()
            .filter(|key| key.starts_with("done:"))
            .count()
    };
    assert_eq!(finished(&read), 1, "one finished notice, after the read");
    assert_eq!(finished(&settled), 1);
}

/// Verify rounds 3 and 4 of #3298: a short Claude Code turn starts a
/// background shell and stops before any read of its own lands, so the read
/// that stands is the last turn's, made at rest. That read says nothing of
/// this turn, and the engine may not have moved yet when the stop arrives: the
/// stop is held until a read that started after it answers, so no finished
/// notice goes out before the wait, and that read settles it, whatever it
/// holds.
#[test]
fn a_stop_before_any_read_of_its_turn_waits_for_that_read() {
    use crate::model::{TurnEnd, TurnPhase};
    let rested = Witnesses {
        kind: "claude",
        engine_status: "idle",
        hook: Some(HookTurn::Done),
        session: &[Read::Finished],
    };
    let row = |runtime: &Runtime| {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == PANE)
            .expect("the agent is a row")
            .clone()
    };
    let notices = |row: &crate::model::SidebarAgentSnapshot| {
        row.state
            .ask_keys
            .iter()
            .filter(|key| key.starts_with("done:"))
            .count()
    };
    // The last turn's read, made at rest under the engine's state 4, before
    // the turn that follows began.
    let last_turn = read_record(&rested, 4, 4, false);
    assert!(last_turn.turns_at_rest);

    // The engine moves to the turn's states, and the stop is held until the
    // read the stop asked for lands.
    let (mut runtime, _) = synced(&rested);
    hook_reports(&mut runtime, "claude", HookTurn::Working);
    let working = Witnesses {
        engine_status: "working",
        hook: Some(HookTurn::Working),
        ..rested
    };
    let (payload, overlay) = sync_inputs_of(&working, 5, last_turn.clone());
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    assert_eq!(row(&runtime).turn.phase, TurnPhase::Working);
    hook_reports(&mut runtime, "claude", HookTurn::Done);
    let (payload, overlay) = sync_inputs_of(&rested, 6, last_turn.clone());
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    let held = row(&runtime);
    assert_eq!(
        (held.turn.phase, held.turn.ended),
        (TurnPhase::Working, None)
    );
    assert_eq!(notices(&held), 0, "no finished notice before the read");
    ingest_at(&mut runtime, &rested, 6, false);
    let settled = row(&runtime);
    assert_eq!(
        (
            settled.turn.phase,
            settled.turn.ended,
            settled.group.as_str()
        ),
        (TurnPhase::Resting, Some(TurnEnd::Done), "done")
    );
    assert_eq!(notices(&settled), 1);
    // Review of #3298 round 4: the engine moves on with the read still the
    // last one that answered: the stop it answered stays read, so the row
    // stays at rest, the same turn, announced once.
    let read = read_record(&rested, 6, 6, false);
    let (payload, overlay) = sync_inputs_of(&rested, 7, read);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    let moved = row(&runtime);
    assert_eq!(
        (moved.turn.phase, moved.turn.number),
        (TurnPhase::Resting, settled.turn.number)
    );
    assert_eq!(notices(&moved), 1);

    // Verify round 4, live: the stop reaches the core while the engine still
    // reads the state the last read was made under, and the read of the stop
    // lands only after the engine moves. The hook's word does not stand in
    // the gap: it is a stop whose read is still to come.
    let (mut runtime, _) = synced(&rested);
    hook_reports(&mut runtime, "claude", HookTurn::Working);
    let (payload, overlay) = sync_inputs_of(&rested, 4, last_turn.clone());
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    assert_eq!(row(&runtime).turn.phase, TurnPhase::Working);
    hook_reports(&mut runtime, "claude", HookTurn::Done);
    let (payload, overlay) = sync_inputs_of(&rested, 4, last_turn.clone());
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    let unmoved = row(&runtime);
    assert_eq!(
        (unmoved.turn.phase, unmoved.turn.ended),
        (TurnPhase::Working, None)
    );
    assert_eq!(notices(&unmoved), 0, "no finished notice before the read");
    let (payload, overlay) = sync_inputs_of(&rested, 5, last_turn);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    let engine_moved = row(&runtime);
    assert_eq!(engine_moved.turn.phase, TurnPhase::Working);
    assert_eq!(notices(&engine_moved), 0);
    ingest_at(&mut runtime, &rested, 5, false);
    let landed = row(&runtime);
    assert_eq!(
        (landed.turn.phase, landed.turn.ended),
        (TurnPhase::Resting, Some(TurnEnd::Done))
    );
    assert_eq!(notices(&landed), 1);
}

/// Review of #3298, round 3: the read a stop asks for can fail (unavailable,
/// pending, refused, its retries spent), and a failed read takes every fact
/// of the read with it. The hold the read gave the stop ends with it: the
/// row rests as the hook says, once, instead of working until a later read
/// lands, which for a refusal that does not clear is never.
#[test]
fn a_stop_whose_read_failed_rests_as_the_hook_says() {
    use crate::model::{TurnEnd, TurnPhase};
    let working = Witnesses {
        kind: "claude",
        engine_status: "working",
        hook: Some(HookTurn::Working),
        session: &[Read::Begun],
    };
    let (mut runtime, _) = synced(&working);
    hook_reports(&mut runtime, "claude", HookTurn::Done);
    let stopped = Witnesses {
        engine_status: "idle",
        ..working
    };
    let row = |runtime: &Runtime| {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == PANE)
            .expect("the agent is a row")
            .clone()
    };
    // The read made while the turn worked still stands: it holds the stop.
    let (payload, overlay) = sync_inputs_read_at(&stopped, 5, 4, false);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    assert_eq!(row(&runtime).turn.phase, TurnPhase::Working);
    // The read the stop asked for failed: the worker took the read's standing
    // away and kept what it had read (`labels::worker`, `invalidate_turn_read`).
    let mut record = read_record(&stopped, 5, 4, false);
    record.turns_seq = None;
    record.read_answered = crate::read_order::next();
    let (payload, overlay) = sync_inputs_of(&stopped, 5, record);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    let rested = row(&runtime);
    assert_eq!(
        (rested.turn.phase, rested.turn.ended, rested.group.as_str()),
        (TurnPhase::Resting, Some(TurnEnd::Done), "done")
    );
    assert_eq!(
        rested
            .state
            .ask_keys
            .iter()
            .filter(|key| key.starts_with("done:"))
            .count(),
        1
    );
}

/// A node of an older build reads no turn for an agent whose session reader
/// came later (Pi's, protocol 24): the operator's line to that pane is never
/// held for a read its node cannot make, while this build's node reads the
/// turn and holds it until the read lands. (A letter's bell does not ring
/// for Pi at all, so the line the input queue sends is where it shows.)
#[test]
fn a_line_is_held_for_a_turn_read_only_where_the_pane_s_node_reads_turns() {
    let witnesses = Witnesses {
        kind: "pi",
        engine_status: "idle",
        hook: None,
        session: &[],
    };
    // The engine's state moves on, and the read of the new state is still
    // to land.
    let unread = |runtime: &mut Runtime| {
        let (payload, overlay) = sync_inputs_read_at(&witnesses, 5, 4, false);
        let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
        crate::delivery::doorbell::judge_operator(
            runtime
                .delivery_observations
                .get(PANE)
                .expect("the pane is observed"),
        )
    };
    let (mut runtime, _) = synced(&witnesses);
    assert_eq!(unread(&mut runtime), Err(Hold::SessionUnread));
    let (mut runtime, _) = synced_on(
        &witnesses,
        Some(hide_node_link::sessions::ReaderFeatures::protocol24()),
    );
    assert_eq!(unread(&mut runtime), Ok(()));
}

/// Review of #1954, P1: a question read in a sync pass while the engine's state
/// and sequence stay the same must not ring on the turn the previous pass
/// laid, which had no question. The pass that read it observes the pane and
/// lays the question's turn in one step, so no letter, a due and a forced
/// one too, meets that observation with the last turn; another ingest of the
/// same payload with the overlay the runtime held before (an editor's close
/// status) observes and lays nothing; and once the pass commits, the row
/// shows the question and the letter waits for the operator.
#[test]
fn a_question_read_under_an_unchanged_engine_state_never_rings_on_the_last_turn() {
    let settled = Witnesses {
        kind: "codex",
        engine_status: "idle",
        hook: None,
        session: &[Read::Finished],
    };
    let (mut runtime, actor) = synced(&settled);
    let now = unix_milliseconds();
    let long_ago = now - 3_600_000;
    assert_eq!(verdict(&runtime, &actor, long_ago, now), Ok(()));
    let asking = Witnesses {
        session: &[Read::AsyncQuestion],
        ..settled
    };
    let (payload, overlay) = sync_inputs(&asking);
    // Another ingest of the same payload, with the overlay of the pass
    // before, which reads no question: it observes and certifies nothing.
    let last = runtime.delivery_observations[PANE].clone();
    runtime.ingest_session(Ok(payload.clone()));
    let observation = &runtime.delivery_observations[PANE];
    assert_eq!(observation.observed_generation, last.observed_generation);
    assert_eq!(observation.projected, last.projected);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    // The engine's state and sequence did not move: only the pass's own turn
    // shows the question.
    let observation = &runtime.delivery_observations[PANE];
    assert_eq!(
        (observation.status.clone(), observation.state_change_seq),
        ("idle".into(), Some(4))
    );
    let row = runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|row| row.pane_id == PANE)
        .expect("the agent is a row");
    assert_eq!(row.demand, "question");
    for letter in [(false, false), (true, false), (true, true)] {
        assert_eq!(
            verdict_with(&runtime, &actor, long_ago, now, letter),
            Err(Hold::AwaitingOperator),
            "{letter:?}"
        );
    }
}

/// mission-115, one turn per agent: the conversation drew Claude Code working
/// by its hook while its screen read it at rest, and ■ answered that there
/// was nothing to stop, so the screen stayed showing a turn no one could
/// stop. The screen's refusal, looked at last before the keys, is a fact the
/// turn takes for that engine state: the row rests, and the core refuses ■
/// as the screen did, until the engine's state moves.
#[test]
fn a_stop_the_screen_refused_at_rest_ends_the_turn_the_row_showed_working() {
    use crate::model::TurnPhase;
    use crate::operator_input::Unwritten;
    let witnesses = Witnesses {
        kind: "claude",
        engine_status: "idle",
        hook: Some(HookTurn::Working),
        session: &[],
    };
    let (mut runtime, _) = synced(&witnesses);
    let phase = |runtime: &Runtime| {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == PANE)
            .map(|row| row.turn.phase)
    };
    assert_eq!(phase(&runtime), Some(TurnPhase::Working));
    assert_eq!(
        runtime.interrupt_step(PANE, crate::InterruptStep::Ready),
        Ok(Vec::new())
    );
    runtime
        .interrupt_step(
            PANE,
            crate::InterruptStep::Answered {
                written: Err(Unwritten::Busy("agent_not_working")),
            },
        )
        .expect("the answer is taken");
    let (payload, overlay) = sync_inputs(&witnesses);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    assert_eq!(phase(&runtime), Some(TurnPhase::Resting));
    assert_eq!(
        runtime.interrupt_step(PANE, crate::InterruptStep::Ready),
        Err("agent_not_working")
    );
}

/// One more sync pass over `witnesses` at the engine's state `seq`.
fn ingest_at(runtime: &mut Runtime, witnesses: &Witnesses, seq: u64, unrecorded: bool) {
    let (payload, overlay) = sync_inputs_at(witnesses, seq, unrecorded);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
}

/// The pane's row's turn as the last pass published it.
fn shown_turn(runtime: &Runtime) -> crate::model::AgentTurnSnapshot {
    runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|row| row.pane_id == PANE)
        .expect("the agent is a row")
        .turn
}

/// Review round 1 (turn-one): the core held a working state (4) when ■ went,
/// and the engine refused at its own later state (5), already idle. The
/// refusal holds over that later state, where the hook still reports the
/// turn running, so the row is not left working with nothing to stop; the
/// next state that reads the agent working is a new turn.
#[test]
fn a_stop_refused_at_a_later_state_than_the_core_held_still_rests_the_turn() {
    use crate::model::TurnPhase;
    use crate::operator_input::Unwritten;
    let working = Witnesses {
        kind: "claude",
        engine_status: "working",
        hook: Some(HookTurn::Working),
        session: &[],
    };
    let (mut runtime, _) = synced(&working);
    assert_eq!(shown_turn(&runtime).phase, TurnPhase::Working);
    assert_eq!(
        runtime.interrupt_step(PANE, crate::InterruptStep::Ready),
        Ok(Vec::new())
    );
    runtime
        .interrupt_step(
            PANE,
            crate::InterruptStep::Answered {
                written: Err(Unwritten::Busy("agent_not_working")),
            },
        )
        .expect("the answer is taken");
    let idle = Witnesses {
        engine_status: "idle",
        ..working
    };
    ingest_at(&mut runtime, &idle, 5, false);
    assert_eq!(shown_turn(&runtime).phase, TurnPhase::Resting);
    assert_eq!(
        runtime.interrupt_step(PANE, crate::InterruptStep::Ready),
        Err("agent_not_working")
    );
    ingest_at(&mut runtime, &working, 6, false);
    let again = shown_turn(&runtime);
    assert_eq!(again.phase, TurnPhase::Working);
    assert!(
        again.started_at_unix_ms.is_some(),
        "a new turn the core saw begin"
    );
}

/// Review round 1 (turn-one): the hook reports the turn running while the
/// engine reads a blocked prompt. The core's stop permission reads the turn
/// (working), not the engine's word, so ■ reaches the screen's last look;
/// the screen's refusal as asking comes back as the turn's, and the next ■
/// is refused as asking.
#[test]
fn a_stop_reads_the_turn_and_the_screen_s_asking_comes_back_as_its_phase() {
    use crate::model::TurnPhase;
    use crate::operator_input::Unwritten;
    let witnesses = Witnesses {
        kind: "claude",
        engine_status: "blocked",
        hook: Some(HookTurn::Working),
        session: &[],
    };
    let (mut runtime, _) = synced(&witnesses);
    assert_eq!(shown_turn(&runtime).phase, TurnPhase::Working);
    assert_eq!(
        runtime.interrupt_step(PANE, crate::InterruptStep::Ready),
        Ok(Vec::new())
    );
    runtime
        .interrupt_step(
            PANE,
            crate::InterruptStep::Answered {
                written: Err(Unwritten::Busy("agent_asking")),
            },
        )
        .expect("the answer is taken");
    ingest_at(&mut runtime, &witnesses, 4, false);
    assert_eq!(shown_turn(&runtime).phase, TurnPhase::Asking);
    assert_eq!(
        runtime.interrupt_step(PANE, crate::InterruptStep::Ready),
        Err("agent_asking")
    );
}

/// Review round 1 (turn-one): a Claude Code turn its prompt hook reported,
/// cancelled before its first output. The read under the engine's rest finds
/// no session file, which no read ever found; the hook facts end the turn as
/// `idle` on that read (`agent_hooks::facts`), and the turn still ended as
/// never ran, not interrupted.
#[test]
fn a_hooked_turn_cancelled_before_its_first_output_ended_as_never_ran() {
    use crate::model::{TurnEnd, TurnPhase};
    let working = Witnesses {
        kind: "claude",
        engine_status: "working",
        hook: Some(HookTurn::Working),
        session: &[],
    };
    let (mut runtime, _) = synced(&working);
    assert_eq!(shown_turn(&runtime).phase, TurnPhase::Working);
    let idle = Witnesses {
        engine_status: "idle",
        ..working
    };
    ingest_at(&mut runtime, &idle, 5, true);
    let ended = shown_turn(&runtime);
    assert_eq!(
        (ended.phase, ended.ended),
        (TurnPhase::Resting, Some(TurnEnd::NeverRan))
    );
}

/// Review round 1 (turn-one): a turn that rests waiting (here on a
/// background task, as the published row settled it) and works again is the
/// same turn and keeps its start (ADR 0064); one that rested without waiting
/// starts anew. The turn here was already running when the core first saw
/// the pane, so it has no start the core saw, and going on after the wait
/// keeps that rather than taking the pass's time.
#[test]
fn a_turn_that_works_again_after_a_wait_keeps_its_start() {
    use crate::model::TurnPhase;
    let at = |status: &'static str| Witnesses {
        kind: "codex",
        engine_status: status,
        hook: None,
        session: &[],
    };
    let (mut runtime, _) = synced(&at("working"));
    assert_eq!(shown_turn(&runtime).phase, TurnPhase::Working);
    assert_eq!(shown_turn(&runtime).started_at_unix_ms, None);
    ingest_at(&mut runtime, &at("idle"), 5, false);
    // The rows the pass published settle the rest as a wait
    // (`agent_turn::settle`, tested beside it).
    for row in &mut runtime.snapshot.navigator.agents {
        row.turn.phase = TurnPhase::Waiting;
    }
    ingest_at(&mut runtime, &at("working"), 6, false);
    let after_wait = shown_turn(&runtime);
    assert_eq!(
        (after_wait.phase, after_wait.started_at_unix_ms),
        (TurnPhase::Working, None)
    );
    ingest_at(&mut runtime, &at("idle"), 7, false);
    ingest_at(&mut runtime, &at("working"), 8, false);
    assert!(
        shown_turn(&runtime).started_at_unix_ms.is_some(),
        "a rest that did not wait ends the turn, and the next one starts in the core's sight"
    );
}

/// mission-115 turn-readers, rows 1 and 2: a letter reads the turn the row
/// shows, for Claude Code and Codex alike. The hook says the turn runs while
/// the screen reads the agent at rest: the row works and the letter waits as
/// working. Once ■ finds the screen at rest, the turn rests on the row, and
/// the letter rings at rest rather than waiting out work no one does.
#[test]
fn a_letter_waits_while_the_turn_works_and_rings_once_it_rests_as_the_row_shows() {
    use crate::model::TurnPhase;
    use crate::operator_input::Unwritten;
    for kind in ["claude", "codex"] {
        let witnesses = Witnesses {
            kind,
            engine_status: "idle",
            hook: Some(HookTurn::Working),
            session: &[],
        };
        let (mut runtime, actor) = synced(&witnesses);
        let arrived = unix_milliseconds();
        assert_eq!(shown_turn(&runtime).phase, TurnPhase::Working, "{kind}");
        assert_eq!(
            verdict(&runtime, &actor, arrived, arrived),
            Err(Hold::Working),
            "{kind}"
        );
        assert_eq!(
            runtime.interrupt_step(PANE, crate::InterruptStep::Ready),
            Ok(Vec::new()),
            "{kind}"
        );
        runtime
            .interrupt_step(
                PANE,
                crate::InterruptStep::Answered {
                    written: Err(Unwritten::Busy("agent_not_working")),
                },
            )
            .expect("the answer is taken");
        ingest_at(&mut runtime, &witnesses, 4, false);
        assert_eq!(shown_turn(&runtime).phase, TurnPhase::Resting, "{kind}");
        let quiet = unix_milliseconds() + crate::delivery::INPUT_QUIET_MS;
        assert_eq!(verdict(&runtime, &actor, arrived, quiet), Ok(()), "{kind}");
    }
}

/// mission-115 turn-readers, row 8 (the agent journey's letter scene): the
/// prompt hide typed is taken by the turn it started, so once that turn
/// rests the input line holds no draft and a letter rings. The draft clock
/// reads the start of the latest turn, which a rest keeps, never only the
/// running turn's.
#[test]
fn a_prompt_the_last_turn_took_is_no_draft_once_the_turn_rests() {
    use crate::model::TurnPhase;
    for kind in ["claude", "codex"] {
        let at = |status: &'static str, session: &'static [Read]| Witnesses {
            kind,
            engine_status: status,
            hook: None,
            session,
        };
        let mut runtime = runtime();
        ingest_at(&mut runtime, &at("idle", &[Read::Finished]), 4, false);
        let typed = unix_milliseconds() - 1;
        let observation = runtime.delivery_observations.get_mut(PANE).unwrap();
        observation.last_input_at_unix_ms = typed;
        let actor = observation.actor.clone();
        ingest_at(&mut runtime, &at("working", &[]), 5, false);
        assert_eq!(shown_turn(&runtime).phase, TurnPhase::Working, "{kind}");
        ingest_at(&mut runtime, &at("idle", &[Read::Finished]), 6, false);
        assert_eq!(shown_turn(&runtime).phase, TurnPhase::Resting, "{kind}");
        let observation = &runtime.delivery_observations[PANE];
        assert!(!observation.unsent_draft(), "{kind}");
        let quiet = unix_milliseconds() + crate::delivery::INPUT_QUIET_MS;
        assert_eq!(verdict(&runtime, &actor, typed, quiet), Ok(()), "{kind}");
    }
}

/// mission-115 turn-readers, row 3: the finished notice reads how the turn
/// ended. A turn the agent's session says was interrupted is no finished
/// turn, whatever the screen says, so the row stands in no Done group and
/// says no finished notice; a turn that finished does, keyed by its number,
/// so the notice is said once for that turn (`push::Transitions`).
#[test]
fn only_a_turn_that_ended_done_is_finished_and_it_is_keyed_by_its_number() {
    for kind in ["claude", "codex"] {
        let at = |status: &'static str, session: &'static [Read]| Witnesses {
            kind,
            engine_status: status,
            hook: None,
            session,
        };
        let row = |runtime: &Runtime| {
            runtime
                .snapshot
                .navigator
                .agents
                .iter()
                .find(|row| row.pane_id == PANE)
                .expect("the agent is a row")
                .clone()
        };
        for (ended, completed) in [
            (&[Read::Interrupted][..], false),
            (&[Read::Finished][..], true),
        ] {
            let mut runtime = runtime();
            ingest_at(&mut runtime, &at("idle", &[]), 4, false);
            ingest_at(&mut runtime, &at("working", &[]), 5, false);
            let started = shown_turn(&runtime);
            assert!(started.started_at_unix_ms.is_some(), "{kind}");
            let number = started.number;
            ingest_at(
                &mut runtime,
                &Witnesses {
                    session: ended,
                    ..at("done", &[])
                },
                6,
                false,
            );
            let row = row(&runtime);
            assert_eq!(row.completed, completed, "{kind}");
            assert_eq!(row.group == "done", completed, "{kind}");
            let key = format!("done:{number}");
            assert_eq!(
                row.state.ask_keys,
                completed.then_some(key).into_iter().collect::<Vec<_>>(),
                "{kind}"
            );
        }
    }
}
