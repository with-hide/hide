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
    /// A question of the agent's own tool, which holds its turn.
    Question,
    /// A turn that ran and was interrupted.
    Interrupted,
    /// A turn that ran until its provider refused it.
    Refused,
    /// A turn that began and has written nothing of the agent's yet.
    Begun,
}

/// What a provider that failed said, in the hook's report and in the record.
fn refusal() -> hide_session::turns::refusal::Refusal {
    hide_session::turns::refusal::Refusal::claude(
        "server_error",
        "API Error: 500 Internal server error.",
    )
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
            Read::Refused => vec![
                TurnMark::Started {
                    turn: turn.clone(),
                    mode: TurnMode::Other,
                },
                TurnMark::Reply,
                TurnMark::Refused {
                    turn: turn.clone(),
                    refusal: refusal(),
                },
            ],
            Read::Begun => vec![TurnMark::Started {
                turn: turn.clone(),
                mode: TurnMode::Other,
            }],
            Read::Question => vec![TurnMark::Tools(vec![ToolTurnMark::Asked {
                call: "call-1".to_owned(),
                content: None,
            }])],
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
    /// What asks is a menu opened after the turn finished.
    menu: bool,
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
    hook_reports_leaving(runtime, kind, turn, None);
}

/// The same, with the tasks other than subagents the agent's list at the
/// turn's end says still run (`HookStatusReport::background`).
fn hook_reports_leaving(runtime: &mut Runtime, kind: &str, turn: HookTurn, left: Option<u32>) {
    // As this build's hook of an agent whose prompt can be covered unseen says.
    let tells_cover = hide_agent_adapter::adapter(kind)
        .and_then(|row| row.bell)
        .and_then(|bell| bell.covered_unseen.then_some(true));
    let report = HookReport {
        turn: Some(turn),
        background: left,
        refused: None,
        tells_cover,
    };
    hook_says(runtime, kind, report);
}

struct HookReport {
    turn: Option<HookTurn>,
    background: Option<u32>,
    refused: Option<hide_node_link::panes::HookRefusal>,
    tells_cover: Option<bool>,
}

fn hook_says(runtime: &mut Runtime, kind: &str, said: HookReport) {
    let report = hide_node_link::panes::HookStatusReport {
        runtime: hide_agent_adapter::adapter(kind)
            .expect("a known agent")
            .id
            .to_owned(),
        version: hide_agent_hooks::HOOK_VERSION,
        session: Some(NATIVE.to_owned()),
        turn: said.turn,
        counts: None,
        subagents: None,
        session_start: false,
        waiting: None,
        account: None,
        refused: said.refused,
        asked: None,
        background: said.background,
        tells_cover: said.tells_cover,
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
    let mut turns = hide_session::turns::TurnTracker::default();
    for (offset, mark) in marks(witnesses.session).iter().enumerate() {
        turns.fold(offset as u64 * 10, mark);
    }
    let owner = hide_session::label_reference_token(witnesses.kind, "id", NATIVE);
    let record = crate::labels::store::PaneRecord {
        unrecorded: unrecorded.then(|| (owner.clone().expect("a reference"), read_seq)),
        owner,
        turns: Some(turns),
        turns_seq: Some(read_seq),
        turns_at_rest: read_seq == seq && matches!(witnesses.engine_status, "idle" | "done"),
        ..Default::default()
    };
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
                answers: false,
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
        menu: row.menu_after_turn,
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

/// Mission-23 disagreement 3: a hook that reports the turn working outranks
/// the engine's blocked prompt on the screen, yet the engine refuses input
/// there, so a letter past the mid-turn wait waits on the engine's
/// readiness, named apart from the turn.
#[test]
fn the_engine_blocked_under_a_working_hook_turn_shows_no_approval_and_holds_as_not_ready() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "blocked",
        hook: Some(HookTurn::Working),
        session: &[Read::Begun],
    });
    assert_eq!((seen.activity.as_str(), seen.blocked), ("working", false));
    assert_eq!(seen.fresh, Err(Hold::Working));
    assert_eq!(seen.waited, Err(Hold::NotReady));
}

/// with-hide/hide#3346: a menu the agent opens after a turn its hook reported
/// ended, such as Codex's "Approaching rate limits, switch model?" near the
/// account's usage limit, is no part of a turn any hook reports. The screen's
/// blocked prompt is then the approval on the row, and a letter waits for it
/// as one, instead of a row at rest whose letter waits unexplained.
#[test]
fn a_menu_the_screen_shows_after_a_reported_turn_ended_is_an_approval_on_both_sides() {
    for (hook, session) in [
        (HookTurn::Done, &[Read::Finished]),
        (HookTurn::Idle, &[Read::Interrupted]),
    ] {
        for kind in ["codex", "claude"] {
            let seen = pass(&Witnesses {
                kind,
                engine_status: "blocked",
                hook: Some(hook),
                session,
            });
            assert_eq!(
                (seen.activity.as_str(), seen.demand.as_str(), seen.blocked),
                ("stopped", "approval", true),
                "{kind} {hook:?}"
            );
            assert_eq!(seen.fresh, Err(Hold::Blocked), "{kind} {hook:?}");
            assert_eq!(seen.waited, Err(Hold::Blocked), "{kind} {hook:?}");
        }
    }
}

/// A menu opened after a turn that finished is no part of it, whether the
/// hook says it finished or, with no hook's turn known, the session read made
/// under the menu does; a permission of a turn still running, a plan the turn
/// put up and a menu over a turn a key ended are what the turn left asking.
#[test]
fn a_menu_after_a_finished_turn_is_told_from_what_a_turn_asks() {
    const FINISHED: &[Read] = &[Read::Finished];
    const BEGUN: &[Read] = &[Read::Begun];
    const PLAN: &[Read] = &[Read::PlanProposed];
    const INTERRUPTED: &[Read] = &[Read::Interrupted];
    for (case, kind, hook, session, menu) in [
        ("finished", "codex", Some(HookTurn::Done), FINISHED, true),
        ("finished", "claude", Some(HookTurn::Done), FINISHED, true),
        (
            "finished",
            "antigravity",
            Some(HookTurn::Done),
            FINISHED,
            true,
        ),
        ("read finished", "codex", None, FINISHED, true),
        ("read running", "codex", None, BEGUN, false),
        (
            "a permission",
            "claude",
            Some(HookTurn::Waiting),
            BEGUN,
            false,
        ),
        ("a plan", "codex", Some(HookTurn::Done), PLAN, false),
        ("a read plan", "codex", None, PLAN, false),
        (
            "a key's end",
            "codex",
            Some(HookTurn::Idle),
            INTERRUPTED,
            false,
        ),
    ] {
        let seen = pass(&Witnesses {
            kind,
            engine_status: "blocked",
            hook,
            session,
        });
        assert_eq!((seen.blocked, seen.menu), (true, menu), "{kind}: {case}");
    }
}

/// Operator decision 2026-12-02 (with-hide/hide#3346): a menu the operator
/// opens with their own keys after the agent came to rest, such as `/model`,
/// is theirs and asks nothing, while the same screen with no key since the
/// rest is one the agent opened, which asks.
#[test]
fn a_menu_the_operator_opened_after_the_turn_ended_asks_nothing_and_one_the_agent_opened_asks() {
    for kind in ["codex", "claude"] {
        for keyed in [true, false] {
            let at_rest = Witnesses {
                kind,
                engine_status: "idle",
                hook: Some(HookTurn::Done),
                session: &[Read::Finished],
            };
            let (mut runtime, actor) = synced(&at_rest);
            if keyed {
                runtime.note_delivery_key_at(PANE, unix_milliseconds());
            }
            let (payload, overlay) = sync_inputs_at(
                &Witnesses {
                    engine_status: "blocked",
                    ..at_rest
                },
                5,
                false,
            );
            let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
            let row = runtime
                .snapshot
                .navigator
                .agents
                .iter()
                .find(|row| row.pane_id == PANE)
                .expect("the agent is a row");
            let now = unix_milliseconds();
            let waited = verdict(&runtime, &actor, now - 3_600_000, now);
            if keyed {
                assert_eq!(
                    (row.activity.as_str(), row.blocked),
                    ("stopped", false),
                    "{kind}: the operator's menu"
                );
                // The engine refuses input there, so a letter waits on its
                // readiness, as under a working turn, not on an approval.
                assert_eq!(waited, Err(Hold::NotReady), "{kind}: the operator's menu");
            } else {
                assert_eq!(
                    (row.activity.as_str(), row.demand.as_str(), row.blocked),
                    ("stopped", "approval", true),
                    "{kind}: the agent's menu"
                );
                assert_eq!(waited, Err(Hold::Blocked), "{kind}: the agent's menu");
            }
        }
    }
}

/// A plan the session read says waits for approval stays the agent's own
/// question on a screen the engine reads blocked after the turn ended: the
/// Enter that approves it starts the operator's next request, which a
/// permission's Enter would not.
#[test]
fn a_plan_approval_the_screen_reads_blocked_after_the_turn_ended_stays_the_session_s() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "blocked",
        hook: Some(HookTurn::Done),
        session: &[Read::PlanProposed],
    });
    assert!(seen.blocked);
    assert_eq!(seen.waited, Err(Hold::AwaitingOperator));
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

/// The next sync pass over the same pane, at the engine's state `seq`, an
/// hour after anyone typed; what the row and the doorbell then read.
fn next_pass(
    runtime: &mut Runtime,
    actor: &crate::delivery::Actor,
    witnesses: &Witnesses,
    seq: u64,
) -> Seen {
    if let Some(turn) = witnesses.hook {
        hook_reports(runtime, witnesses.kind, turn);
    }
    let (payload, overlay) = sync_inputs_at(witnesses, seq, false);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    let row = runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|row| row.pane_id == PANE)
        .expect("the agent is a row");
    let (activity, demand, blocked) = (row.activity.clone(), row.demand.clone(), row.blocked);
    let menu = row.menu_after_turn;
    let later = unix_milliseconds() + 3_600_000;
    Seen {
        activity,
        demand,
        blocked,
        menu,
        fresh: verdict(runtime, actor, later, later),
        waited: verdict(runtime, actor, later - 3_600_000, later),
    }
}

/// Codex 0.179.0 keeps `Action Required` in its title while a question it
/// asked beside its work stands, and takes it off when the operator answers
/// or skips it; a skip writes nothing to the session file, which goes on
/// holding the question open. The operator's report of 2026-12-24: a mission
/// held its Conductor's letters for an approval nobody was asked for. The
/// question is over once the screen goes on without it, and stays over when
/// the turn ends.
#[test]
fn a_question_skipped_on_the_screen_is_over_on_the_row_and_for_the_letter() {
    let asked = Witnesses {
        kind: "codex",
        engine_status: "blocked",
        hook: Some(HookTurn::Working),
        session: &[Read::AsyncQuestion],
    };
    let (mut runtime, actor) = synced(&asked);
    let standing = next_pass(&mut runtime, &actor, &asked, 4);
    assert_eq!(standing.demand, "question");
    assert_eq!(standing.waited, Err(Hold::AwaitingOperator));

    let skipped = next_pass(
        &mut runtime,
        &actor,
        &Witnesses {
            engine_status: "working",
            ..asked
        },
        5,
    );
    assert_eq!(
        (skipped.activity.as_str(), skipped.demand.as_str()),
        ("working", "none")
    );
    assert_eq!(skipped.waited, Ok(()));

    let ended = next_pass(
        &mut runtime,
        &actor,
        &Witnesses {
            kind: "codex",
            engine_status: "idle",
            hook: Some(HookTurn::Done),
            session: &[Read::AsyncQuestion],
        },
        6,
    );
    assert_eq!(
        (ended.activity.as_str(), ended.demand.as_str()),
        ("stopped", "none")
    );
    assert_eq!(ended.waited, Ok(()));
}

/// The turn's end takes an unanswered question off Codex's screen as well,
/// and the operator has still not answered it: it stays theirs, and the
/// letter waits for it.
#[test]
fn a_question_the_turn_ended_on_stays_the_operators() {
    let asked = Witnesses {
        kind: "codex",
        engine_status: "blocked",
        hook: Some(HookTurn::Working),
        session: &[Read::AsyncQuestion],
    };
    let (mut runtime, actor) = synced(&asked);
    let ended = next_pass(
        &mut runtime,
        &actor,
        &Witnesses {
            engine_status: "idle",
            hook: Some(HookTurn::Done),
            ..asked
        },
        5,
    );
    assert_eq!(
        (ended.activity.as_str(), ended.demand.as_str()),
        ("stopped", "question")
    );
    assert_eq!(ended.waited, Err(Hold::AwaitingOperator));
}

/// Review round 1 of the Pi bell, O1: an extension opens a panel over Pi's
/// prompt as the turn ends. The wait is laid while the screen still reads
/// working, and the read made at the rest that follows finds the turn ended.
/// Pi's hook sends the wait's own end, so that read is not it: the panel is
/// still open, and a bell would type into it.
#[test]
fn a_wait_whose_hook_sends_its_own_end_outlives_the_read_of_the_turn_under_it() {
    let working = Witnesses {
        kind: "pi",
        engine_status: "working",
        hook: Some(HookTurn::Working),
        session: &[Read::Begun],
    };
    let (mut runtime, actor) = synced(&working);
    let opened = Witnesses {
        hook: Some(HookTurn::Waiting),
        ..working
    };
    assert_eq!(
        next_pass(&mut runtime, &actor, &opened, 5).waited,
        Err(Hold::Blocked)
    );
    let rested = Witnesses {
        kind: "pi",
        engine_status: "idle",
        hook: None,
        session: &[Read::Finished],
    };
    for seq in [6, 7] {
        let seen = next_pass(&mut runtime, &actor, &rested, seq);
        assert_eq!((seen.demand.as_str(), seen.blocked), ("approval", true));
        assert_eq!(seen.waited, Err(Hold::Blocked), "at {seq}");
    }
    // The panel closes: the turn that settled under it is told done.
    hook_reports(&mut runtime, "pi", HookTurn::Done);
    let seen = next_pass(&mut runtime, &actor, &rested, 7);
    assert!(!seen.blocked);
    assert_eq!(seen.waited, Ok(()));
}

/// The bell rings Pi, omp and OpenCode only in a pane whose hook said it tells when
/// something covers the prompt: not one that never said so (an extension from
/// before the word, an omp before 19.2.0, a pane after Hide restarted), nor
/// one whose hook takes it back (an update under a running agent). Every
/// other rung agent is asked for no such word.
#[test]
fn an_agent_whose_prompt_can_be_covered_unseen_is_rung_only_where_its_hook_tells() {
    for row in hide_agent_adapter::ADAPTERS {
        let Some(bell) = row.bell else { continue };
        let covered = matches!(row.id, "pi" | "omp" | "opencode");
        assert_eq!(bell.covered_unseen, covered, "{}", row.id);
        let rested = Witnesses {
            kind: row.engine_kind,
            engine_status: "idle",
            hook: None,
            session: &[Read::Finished],
        };
        let (mut runtime, actor) = synced(&rested);
        let mut said = |turn, tells_cover| {
            let report = HookReport {
                turn,
                refused: None,
                background: None,
                tells_cover,
            };
            hook_says(&mut runtime, row.engine_kind, report);
            next_pass(&mut runtime, &actor, &rested, 4).waited
        };
        let untold = if covered {
            Err(Hold::CoverUntold)
        } else {
            Ok(())
        };
        assert_eq!(said(Some(HookTurn::Done), None), untold, "{}", row.id);
        assert_eq!(said(None, Some(true)), Ok(()), "{}", row.id);
        // A report that says nothing of it takes nothing back.
        assert_eq!(said(Some(HookTurn::Done), None), Ok(()), "{}", row.id);
        assert_eq!(said(None, Some(false)), untold, "{}", row.id);
    }
}

/// The other hooks send nothing when their wait ends (a refusal, an Esc), so
/// the read of the turn's end still ends it for them.
#[test]
fn a_wait_whose_hook_sends_no_end_is_over_once_the_read_finds_the_turn_ended() {
    for kind in ["claude", "codex", "grok", "antigravity"] {
        let working = Witnesses {
            kind,
            engine_status: "working",
            hook: Some(HookTurn::Working),
            session: &[Read::Begun],
        };
        let (mut runtime, actor) = synced(&working);
        let asked = Witnesses {
            engine_status: "blocked",
            hook: Some(HookTurn::Waiting),
            ..working
        };
        assert_eq!(
            next_pass(&mut runtime, &actor, &asked, 5).waited,
            Err(Hold::Blocked),
            "{kind}"
        );
        let rested = Witnesses {
            kind,
            engine_status: "idle",
            hook: None,
            session: &[Read::Finished],
        };
        let seen = next_pass(&mut runtime, &actor, &rested, 6);
        assert!(!seen.blocked, "{kind}");
        assert_eq!(seen.waited, Ok(()), "{kind}");
    }
}

/// A panel opened and closed over a finished turn leaves that turn as it was:
/// finished, announced once and not interrupted. One opened before any turn
/// ran leaves none to call interrupted either.
#[test]
fn a_panel_over_a_resting_agent_begins_and_interrupts_no_turn() {
    use crate::model::TurnEnd;
    let keys = |runtime: &Runtime| {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == PANE)
            .expect("the agent is a row")
            .state
            .ask_keys
            .clone()
    };
    let rested = Witnesses {
        kind: "pi",
        engine_status: "idle",
        hook: None,
        session: &[Read::Finished],
    };
    let (mut runtime, actor) = synced(&Witnesses {
        engine_status: "working",
        hook: Some(HookTurn::Working),
        session: &[Read::Begun],
        ..rested
    });
    hook_reports(&mut runtime, "pi", HookTurn::Done);
    ingest_at(&mut runtime, &rested, 5, false);
    let finished = shown_turn(&runtime);
    let announced = keys(&runtime);
    assert_eq!(finished.ended, Some(TurnEnd::Done));
    assert_eq!(announced, [format!("done:{}", finished.number)]);
    hook_reports(&mut runtime, "pi", HookTurn::Waiting);
    let over = next_pass(&mut runtime, &actor, &rested, 5);
    assert_eq!((over.waited, over.menu), (Err(Hold::Blocked), true));
    hook_reports(&mut runtime, "pi", HookTurn::Done);
    ingest_at(&mut runtime, &rested, 5, false);
    let after = shown_turn(&runtime);
    assert_eq!(
        (after.ended, after.number),
        (finished.ended, finished.number)
    );
    assert_eq!(keys(&runtime), announced);

    let fresh = Witnesses {
        session: &[],
        ..rested
    };
    let (mut runtime, actor) = synced(&fresh);
    hook_reports(&mut runtime, "pi", HookTurn::Waiting);
    let over = next_pass(&mut runtime, &actor, &fresh, 4);
    assert_eq!((over.waited, over.menu), (Err(Hold::Blocked), false));
    hook_reports(&mut runtime, "pi", HookTurn::Idle);
    ingest_at(&mut runtime, &fresh, 4, false);
    assert_eq!(shown_turn(&runtime).ended, None);
}

/// Codex sends its permission request before the reviewer that may answer it
/// (`approvals_reviewer = "auto_review"`), and then shows no dialog: while
/// its screen reads it at work the request asks the operator nothing, and
/// the letter follows the work.
#[test]
fn a_permission_request_codex_reviews_itself_asks_the_operator_nothing() {
    let seen = pass(&Witnesses {
        kind: "codex",
        engine_status: "working",
        hook: Some(HookTurn::Waiting),
        session: &[Read::Begun],
    });
    assert_eq!(
        (seen.activity.as_str(), seen.demand.as_str(), seen.blocked),
        ("working", "none", false)
    );
    assert_eq!(seen.fresh, Err(Hold::Working));
    assert_eq!(seen.waited, Ok(()));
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

/// Review of #3298, verify F1: Claude Code 2.1.332 lists what runs in the
/// input of the `Stop` that ends the turn, the same instant, so a turn that
/// leaves a shell running rests as waiting at once, with no finished notice,
/// before any read of the session has landed. The `Stop` that ends the turn
/// the shell's end woke lists nothing, and that one is announced once.
#[test]
fn a_stop_that_lists_a_running_shell_rests_waiting_at_once_and_is_announced_when_it_ends() {
    use crate::model::{TurnEnd, TurnPhase, TurnWait};
    let working = Witnesses {
        kind: "claude",
        engine_status: "working",
        hook: Some(HookTurn::Working),
        session: &[Read::Begun],
    };
    let (mut runtime, _) = synced(&working);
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
    hook_reports_leaving(&mut runtime, "claude", HookTurn::Done, Some(1));
    let stopped = Witnesses {
        engine_status: "idle",
        ..working
    };
    // The engine moved after the stop, and the session read of it has not
    // landed: its record still shows the turn running.
    let (payload, overlay) = sync_inputs_read_at(&stopped, 5, 4, false);
    let _ = runtime.ingest_observed_session(payload, None, None, Some(overlay));
    let waiting = row(&runtime);
    assert_eq!(
        (waiting.turn.phase, waiting.turn.waits_on),
        (TurnPhase::Waiting, Some(TurnWait::Background))
    );
    assert_eq!(waiting.wait_count, 1);
    assert!(
        waiting.group != "done" && waiting.state.ask_keys.is_empty(),
        "no finished notice while the shell runs"
    );
    // The shell ended and woke the agent: a new turn, whose end lists none.
    hook_reports(&mut runtime, "claude", HookTurn::Working);
    hook_reports_leaving(&mut runtime, "claude", HookTurn::Done, Some(0));
    ingest_at(
        &mut runtime,
        &Witnesses {
            session: &[Read::Finished],
            ..stopped
        },
        6,
        false,
    );
    let done = row(&runtime);
    assert_eq!(
        (done.turn.phase, done.turn.ended, done.wait_count),
        (TurnPhase::Resting, Some(TurnEnd::Done), 0)
    );
    assert_eq!(done.group, "done");
    assert_eq!(done.state.ask_keys, [format!("done:{}", done.turn.number)]);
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

/// mission-115 words-back: Claude Code gives a stopped turn's words back to
/// its terminal input. The doorbell's step reads a turn stopped by a key
/// that rests, off the lock and once per stop, for what that input holds,
/// which the strip shows; only for an agent version whose composer check
/// passed, as letters read it; a key typed into the pane lets the strip go
/// without another read for the same stop, and a turn that finished is not
/// read at all (`runtime/leftover.rs`).
#[test]
fn a_stopped_turn_at_rest_is_read_once_for_the_words_left_and_a_key_lets_them_go() {
    const TYPED: &str =
        include_str!("../../../../hide-agent-adapter/tests/fixtures/composer/claude-1-typed.ansi");
    let stopped = Witnesses {
        kind: "claude",
        engine_status: "idle",
        hook: Some(HookTurn::Idle),
        session: &[Read::Interrupted],
    };
    let (mut runtime, _) = synced(&stopped);
    let fake = crate::engine::fake::FakeEngine::start(|method, _| match method {
        "read_screen" => crate::engine::fake::reply(crate::engine::PaneText {
            text: TYPED.to_owned(),
            truncated: false,
        }),
        other => panic!("only a screen read, got {other}"),
    });
    crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
    let owner = std::sync::Mutex::new(runtime);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let step = || crate::delivery::doorbell::leftovers(&owner, &stop, 8);

    assert_eq!(step(), 0, "a version not seen read empty is not read");
    assert!(fake.calls_of("read_screen").is_empty());
    crate::runtime::delivery::tests::trust_claude(&mut owner.lock().unwrap(), "2.1.0");
    assert_eq!(step(), 1);
    assert_eq!(
        owner.lock().unwrap().leftover_snapshot(PANE),
        Some(crate::model::ThreadLeftover {
            text: "hello 안녕하세요".to_owned(),
            refused: false,
        })
    );
    assert_eq!(step(), 0, "read once per stop");
    assert!(
        owner.lock().unwrap().leftover_snapshot(PANE).is_some(),
        "nothing moved"
    );

    owner
        .lock()
        .unwrap()
        .note_delivery_key_at(PANE, unix_milliseconds());
    assert_eq!(step(), 0, "the same stop is not read again");
    assert_eq!(
        owner.lock().unwrap().leftover_snapshot(PANE),
        None,
        "a key lets it go"
    );
    assert_eq!(fake.calls_of("read_screen").len(), 1);

    let finished = Witnesses {
        kind: "claude",
        engine_status: "idle",
        hook: Some(HookTurn::Done),
        session: &[Read::Finished],
    };
    let (mut runtime, _) = synced(&finished);
    crate::runtime::delivery::tests::trust_claude(&mut runtime, "2.1.0");
    assert!(runtime.leftover_reads_due().is_empty(), "a finished turn");
}

/// Review round 2 (words-back R2-3): a phone reply the write refused tells
/// the core what the terminal's input held (`pane_input_unsent` with
/// `held`): its words make the strip, refused; an empty string, which
/// `그대로 보내기` meeting an empty input sends, lets it go; a refusal that
/// says nothing of the input leaves it as it was.
#[test]
fn a_phone_reply_refused_for_words_left_sets_the_strip_and_an_empty_input_lets_it_go() {
    let witnesses = Witnesses {
        kind: "claude",
        engine_status: "idle",
        hook: Some(HookTurn::Done),
        session: &[Read::Finished],
    };
    let (mut runtime, _) = synced(&witnesses);
    let unsent = |runtime: &mut Runtime, held: serde_json::Value| {
        runtime.dispatch_json(
            &serde_json::to_vec(&serde_json::json!({"schema_version": SCHEMA_VERSION,
                "kind": "pane_input_unsent", "payload": {"pane_id": PANE, "held": held}}))
            .unwrap(),
        )
    };
    unsent(&mut runtime, serde_json::json!("로그인 버그 고쳐줘"));
    assert_eq!(
        runtime.leftover_snapshot(PANE),
        Some(crate::model::ThreadLeftover {
            text: "로그인 버그 고쳐줘".to_owned(),
            refused: true,
        })
    );
    unsent(&mut runtime, serde_json::Value::Null);
    assert!(
        runtime.leftover_snapshot(PANE).is_some(),
        "said nothing of the input"
    );
    unsent(&mut runtime, serde_json::json!(""));
    assert_eq!(runtime.leftover_snapshot(PANE), None);
}

/// A send refused for words the terminal's input holds shows them refused
/// until the agent's state moves, which a submission does.
#[test]
fn a_send_refused_for_words_left_shows_them_until_the_agents_state_moves() {
    let witnesses = Witnesses {
        kind: "claude",
        engine_status: "idle",
        hook: Some(HookTurn::Done),
        session: &[Read::Finished],
    };
    let (mut runtime, _) = synced(&witnesses);
    runtime.note_leftover(PANE, Some("로그인 버그 고쳐줘".to_owned()), true);
    assert_eq!(
        runtime.leftover_snapshot(PANE).map(|left| left.refused),
        Some(true)
    );
    let working = Witnesses {
        engine_status: "working",
        session: &[Read::Begun],
        ..witnesses
    };
    ingest_at(&mut runtime, &working, 9, false);
    runtime.follow_leftovers();
    assert_eq!(runtime.leftover_snapshot(PANE), None);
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
/// so the notice is said once for that turn (`push::Rings`).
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

/// What the turn stands in names it, whatever the screen shows
/// (docs/status-model/read-axis.md, row-presentation.md rule 4): its end is
/// news once, its question one ask, and a screen that alone moved is nothing.
mod by_the_turn {
    use super::*;

    fn at(kind: &'static str, screen: &'static str, hook: Option<HookTurn>) -> Witnesses {
        Witnesses {
            kind,
            engine_status: screen,
            hook,
            session: &[],
        }
    }

    fn step(runtime: &mut Runtime, witnesses: &Witnesses, seq: u64) {
        if let Some(turn) = witnesses.hook {
            hook_reports(runtime, witnesses.kind, turn);
        }
        ingest_at(runtime, witnesses, seq, false);
    }

    fn row(runtime: &Runtime) -> crate::model::SidebarAgentSnapshot {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == PANE)
            .expect("the agent is a row")
            .clone()
    }

    fn look_and_leave(runtime: &mut Runtime) {
        runtime.set_operator_focus(Some(PANE.to_owned()));
        runtime.set_operator_focus(None);
        assert!(!row(runtime).unread, "looked at");
    }

    fn turn_under_one_screen_state(kind: &'static str, screen: &'static str) {
        let mut runtime = runtime();
        step(&mut runtime, &at(kind, screen, Some(HookTurn::Working)), 5);
        step(&mut runtime, &at(kind, screen, Some(HookTurn::Done)), 5);
        assert_eq!(row(&runtime).group, "done", "{kind} {screen} first turn");
        let first = row(&runtime).turn.number;
        look_and_leave(&mut runtime);
        step(&mut runtime, &at(kind, screen, Some(HookTurn::Working)), 5);
        assert_eq!(row(&runtime).group, "working", "{kind} {screen}");
        step(&mut runtime, &at(kind, screen, Some(HookTurn::Done)), 5);
        let second = row(&runtime);
        assert!(second.turn.number > first, "{kind} {screen}: a new turn");
        assert_eq!(
            (second.unread, second.group.as_str()),
            (true, "done"),
            "{kind} with the screen read {screen} throughout: the second turn's end is news"
        );
    }

    #[test]
    fn claude_second_turn_end_is_news_while_the_screen_reads_working_throughout() {
        turn_under_one_screen_state("claude", "working");
    }

    #[test]
    fn claude_second_turn_end_is_news_while_the_screen_reads_done_throughout() {
        turn_under_one_screen_state("claude", "done");
    }

    #[test]
    fn omp_second_turn_end_is_news_though_its_screen_has_no_rules() {
        turn_under_one_screen_state("omp", "idle");
    }

    /// No turn ran: the hook still says the last turn is done, the screen
    /// alone went working and came back.
    #[test]
    fn a_read_row_stays_read_when_only_the_screen_flaps_under_a_finished_hook_turn() {
        let mut runtime = runtime();
        step(
            &mut runtime,
            &at("claude", "working", Some(HookTurn::Working)),
            5,
        );
        step(&mut runtime, &at("claude", "done", Some(HookTurn::Done)), 6);
        look_and_leave(&mut runtime);
        let number = row(&runtime).turn.number;
        step(&mut runtime, &at("claude", "working", None), 7);
        assert!(!row(&runtime).unread, "the screen alone reads working");
        step(&mut runtime, &at("claude", "done", None), 8);
        assert_eq!(row(&runtime).turn.number, number, "no new turn");
        assert!(!row(&runtime).unread, "nothing new to read");
    }

    /// docs/status-model/quiet-row-and-sources.md, The four groups: a pane
    /// whose native question waits for the operator stays in Needs You
    /// whether or not it was read.
    #[test]
    fn a_native_question_stays_in_needs_you_once_it_was_looked_at() {
        asked_and_looked_at("omp", "idle", &[Read::Question]);
    }

    #[test]
    fn an_async_question_stays_in_needs_you_once_it_was_looked_at() {
        asked_and_looked_at("codex", "blocked", &[Read::AsyncQuestion]);
    }

    fn asked_and_looked_at(kind: &'static str, screen: &'static str, read: &'static [Read]) {
        let mut runtime = runtime();
        let asking = Witnesses {
            session: read,
            ..at(kind, screen, Some(HookTurn::Working))
        };
        step(&mut runtime, &asking, 5);
        assert_eq!(row(&runtime).demand, "question", "{kind}");
        assert_eq!(row(&runtime).group, "needs_you", "{kind} unread");
        look_and_leave(&mut runtime);
        assert_eq!(row(&runtime).group, "needs_you", "{kind} read, unanswered");
    }

    /// A session the operator resolved comes back when its agent takes a new
    /// turn, whether or not the engine's state number moved.
    #[test]
    fn a_resolved_session_comes_back_on_a_turn_its_screen_does_not_show() {
        for (kind, screen) in [("omp", "idle"), ("claude", "working")] {
            let mut runtime = runtime();
            step(&mut runtime, &at(kind, screen, Some(HookTurn::Working)), 5);
            step(&mut runtime, &at(kind, screen, Some(HookTurn::Done)), 5);
            look_and_leave(&mut runtime);
            assert!(
                runtime
                    .resolve_session(PANE, crate::agent_state::sessions::ResolveSource::Operator),
                "{kind}"
            );
            step(&mut runtime, &at(kind, screen, Some(HookTurn::Working)), 5);
            assert_eq!(row(&runtime).activity, "working", "{kind}");
            assert!(row(&runtime).resolved.is_none(), "{kind}: at work again");
        }
    }

    /// docs/ui-behavior/session-thread/waiting-line.md: waiting lines go one
    /// at a time, the next at the rest after the turn the one before opened,
    /// and a line that opened a turn never offers `이어 보내기`.
    #[test]
    fn the_second_waiting_line_goes_after_the_firsts_turn_though_the_screen_never_moved() {
        for (kind, screen) in [("claude", "working"), ("omp", "idle")] {
            let mut runtime = runtime();
            runtime.set_terminals(Arc::new(
                crate::runtime::session_thread::tests::GrantingTerminals::default(),
            ) as _);
            let fake = crate::engine::fake::FakeEngine::start(|method, _| {
                assert_eq!(method, "prompt_agent");
                crate::engine::fake::reply(())
            });
            crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
            // The session's read is settled; the turn stays the one laid.
            let quiet = |runtime: &mut Runtime| {
                runtime.delivery_observations.get_mut(PANE).unwrap().turn =
                    crate::delivery::doorbell::Turn::Read;
            };
            step(&mut runtime, &at(kind, screen, Some(HookTurn::Working)), 5);
            for words in ["first", "second"] {
                runtime
                    .queue_input(PANE, words.into(), Vec::new(), 0, String::new())
                    .unwrap();
            }
            step(&mut runtime, &at(kind, screen, Some(HookTurn::Done)), 5);
            quiet(&mut runtime);
            let now = crate::runtime::unix_milliseconds();
            runtime.send_queued_lines(now);
            assert_eq!(fake.calls_of("prompt_agent").len(), 1, "{kind}: the first");
            // The turn the line opened, as the hook reports it, and its end.
            step(&mut runtime, &at(kind, screen, Some(HookTurn::Working)), 5);
            quiet(&mut runtime);
            runtime.send_queued_lines(now + 3_000);
            step(&mut runtime, &at(kind, screen, Some(HookTurn::Done)), 5);
            quiet(&mut runtime);
            step(&mut runtime, &at(kind, screen, None), 5);
            quiet(&mut runtime);
            runtime.send_queued_lines(now + 60_000);
            let typed: Vec<_> = fake
                .calls_of("prompt_agent")
                .iter()
                .map(|call| call["text"].as_str().unwrap_or_default().to_owned())
                .collect();
            assert_eq!(typed, ["first", "second"], "{kind}: at rest again");
        }
    }

    /// Claude Code rests on a background agent, wakes by itself and rests on
    /// it again: the turn goes on (ADR 0064), so its number stays, and the
    /// screen reads working throughout. Its second end is news all the same.
    #[test]
    fn an_end_after_a_wake_under_running_background_work_is_news() {
        let mut runtime = runtime();
        let reports = |runtime: &mut Runtime, turn: HookTurn, refused| {
            let report = hide_node_link::panes::HookStatusReport {
                runtime: "claude-code".to_owned(),
                version: hide_agent_hooks::HOOK_VERSION,
                session: Some(NATIVE.to_owned()),
                turn: Some(turn),
                counts: None,
                subagents: None,
                session_start: false,
                waiting: None,
                account: None,
                refused,
                asked: None,
                background: (turn == HookTurn::Done).then_some(1),
                tells_cover: None,
            };
            runtime
                .ingest_hook_status(crate::node::TEST_NODE, PANE, &report)
                .expect("the report is recorded");
            // Each report comes at a time of its own.
            let now = unix_milliseconds();
            while unix_milliseconds() == now {
                std::hint::spin_loop();
            }
            ingest_at(runtime, &at("claude", "working", Some(turn)), 5, false);
        };
        let counted = |runtime: &mut Runtime, turn| reports(runtime, turn, None);
        counted(&mut runtime, HookTurn::Working);
        counted(&mut runtime, HookTurn::Done);
        let first = row(&runtime);
        assert_eq!(first.wait_count, 1, "it waits on its background work");
        look_and_leave(&mut runtime);
        counted(&mut runtime, HookTurn::Working);
        counted(&mut runtime, HookTurn::Done);
        let second = row(&runtime);
        assert_eq!(second.turn.number, first.turn.number, "the turn goes on");
        assert!(second.own_unread, "its second end is news");
        // So is one its provider refused, which leads the row until it was
        // read and waits on the same work after.
        look_and_leave(&mut runtime);
        counted(&mut runtime, HookTurn::Working);
        reports(&mut runtime, HookTurn::Done, Some(refusal()));
        let refused = row(&runtime);
        assert_eq!(
            (refused.own_unread, refused.group.as_str(), refused.wait),
            (true, "needs_you", None)
        );
        look_and_leave(&mut runtime);
        let read = row(&runtime);
        assert_eq!(read.wait, Some(crate::model::AgentWait::Background));
    }

    /// A dialog stands while its screen is drawn anew: one ask. The next one
    /// of the same turn is another, though the turn is the same.
    #[test]
    fn a_dialog_rings_once_however_its_screen_flaps_and_the_next_rings_too() {
        let mut runtime = runtime();
        let asks = |runtime: &mut Runtime, screen: &'static str, seq: u64| {
            step(runtime, &at("claude", screen, None), seq);
            row(runtime).state.ask_keys.clone()
        };
        step(
            &mut runtime,
            &at("claude", "working", Some(HookTurn::Working)),
            5,
        );
        step(
            &mut runtime,
            &at("claude", "blocked", Some(HookTurn::Waiting)),
            6,
        );
        let first = row(&runtime).state.ask_keys.clone();
        assert!(!first.is_empty());
        asks(&mut runtime, "working", 7);
        assert_eq!(asks(&mut runtime, "blocked", 8), first, "drawn anew");

        step(
            &mut runtime,
            &at("claude", "working", Some(HookTurn::Working)),
            9,
        );
        step(
            &mut runtime,
            &at("claude", "blocked", Some(HookTurn::Waiting)),
            10,
        );
        let second = row(&runtime);
        assert!(!second.state.ask_keys.is_empty());
        assert_ne!(second.state.ask_keys, first, "another ask");
    }
}

/// The pane's row as the last pass published it.
fn row_of(runtime: &Runtime) -> &crate::model::SidebarAgentSnapshot {
    let agents = &runtime.snapshot.navigator.agents;
    let row = agents.iter().find(|row| row.pane_id == PANE);
    row.expect("the agent is a row")
}

/// A turn that ended because the provider failed did not finish what it was
/// asked: the row is blocked and says what the provider said, whether the
/// agent's hook told it (Claude Code's `StopFailure`) or only its session
/// record did, as a turn Codex or Grok is refused and one Claude Code's own
/// compaction failed. It stood as a finished turn to read, or worked for good.
#[test]
fn a_turn_its_provider_refused_is_a_block_that_says_why_and_the_next_turn_ends_it() {
    for (kind, told) in [
        ("claude", true),
        ("claude", false),
        ("codex", false),
        ("grok", false),
    ] {
        let at = |engine_status, hook, session| Witnesses {
            kind,
            engine_status,
            hook,
            session,
        };
        let working = at("working", Some(HookTurn::Working), &[Read::Begun]);
        let (mut runtime, actor) = synced(&working);
        if told {
            let report = HookReport {
                turn: Some(HookTurn::Done),
                background: None,
                refused: Some(refusal()),
                tells_cover: None,
            };
            hook_says(&mut runtime, kind, report);
        }
        let session: &[Read] = if told { &[] } else { &[Read::Refused] };
        let seen = next_pass(&mut runtime, &actor, &at("done", None, session), 5);
        let shown = (seen.activity.as_str(), seen.demand.as_str(), seen.blocked);
        assert_eq!(shown, ("stopped", "error", false), "{kind} {told}");
        let stopped = row_of(&runtime);
        assert_eq!(stopped.group, "needs_you", "{kind} {told}");
        let line = Some("API Error: 500 Internal server error.");
        assert_eq!(stopped.detail.as_deref(), line, "{kind} {told}");
        // Its terminal asks nothing: the agent may sleep, be opened again or
        // move to another account, and its pane may close, unless something
        // it started still runs in it or it asks as well.
        use crate::model::AgentActionRefusal::{WaitingForYou, Working};
        let resting = |change: &dyn Fn(&mut crate::model::SidebarAgentSnapshot)| {
            let mut row = stopped.clone();
            change(&mut row);
            crate::agent_state::rest_refusal(&row)
        };
        assert_eq!(resting(&|_| {}), None, "{kind} {told}");
        assert!(!stopped.requires_close_confirmation, "{kind} {told}");
        assert_eq!(resting(&|row| row.subagents = 1), Some(Working), "{kind}");
        let asks = resting(&|row| row.demand = "question".into());
        assert_eq!(asks, Some(WaitingForYou), "{kind}");

        let again = next_pass(&mut runtime, &actor, &working, 6);
        let shown = (again.activity.as_str(), again.demand.as_str());
        assert_eq!(shown, ("working", "none"), "{kind} {told}");
    }
}

/// A window the operator opened with their own keys over an agent at rest
/// (OpenCode's list of models, a panel of Pi's an extension opens), which its
/// plugin tells as a wait so that no letter is typed into it, asks nothing,
/// as `/model` in Claude Code does (operator decision 2026-12-02): the row
/// stays the finished turn it was. One the agent opened, and one the engine
/// reads as a dialog, ask.
#[test]
fn a_window_the_operator_opened_over_a_resting_agent_asks_nothing_and_keeps_letters_out() {
    for kind in ["opencode", "pi"] {
        for (keyed, screen, demand) in [
            (true, "idle", "none"),
            (false, "idle", "approval"),
            (true, "blocked", "approval"),
        ] {
            let at_rest = Witnesses {
                kind,
                engine_status: "idle",
                hook: Some(HookTurn::Done),
                session: &[Read::Finished],
            };
            let (mut runtime, actor) = synced(&at_rest);
            if keyed {
                runtime.note_delivery_key_at(PANE, unix_milliseconds());
            }
            let covered = Witnesses {
                engine_status: screen,
                hook: Some(HookTurn::Waiting),
                ..at_rest
            };
            let seen = next_pass(&mut runtime, &actor, &covered, 4);
            let shown = (seen.demand.as_str(), seen.blocked);
            assert_eq!(
                shown,
                (demand, demand == "approval"),
                "{kind} {keyed} {screen}"
            );
            let group = if demand == "none" {
                "done"
            } else {
                "needs_you"
            };
            assert_eq!(row_of(&runtime).group, group, "{kind} {keyed} {screen}");
            assert_eq!(seen.waited, Err(Hold::Blocked), "{kind} {keyed} {screen}");
        }
    }
}
