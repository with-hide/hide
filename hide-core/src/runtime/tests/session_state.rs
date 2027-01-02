use super::*;
use crate::agent_state::sessions::ResolveSource;
use crate::runtime::session_state::MAX_PINNED_SESSIONS;
use serde_json::json;

fn with_session() -> Runtime {
    with_status("done")
}

fn with_status(status: &str) -> Runtime {
    let mut runtime = runtime();
    runtime.snapshot.navigator.agents = project_agents(serde_json::from_value(json!({
        "agents": [{"pane_id":"session", "agent":"codex", "agent_status":status, "state_change_seq":1}]
    })).unwrap()).agents;
    runtime
}

#[test]
fn work_that_runs_or_waits_and_an_approval_prompt_cannot_be_resolved() {
    let waiting = || {
        let mut runtime = with_status("idle");
        let row = &mut runtime.snapshot.navigator.agents[0];
        row.wait = Some(crate::model::AgentWait::Children);
        crate::agent_state::rederive(row);
        runtime
    };
    for (case, mut runtime) in [
        ("working", with_status("working")),
        ("waiting", waiting()),
        ("approval", with_status("blocked")),
    ] {
        let _dirs = hold_dirs(&mut runtime);
        assert!(
            !runtime.resolve_session("session", ResolveSource::Operator),
            "{case}"
        );
        assert!(
            runtime.snapshot.navigator.agents[0].resolved.is_none(),
            "{case}"
        );
        assert!(
            runtime.snapshot.ui_state.resolved_sessions.is_empty(),
            "{case}"
        );
    }
}

#[test]
fn session_resolution_survives_restart_and_new_input_restores_the_live_pane() {
    let mut runtime = with_session();
    let _dirs = hold_dirs(&mut runtime);
    assert!(runtime.resolve_session("session", ResolveSource::Operator));
    assert!(runtime.snapshot.navigator.agents[0].resolved_recent);
    let loaded = persistence::load(&runtime.state_path).0;
    assert_eq!(
        loaded.resolved_sessions["session"].source,
        ResolveSource::Operator
    );
    let at = loaded.resolved_sessions["session"].at_unix_ms;
    runtime.note_delivery_key("session", "phone");
    assert!(runtime.snapshot.navigator.agents[0].resolved.is_none());
    assert!(
        persistence::load(&runtime.state_path)
            .0
            .resolved_sessions
            .is_empty()
    );
    assert!(runtime.snapshot.ui_state.session_resolution_inputs["session"] >= at);
    assert!(
        !runtime.sync_session_state(),
        "unchanged state publishes no new frame"
    );
}

#[test]
fn resolving_an_unread_finish_reads_it_so_it_rests_without_its_dot() {
    let mut runtime = with_session();
    let _dirs = hold_dirs(&mut runtime);
    let row = &runtime.snapshot.navigator.agents[0];
    assert!(row.unread, "Herdr's done is an unread finish");
    assert_eq!(row.group, "done");
    assert!(runtime.resolve_session("session", ResolveSource::Operator));
    let row = &runtime.snapshot.navigator.agents[0];
    assert!(row.resolved.is_some());
    assert!(!row.unread);
    assert_eq!(row.mark, crate::agent_state::RowMark::Quiet);
}

#[test]
fn session_resolution_save_failure_keeps_the_row_visible() {
    let mut runtime = with_session();
    let occupied = runtime.state_path.with_file_name("occupied");
    std::fs::write(&occupied, b"not a directory").unwrap();
    runtime.state_path = occupied.join("state.json");
    assert!(!runtime.resolve_session("session", ResolveSource::Operator));
    assert!(runtime.snapshot.navigator.agents[0].resolved.is_none());
    assert!(runtime.snapshot.ui_state.resolved_sessions.is_empty());
    assert!(runtime.pending_session_resolutions.is_empty());
}

#[test]
fn a_resolution_older_than_a_day_leaves_resolved_without_closing_its_pane() {
    let mut runtime = with_session();
    runtime.resolve_session("session", ResolveSource::Operator);
    runtime
        .snapshot
        .ui_state
        .resolved_sessions
        .get_mut("session")
        .unwrap()
        .at_unix_ms -= crate::agent_state::sessions::RESOLVED_WINDOW_MS + 1;
    runtime.sync_session_state();
    let row = &runtime.snapshot.navigator.agents[0];
    assert!(row.resolved.is_some());
    assert!(!row.resolved_recent);
    assert_eq!(runtime.snapshot.navigator.agents.len(), 1);
}

#[test]
fn session_resolve_waits_for_save_and_ignores_an_ack_after_new_input() {
    let mut runtime = with_session();
    let _dirs = hold_dirs(&mut runtime);
    // Keep the coalesced writer queued so this test controls the save boundary.
    runtime.install_worker_context(Weak::new(), ChangeNotifier::noop());
    runtime.state_save_active = true;
    assert!(runtime.resolve_session("session", ResolveSource::Operator));
    assert!(runtime.snapshot.navigator.agents[0].resolved.is_none());
    let pending = runtime.ui_state_to_save();
    persistence::save(&runtime.state_path, &pending, &BTreeMap::new()).unwrap();
    runtime.note_delivery_key("session", "phone");
    assert!(!runtime.acknowledge_session_save(&pending, true));
    assert!(runtime.snapshot.navigator.agents[0].resolved.is_none());

    assert!(runtime.resolve_session("session", ResolveSource::Operator));
    let current = runtime.ui_state_to_save();
    persistence::save(&runtime.state_path, &current, &BTreeMap::new()).unwrap();
    assert!(runtime.acknowledge_session_save(&current, true));
    assert!(runtime.snapshot.navigator.agents[0].resolved_recent);
    assert!(
        !runtime.acknowledge_session_save(&current, true),
        "duplicate acknowledgements do not publish"
    );
    runtime.prune_resolved_sessions(|pane| pane == "session");
    assert!(runtime.snapshot.ui_state.resolved_sessions.is_empty());
    assert!(
        runtime
            .snapshot
            .ui_state
            .session_resolution_inputs
            .is_empty()
    );
}

#[test]
fn session_resolution_leaves_resolved_24_hours_later_without_closing() {
    let mut runtime = with_session();
    let _dirs = hold_dirs(&mut runtime);
    assert!(runtime.resolve_session("session", ResolveSource::Operator));
    assert!(runtime.snapshot.navigator.agents[0].resolved_recent);
    let at = runtime.snapshot.ui_state.resolved_sessions["session"].at_unix_ms;
    let leaves = at + crate::agent_state::sessions::RESOLVED_WINDOW_MS;
    assert_eq!(runtime.session_window_deadline_unix_ms, leaves);
    assert!(
        !runtime.tick_session_window(leaves - 1),
        "an idle tick before the deadline compares one number"
    );
    assert!(runtime.snapshot.navigator.agents[0].resolved_recent);
    assert!(runtime.tick_session_window(leaves));
    assert!(!runtime.snapshot.navigator.agents[0].resolved_recent);
    assert!(runtime.snapshot.navigator.agents[0].resolved.is_some());
    assert_eq!(runtime.session_window_deadline_unix_ms, u64::MAX);
}

#[test]
fn pane_bands_prioritize_connection_then_own_demand_then_raised_descendants() {
    use crate::agent_state::{
        RequestVerb,
        escalation::{RaisedAsk, Verb},
        header,
    };
    let runtime = with_session();
    let mut agent = runtime.snapshot.navigator.agents[0].clone();
    let pane = pane("session", "/work/app");
    agent.state.verb = RequestVerb::Working;
    let working = header::of(&pane, Some(&agent), None, None);
    assert!(working.working);
    assert!(working.band.is_none());
    agent.raised = ["first", "second"]
        .map(|id| RaisedAsk {
            verb: Verb::Approval,
            what: Some("e2e 테스트 돌리던 중".into()),
            subject: None,
            raised_pane_id: id.into(),
            origin_title: format!("Task {id}"),
            pane_id: id.into(),
            title: format!("Task {id}"),
            agent_kind: "claude".into(),
            open_pane_id: id.into(),
            open_device_id: None,
            since_unix_ms: Some(123),
            unreceived_by: None,
            path: vec!["Root".into(), format!("Task {id}")],
            checkout: None,
        })
        .into();
    let raised = header::of(&pane, Some(&agent), None, None);
    let band = raised.band.unwrap();
    assert_eq!(
        (
            band.kind,
            band.more,
            band.raised.as_ref().map(|lead| lead.verb)
        ),
        (header::BandKind::Raised, 1, Some(Verb::Approval)),
        "the lead ask and the rest as 외 N건"
    );
    assert_eq!(
        band.action,
        Some(header::Action {
            pane_id: "first".into(),
            label: "Task first".into()
        })
    );
    assert!(!raised.working);
    // A block the operator has read does not hide a descendant's new ask.
    agent.state.verb = RequestVerb::Stopped;
    agent.demand = "error".into();
    let read_block = header::of(&pane, Some(&agent), None, None).band.unwrap();
    assert_eq!(read_block.kind, header::BandKind::Raised);
    agent.state.verb = RequestVerb::Blocked;
    let unread_block = header::of(&pane, Some(&agent), None, None).band.unwrap();
    assert_eq!(
        (unread_block.kind, unread_block.more),
        (header::BandKind::Blocked, 2)
    );
    // The root's own approval leads; its raised descendants are 외 N건.
    agent.demand = "question".into();
    agent.state.verb = RequestVerb::Answer;
    agent.blocked = true;
    let own = header::of(&pane, Some(&agent), None, None).band.unwrap();
    assert_eq!((own.kind, own.more), (header::BandKind::Approval, 2));
    agent.user_turn = Some(hide_session::turns::UserTurnFact {
        kind: hide_session::turns::UserTurnKind::Question,
        content: None,
    });
    assert_eq!(
        header::of(&pane, Some(&agent), None, None)
            .band
            .unwrap()
            .kind,
        header::BandKind::Answer,
        "the native question holds for a reply even after it is read"
    );
    // Its band says what is asked, as the row's ask does, not the label's
    // line about the work around it.
    agent.user_turn = Some(hide_session::turns::UserTurnFact {
        kind: hide_session::turns::UserTurnKind::Question,
        content: Some(hide_session::turns::UserTurnContent::new(
            "어디에 배포할까요?",
            ["미리보기", "운영"],
        )),
    });
    agent.detail = crate::agent_state::native_question_line(agent.user_turn.as_ref());
    assert_eq!(
        header::of(&pane, Some(&agent), None, None)
            .band
            .unwrap()
            .reason
            .as_deref(),
        Some("어디에 배포할까요?")
    );
    agent.user_turn.as_mut().unwrap().kind = hide_session::turns::UserTurnKind::PlanApproval;
    assert_eq!(
        header::of(&pane, Some(&agent), None, None)
            .band
            .unwrap()
            .kind,
        header::BandKind::Approval,
        "a native plan wait still asks for approval"
    );
    // A device that is away says so in the pane's body, and its pane takes
    // no answer, so nothing waits on the second row.
    let offline = header::of(&pane, Some(&agent), None, Some("mini"));
    let notice = offline.notice.unwrap();
    assert_eq!(
        (notice.kind.as_str(), notice.tone, notice.reason.as_deref()),
        ("device_offline", header::NoticeTone::Muted, Some("mini"))
    );
    assert!(offline.band.is_none());
}

#[test]
fn pane_header_keeps_only_own_live_working_progress() {
    use crate::agent_state::{RequestVerb, header};
    let runtime = with_session();
    let mut agent = runtime.snapshot.navigator.agents[0].clone();
    let pane = pane("session", "/work/app");
    agent.progress = Some("  현재 검증 중  ".into());
    agent.state.verb = RequestVerb::Working;
    assert_eq!(
        header::of(&pane, Some(&agent), None, None)
            .progress
            .as_deref(),
        Some("현재 검증 중")
    );
    agent.progress = Some("  ".into());
    assert!(
        header::of(&pane, Some(&agent), None, None)
            .progress
            .is_none()
    );
    agent.progress = Some("지난 검증".into());
    agent.state.verb = RequestVerb::Stopped;
    assert!(
        header::of(&pane, Some(&agent), None, None)
            .progress
            .is_none()
    );
    agent.state.verb = RequestVerb::Working;
    assert!(
        header::of(&pane, Some(&agent), None, Some("mini"))
            .progress
            .is_none()
    );
}

/// B25, D-07, D-23: a blocked pane names its block in its own band, read or
/// not, a pane with work left keeps the stop band, and a pane that waits has
/// no band at all.
#[test]
fn pane_bands_name_a_block_and_a_stop_and_leave_a_wait_unmarked() {
    use crate::agent_state::{RequestVerb, header};
    let runtime = with_session();
    let mut agent = runtime.snapshot.navigator.agents[0].clone();
    let pane = pane("session", "/work/app");
    let band_of = |agent: &SidebarAgentSnapshot| header::of(&pane, Some(agent), None, None).band;
    agent.state.verb = RequestVerb::Blocked;
    assert_eq!(
        band_of(&agent).expect("a block has a band").kind,
        header::BandKind::Blocked
    );
    agent.state.verb = RequestVerb::Stopped;
    assert_eq!(
        band_of(&agent).expect("a stop has a band").kind,
        header::BandKind::Stopped
    );
    // A move to another account that did not happen is said over the work the
    // limit left, and never over a turn that goes on.
    agent.limit_stop = Some(crate::model::LimitStopSnapshot {
        failed: Some(crate::model::AgentSwitchFailedSnapshot {
            agent: None,
            to: None,
            code: "agent_switch_not_copied".into(),
        }),
        ..Default::default()
    });
    agent.turn.phase = crate::model::TurnPhase::Resting;
    let kind = |agent: &_| band_of(agent).map(|band| band.kind);
    assert_eq!(kind(&agent), Some(header::BandKind::Blocked));
    agent.state.verb = RequestVerb::Idle;
    assert_eq!(kind(&agent), Some(header::BandKind::Blocked));
    agent.state.verb = RequestVerb::Working;
    agent.turn.phase = crate::model::TurnPhase::Working;
    assert_eq!(kind(&agent), None);
    agent.limit_stop = None;
    agent.state.verb = RequestVerb::Stopped;
    agent.demand = "error".into();
    let read_block = band_of(&agent).expect("a read block keeps its band");
    assert_eq!(
        (read_block.kind, read_block.more),
        (header::BandKind::Blocked, 0)
    );
    agent.demand = "none".into();
    agent.state.verb = RequestVerb::Waiting;
    assert!(band_of(&agent).is_none(), "a wait is drawn without a band");
}

/// The second row is the operator's turn and nothing else: a pull request's
/// verb is its header chip's colour and a finished turn is the row's mark,
/// so neither draws a band (docs/UI_BEHAVIOR.md, Agent panes and the Agents explorer).
#[test]
fn pane_bands_leave_pull_requests_and_results_to_the_header() {
    use crate::agent_state::{RequestVerb, header};
    let runtime = with_session();
    let mut agent = runtime.snapshot.navigator.agents[0].clone();
    let pane = pane("session", "/work/app");
    for verb in [
        RequestVerb::Fix,
        RequestVerb::Review,
        RequestVerb::Result,
        RequestVerb::Idle,
    ] {
        agent.state.verb = verb;
        let header = header::of(&pane, Some(&agent), None, None);
        assert_eq!(
            (header.band, header.notice, header.working),
            (None, None, false),
            "{verb:?} has no band"
        );
    }
}

/// The second row leads with the turn's request while it shows the turn: an
/// ask, the agent working, or a finished turn the operator has not looked at,
/// which says its result, or a wait on working children, subagents or
/// background tasks. A read finished turn, any other wait and an idle pane
/// have no row (PRD pane-last-request
/// B1, B10, B11).
#[test]
fn pane_header_leads_with_the_request_only_while_its_row_shows_the_turn() {
    use crate::agent_state::{RequestVerb, header};
    use crate::request_view::{AgentRequestSnapshot, RequestLineSnapshot, RequestSender};
    let runtime = with_session();
    let mut agent = runtime.snapshot.navigator.agents[0].clone();
    let pane = pane("session", "/work/app");
    agent.request = Some(AgentRequestSnapshot {
        verb: RequestVerb::Working,
        verb_since_unix_ms: 0,
        line: Some("검증 끝, PR 올림".into()),
        end: None,
        request: Some(RequestLineSnapshot {
            text: "ㅇㅇ 그렇게 해".into(),
            cut: false,
            images: 0,
            at_unix_ms: 1,
            sender: RequestSender::Operator,
        }),
        request_summary: Some("제안대로 진행".into()),
        recent_turns: Vec::new(),
        later_by: None,
        pull_requests: Vec::new(),
        answer: None,
        letters: None,
    });
    let summary = Some(header::TurnRequest {
        text: Some("제안대로 진행".into()),
        images: 0,
    });
    agent.state.verb = RequestVerb::Working;
    assert_eq!(header::of(&pane, Some(&agent), None, None).request, summary);
    agent.state.verb = RequestVerb::Stopped;
    assert_eq!(header::of(&pane, Some(&agent), None, None).request, summary);
    agent.state.verb = RequestVerb::Result;
    agent.completed = true;
    agent.unread = true;
    let finished = header::of(&pane, Some(&agent), None, None);
    assert_eq!(
        (
            finished.finished,
            finished.progress.as_deref(),
            finished.request
        ),
        (true, Some("검증 끝, PR 올림"), summary.clone())
    );
    agent.unread = false;
    let read = header::of(&pane, Some(&agent), None, None);
    assert_eq!(
        (read.finished, read.progress, read.request),
        (false, None, None)
    );
    for verb in [RequestVerb::Waiting, RequestVerb::Idle, RequestVerb::Review] {
        agent.state.verb = verb;
        agent.unread = true;
        assert_eq!(
            header::of(&pane, Some(&agent), None, None).request,
            None,
            "{verb:?}"
        );
    }
    // The rows below rest, and their turn settles what they wait on as the
    // core's pass does (`agent_state::agent_turn::settle`).
    let head = |agent: &crate::model::SidebarAgentSnapshot| {
        let mut row = agent.clone();
        row.turn.phase = crate::model::TurnPhase::Resting;
        crate::agent_state::agent_turn::settle(&mut row);
        header::of(&pane, Some(&row), None, None)
    };
    // A wait on working children shows the request and their count; a wait
    // on anything else, or on children that no longer work, has no row.
    agent.state.verb = RequestVerb::Waiting;
    agent.wait = Some(crate::model::AgentWait::Children);
    agent.descendant_counts.working = 2;
    let waiting = head(&agent);
    assert_eq!(
        (
            waiting.waiting_on_children,
            waiting.request,
            waiting.progress
        ),
        (Some(2), summary.clone(), None)
    );
    agent.descendant_counts.working = 0;
    assert_eq!(head(&agent).waiting_on_children, None);
    agent.descendant_counts.working = 2;
    agent.wait = Some(crate::model::AgentWait::Background);
    let background = head(&agent);
    assert_eq!(
        (background.waiting_on_children, background.request),
        (None, None)
    );
    // Background tasks the session proves still run after the turn ended are
    // counted on the row with the request, the count the sidebar row says,
    // beside a children wait too and after a finished turn not looked at.
    agent.row_facts = Some(crate::request_view::RowFacts {
        record: crate::agent_state::agent_turn::Record::default().wake(1, 0, false),
        ..Default::default()
    });
    let background = head(&agent);
    assert_eq!(
        (background.waiting_on_background, background.request),
        (Some(1), summary.clone())
    );
    agent.wait = Some(crate::model::AgentWait::Children);
    let beside = head(&agent);
    assert_eq!(
        (beside.waiting_on_children, beside.waiting_on_background),
        (Some(2), Some(1))
    );
    // A finished turn waits on nothing; its tasks still count until it is
    // looked at.
    agent.state.verb = RequestVerb::Result;
    agent.wait = None;
    let finished = head(&agent);
    assert_eq!(
        (finished.finished, finished.waiting_on_background),
        (true, Some(1))
    );
    agent.unread = false;
    assert_eq!(head(&agent).waiting_on_background, None);
    agent.unread = true;
    agent.state.verb = RequestVerb::Waiting;
    agent.wait = Some(crate::model::AgentWait::Background);
    agent.row_facts = None;
    // A quiet agent waiting on its own subagents shows the request and their
    // count, beside its children's when it waits on them too; subagents of
    // an agent that waits on anything else are no wait of the head's.
    let activity = std::mem::replace(&mut agent.activity, "stopped".into());
    agent.subagents = 3;
    agent.wait = Some(crate::model::AgentWait::Subagents);
    let subagents = head(&agent);
    assert_eq!(
        (
            subagents.waiting_on_subagents,
            subagents.waiting_on_children,
            subagents.request
        ),
        (Some(3), None, summary.clone())
    );
    agent.wait = Some(crate::model::AgentWait::Children);
    let both = head(&agent);
    assert_eq!(
        (both.waiting_on_children, both.waiting_on_subagents),
        (Some(2), Some(3))
    );
    agent.wait = Some(crate::model::AgentWait::Background);
    assert_eq!(head(&agent).waiting_on_subagents, None);
    agent.subagents = 0;
    agent.set_activity(activity);
    agent.wait = None;
    // A pane whose terminal is not live shows no turn.
    agent.state.verb = RequestVerb::Working;
    assert_eq!(
        header::of(&pane, Some(&agent), None, Some("mini")).request,
        None
    );
}

/// A question stays the operator's turn after they look at the pane: the
/// band keeps asking, the same as before, until a reply moves the agent on.
#[test]
fn a_read_question_keeps_its_band_until_it_is_answered() {
    use crate::agent_state::{RequestVerb, header};
    let runtime = with_session();
    let mut agent = runtime.snapshot.navigator.agents[0].clone();
    let pane = pane("session", "/work/app");
    agent.demand = "question".into();
    agent.detail = Some("배포 전에 main에 먼저 머지할까요?".into());
    agent.unread = true;
    agent.state.verb = RequestVerb::Answer;
    let unread = header::of(&pane, Some(&agent), None, None).band.unwrap();
    assert_eq!(
        (unread.kind, unread.reason.as_deref()),
        (
            header::BandKind::Answer,
            Some("배포 전에 main에 먼저 머지할까요?")
        )
    );
    // Reading the pane takes the Answer verb away from the row (Seen), but
    // the question has not been answered.
    agent.unread = false;
    for verb in [RequestVerb::Idle, RequestVerb::Review] {
        agent.state.verb = verb;
        let read = header::of(&pane, Some(&agent), None, None).band.unwrap();
        assert_eq!(read, unread, "{verb:?}");
    }
    // The reply puts the agent to work, and the band goes.
    agent.state.verb = RequestVerb::Working;
    assert!(header::of(&pane, Some(&agent), None, None).band.is_none());
    agent.demand = "none".into();
    agent.state.verb = RequestVerb::Idle;
    assert!(header::of(&pane, Some(&agent), None, None).band.is_none());
}

#[test]
fn pane_notices_keep_idle_and_ci_wait_quiet_and_distinguish_failed_exits() {
    use crate::agent_state::{RequestVerb, header};
    let runtime = with_session();
    let mut agent = runtime.snapshot.navigator.agents[0].clone();
    let pane = pane("session", "/work/app");
    for verb in [RequestVerb::Idle, RequestVerb::Waiting] {
        agent.state.verb = verb;
        let result = header::of(&pane, Some(&agent), None, None);
        assert!(!result.working);
        assert!(result.band.is_none());
        assert!(result.notice.is_none());
    }
    for (code, kind, tone) in [
        (0, "terminated", header::NoticeTone::Muted),
        (7, "exit", header::NoticeTone::Error),
    ] {
        let terminal = TerminalPaneSnapshot {
            closed: true,
            exit_code: Some(code),
            ..Default::default()
        };
        let notice = header::of(&pane, Some(&agent), Some(&terminal), None)
            .notice
            .unwrap();
        assert_eq!(
            (notice.kind.as_str(), notice.tone, notice.exit_code),
            (kind, tone, Some(code))
        );
    }
}

/// A stopped root that asked a question the operator has read.
fn with_read_question() -> Runtime {
    let mut runtime = with_session();
    let row = &mut runtime.snapshot.navigator.agents[0];
    row.demand = "question".into();
    row.unread = false;
    row.completed = false;
    row.changed_at_unix_ms = Some(5);
    runtime.sync_session_state();
    runtime
}

#[test]
fn a_read_question_waits_in_revisit_until_done_puts_it_away() {
    // PRD revisit-group B2, B11, B16.
    let mut runtime = with_read_question();
    let _dirs = hold_dirs(&mut runtime);
    let row = &runtime.snapshot.navigator.agents[0];
    assert_eq!(row.group, "seen");
    let revisit = row.revisit.expect("a read question waits in 다시 볼 것");
    assert!(revisit.read_ask && !revisit.starred);
    assert!(runtime.finish_revisit("session"));
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_none());
    let saved = persistence::load(&runtime.state_path).0;
    assert_eq!(
        saved.revisit_sessions["session"].dismissed_ask_since,
        Some(5)
    );
    assert!(
        !runtime.finish_revisit("session"),
        "a second 다 봤음 changes nothing"
    );
    // The next ask stands again.
    runtime.snapshot.navigator.agents[0].changed_at_unix_ms = Some(9);
    runtime.sync_session_state();
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_some());
}

#[test]
fn a_star_holds_a_quiet_task_survives_restart_and_done_takes_it() {
    // B6, B11, B12, B16.
    let mut runtime = with_session();
    let _dirs = hold_dirs(&mut runtime);
    runtime.snapshot.navigator.agents[0].unread = false;
    runtime.sync_session_state();
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_none());
    assert!(runtime.star_session("session"));
    let revisit = runtime.snapshot.navigator.agents[0].revisit.unwrap();
    assert!(revisit.starred && !revisit.read_ask);
    let at = runtime.snapshot.ui_state.revisit_sessions["session"].starred_at_unix_ms;
    assert!(
        !runtime.star_session("session"),
        "a second ★ changes nothing"
    );
    assert_eq!(
        persistence::load(&runtime.state_path).0.revisit_sessions["session"].starred_at_unix_ms,
        at
    );
    assert!(runtime.finish_revisit("session"));
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_none());
    assert!(
        persistence::load(&runtime.state_path)
            .0
            .revisit_sessions
            .is_empty()
    );
}

#[test]
fn an_unread_question_never_waits_read_and_a_read_block_waits_as_a_read_question() {
    // B3, B4: the current state wins. Operator decision 2026-11-23: a block
    // the operator read leaves Needs You as every ask does, so it waits read
    // with them; a pane blocked on its own prompt holds Needs You instead.
    let mut runtime = with_read_question();
    runtime.snapshot.navigator.agents[0].unread = true;
    runtime.sync_session_state();
    assert_eq!(runtime.snapshot.navigator.agents[0].group, "needs_you");
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_none());
    let row = &mut runtime.snapshot.navigator.agents[0];
    row.demand = "error".into();
    row.unread = false;
    runtime.sync_session_state();
    let row = &runtime.snapshot.navigator.agents[0];
    assert_eq!(row.group, "seen");
    assert!(row.revisit.is_some_and(|r| r.read_ask && !r.starred));
    let row = &mut runtime.snapshot.navigator.agents[0];
    row.blocked = true;
    runtime.sync_session_state();
    let row = &runtime.snapshot.navigator.agents[0];
    assert_eq!(row.group, "needs_you");
    assert!(row.revisit.is_none());
}

#[test]
fn resolving_puts_the_star_away_and_a_failed_save_keeps_the_row_as_it_was() {
    // B17, B23.
    let mut runtime = with_session();
    let _dirs = hold_dirs(&mut runtime);
    runtime.snapshot.navigator.agents[0].unread = false;
    assert!(runtime.star_session("session"));
    assert!(runtime.resolve_session("session", ResolveSource::Operator));
    assert!(runtime.snapshot.ui_state.revisit_sessions.is_empty());
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_none());

    let mut runtime = with_session();
    let occupied = runtime.state_path.with_file_name("occupied");
    std::fs::write(&occupied, b"not a directory").unwrap();
    runtime.state_path = occupied.join("state.json");
    runtime.star_session("session");
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_none());
    assert!(runtime.pending_revisit.is_empty());
    assert_eq!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .map(|e| e.kind.as_str()),
        Some("revisit.save_failed")
    );
}

#[test]
fn a_new_conversation_in_the_pane_drops_its_mark() {
    // D-11: a mark belongs to the session it was written for, and a
    // conversation reported only after the ★ keeps it.
    let mut runtime = with_session();
    let _dirs = hold_dirs(&mut runtime);
    runtime.snapshot.navigator.agents[0].unread = false;
    runtime.snapshot.navigator.agents[0].lineage_session = None;
    assert!(runtime.star_session("session"));
    runtime.snapshot.navigator.agents[0].lineage_session = Some("first".into());
    runtime.sync_session_state();
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_some());
    assert_eq!(
        runtime.snapshot.ui_state.revisit_sessions["session"]
            .session
            .as_deref(),
        Some("first")
    );
    runtime.snapshot.navigator.agents[0].lineage_session = Some("another".into());
    runtime.sync_session_state();
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_none());
    assert!(runtime.snapshot.ui_state.revisit_sessions.is_empty());
}

#[test]
fn the_phone_row_carries_a_read_question_read_and_the_operators_star() {
    // needs-you-cleanup B13: ☆ puts a read question off to 다시 볼 것; read
    // and not put off, it is drawn read (operator decision 2026-11-23,
    // replacing B11). Where the task stands is its card's, the desktop's and
    // the phone's alike (`runtime/tests/phone_task_list.rs`).
    let mut runtime = with_read_question();
    let row = &runtime.snapshot.navigator.agents[0];
    let phone =
        crate::agent_state::phone::project(&json!({"navigator": {"agents": [row]}}), "local");
    let listed = phone.agents().next().unwrap();
    assert!(listed.read);
    // Only the operator's ★ draws a star on the phone, and a row without one says nothing of it.
    assert!(!listed.starred);
    assert!(
        serde_json::to_value(listed)
            .unwrap()
            .get("starred")
            .is_none()
    );
    let _dirs = hold_dirs(&mut runtime);
    assert!(runtime.star_session("session"));
    let row = &runtime.snapshot.navigator.agents[0];
    let phone =
        crate::agent_state::phone::project(&json!({"navigator": {"agents": [row]}}), "local");
    let listed = phone.agents().next().unwrap();
    assert_eq!((listed.read, listed.starred), (false, true));
    assert_eq!(
        serde_json::to_value(listed).unwrap()["starred"],
        json!(true)
    );
}

#[test]
fn a_read_approval_waits_like_a_question() {
    // B5, D-13.
    let mut runtime = with_read_question();
    runtime.snapshot.navigator.agents[0].demand = "approval".into();
    runtime.sync_session_state();
    assert!(
        runtime.snapshot.navigator.agents[0]
            .revisit
            .is_some_and(|r| r.read_ask)
    );
}

#[test]
fn a_closed_pane_takes_its_mark_and_a_star_past_the_cap_is_refused() {
    // B16, B22.
    let mut runtime = with_session();
    let _dirs = hold_dirs(&mut runtime);
    assert!(runtime.star_session("session"));
    runtime.prune_resolved_sessions(|pane| pane == "session");
    assert!(runtime.snapshot.ui_state.revisit_sessions.is_empty());
    assert!(runtime.pending_revisit.is_empty());

    for index in 0..crate::agent_state::sessions::MAX_STARRED_SESSIONS {
        runtime.snapshot.ui_state.revisit_sessions.insert(
            format!("other-{index}"),
            crate::agent_state::sessions::RevisitMark {
                starred_at_unix_ms: Some(1),
                ..Default::default()
            },
        );
    }
    runtime.star_session("session");
    assert!(
        !runtime
            .snapshot
            .ui_state
            .revisit_sessions
            .contains_key("session")
    );
    assert_eq!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .map(|e| e.kind.as_str()),
        Some("revisit.capacity")
    );
}

#[test]
fn resolving_a_read_question_takes_it_out_of_revisit() {
    // B17, D-14.
    let mut runtime = with_read_question();
    let _dirs = hold_dirs(&mut runtime);
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_some());
    assert!(runtime.resolve_session("session", ResolveSource::Operator));
    assert!(runtime.snapshot.navigator.agents[0].revisit.is_none());
}

#[test]
fn a_star_on_an_unread_question_reads_it_and_puts_it_off_to_revisit() {
    // needs-you-cleanup B13: ☆ on an ask in 내 차례 reads it, so it stops
    // calling for attention, and moves it to 다시 볼 것.
    let mut runtime = with_status("idle");
    runtime.refresh_pane_read_state();
    let row = &mut runtime.snapshot.navigator.agents[0];
    row.demand = "question".into();
    row.changed_at_unix_ms = Some(5);
    runtime.refresh_pane_read_state();
    runtime.sync_session_state();
    let row = &runtime.snapshot.navigator.agents[0];
    assert_eq!((row.unread, row.group.as_str()), (true, "needs_you"));
    let _dirs = hold_dirs(&mut runtime);
    assert!(runtime.star_session("session"));
    let row = &runtime.snapshot.navigator.agents[0];
    assert!(!row.unread, "the star read it");
    assert_ne!(row.group, "needs_you");
    assert!(row.revisit.is_some_and(|r| r.starred && r.read_ask));
}

/// The board opens a finished turn's conversation beside its card, which reads
/// it as its pane's focus would; an ask opened there is not read, so it
/// stays in 내 차례 until it is answered.
#[test]
fn a_finished_turn_opened_beside_the_board_is_read_and_an_ask_is_not() {
    let event = |kind: &str| {
        serde_json::to_vec(&json!({
            "schema_version": SCHEMA_VERSION, "kind": kind, "payload": {"pane_id": "session"}
        }))
        .unwrap()
    };
    let mut runtime = with_session();
    runtime.refresh_pane_read_state();
    assert_eq!(runtime.snapshot.navigator.agents[0].group, "done");
    assert!(runtime.dispatch_json(&event("session_read")));
    assert_eq!(runtime.snapshot.navigator.agents[0].group, "seen");
    assert!(!runtime.dispatch_json(&event("session_read")));

    let mut runtime = with_status("idle");
    runtime.refresh_pane_read_state();
    let row = &mut runtime.snapshot.navigator.agents[0];
    row.demand = "question".into();
    row.changed_at_unix_ms = Some(5);
    runtime.refresh_pane_read_state();
    runtime.sync_session_state();
    assert_eq!(runtime.snapshot.navigator.agents[0].group, "needs_you");
    assert!(!runtime.dispatch_json(&event("session_read")));
    assert_eq!(runtime.snapshot.navigator.agents[0].group, "needs_you");
}

#[test]
fn putting_away_a_read_question_records_one_signal_with_ids_only() {
    // needs-you-cleanup B23: 치우기 on an unanswered ask is a sign the
    // question verdict may have been wrong; nothing on screen says so.
    let mut runtime = with_read_question();
    let _dirs = hold_dirs(&mut runtime);
    let (put_away, events) = crate::diagnostics::capture(|| runtime.finish_revisit("session"));
    assert!(put_away);
    let signals: Vec<_> = events
        .iter()
        .filter(|event| event["kind"] == "verdict.ask_put_away")
        .collect();
    assert_eq!(signals.len(), 1);
    assert_eq!(
        (
            &signals[0]["pane_id"],
            &signals[0]["turn"],
            &signals[0]["ask"]
        ),
        (&json!("session"), &json!(5), &json!("question"))
    );
    let (_, again) = crate::diagnostics::capture(|| runtime.finish_revisit("session"));
    assert!(
        !again
            .iter()
            .any(|event| event["kind"] == "verdict.ask_put_away")
    );
}

/// mission-17: the pull requests a child made stay on its live parent's row
/// once the child has ended, from the link record's summary, and a summary
/// that does not move them publishes nothing.
#[test]
fn a_summary_lays_an_ended_childs_pull_request_on_its_parents_row() {
    let mut runtime = runtime();
    let _dirs = hold_dirs(&mut runtime);
    runtime.snapshot.navigator.agents = project_agents(serde_json::from_value(json!({
        "agents": [{"pane_id":"lead", "agent":"claude", "agent_status":"idle", "state_change_seq":1}]
    })).unwrap()).agents;
    runtime.snapshot.navigator.agents[0].session_id = Some("s-lead".into());
    runtime.sync_session_state();
    assert_eq!(runtime.snapshot.navigator.agents[0].pulls, None);
    let session = |id: &str| crate::links::ledger::SessionIdentity {
        device_id: runtime.node.to_string(),
        agent: "claude".into(),
        session_id: id.into(),
    };
    let ended = crate::links::ledger::SessionWorkSummary {
        session: session("s-ended"),
        title: "ended child".into(),
        fallback_title: String::new(),
        native_title: None,
        manual_title: None,
        cwd: None,
        ended_at_unix_ms: Some(1),
        open_missed: 0,
        subtree_open_missed: 0,
        thread: None,
        missed: Vec::new(),
        asks: Vec::new(),
        ask_put_away_at_unix_ms: None,
        last_line: None,
        committed_at_unix_ms: None,
        parent: Some(session("s-lead")),
    };
    let project = crate::links::ProjectLinkSummary {
        work: vec![ended],
        creators: vec![crate::links::ledger::OutputCreator {
            source: session("s-ended"),
            kind: "pr".into(),
            repository: "acme/app".into(),
            number: 1812,
            url: "https://github.com/acme/app/pull/1812".into(),
            title: "Fix the wake handoff".into(),
            state: "merged".into(),
            last_read_at_unix_ms: Some(5_000),
        }],
        ..Default::default()
    };
    assert!(runtime.ingest_link_summaries([("project".to_owned(), project.clone())].into()));
    let list = runtime.snapshot.navigator.agents[0]
        .pulls
        .clone()
        .expect("the lead lists its child's PR");
    let shown: Vec<_> = list
        .pulls
        .iter()
        .map(|pull| (pull.number, pull.state, pull.own))
        .collect();
    assert_eq!(shown, [(1812, crate::model::PrState::Merged, false)]);
    assert_eq!(list.pulls[0].holders, ["ended child"]);
    assert!(!runtime.ingest_link_summaries([("project".to_owned(), project)].into()));
    assert!(
        !runtime.sync_session_state(),
        "an unchanged list publishes nothing"
    );
}

/// The review of #1859: a lineage whose only pull request lies past the
/// 2,000-session walk drew no list and logged nothing; the crossing is
/// logged though the list stays empty.
#[test]
fn a_lineage_past_the_walk_is_logged_when_its_only_pull_request_lies_beyond() {
    let mut runtime = runtime();
    let _dirs = hold_dirs(&mut runtime);
    runtime.snapshot.navigator.agents = project_agents(serde_json::from_value(json!({
        "agents": [{"pane_id":"lead", "agent":"claude", "agent_status":"idle", "state_change_seq":1}]
    })).unwrap()).agents;
    runtime.snapshot.navigator.agents[0].session_id = Some("s-0".into());
    let session = |index: usize| crate::links::ledger::SessionIdentity {
        device_id: runtime.node.to_string(),
        agent: "claude".into(),
        session_id: format!("s-{index}"),
    };
    let last = crate::agent_state::work::family::SESSION_LIMIT + 1;
    let project = crate::links::ProjectLinkSummary {
        work: (1..=last)
            .map(|index| crate::links::ledger::SessionWorkSummary {
                session: session(index),
                title: format!("step {index}"),
                fallback_title: String::new(),
                native_title: None,
                manual_title: None,
                cwd: None,
                ended_at_unix_ms: Some(1),
                open_missed: 0,
                subtree_open_missed: 0,
                thread: None,
                missed: Vec::new(),
                asks: Vec::new(),
                ask_put_away_at_unix_ms: None,
                last_line: None,
                committed_at_unix_ms: None,
                parent: Some(session(index - 1)),
            })
            .collect(),
        creators: vec![crate::links::ledger::OutputCreator {
            source: session(last),
            kind: "pr".into(),
            repository: "acme/app".into(),
            number: 7,
            url: "https://github.com/acme/app/pull/7".into(),
            title: "Past the walk".into(),
            state: "merged".into(),
            last_read_at_unix_ms: Some(5_000),
        }],
        ..Default::default()
    };
    let (_, logged) = crate::diagnostics::capture(|| {
        runtime.ingest_link_summaries([("project".to_owned(), project)].into())
    });
    assert_eq!(runtime.snapshot.navigator.agents[0].pulls, None);
    let crossings: Vec<_> = logged
        .iter()
        .filter(|record| record["kind"] == "pulls.capacity")
        .collect();
    assert_eq!(crossings.len(), 1, "{logged:?}");
    assert_eq!(crossings[0]["pane_id"], "lead");
    assert_eq!(crossings[0]["lineage_capped"], true);
    assert_eq!(crossings[0]["omitted"], 0);
}

/// A letter to a pane lays its turn card's letters on the row as the ledger
/// is published, and a delivery step that changes no card line lays nothing
/// again (`delivery::correspondence`).
#[test]
fn a_published_letter_reaches_the_rows_turn_card_and_a_step_of_it_does_not_move_the_row() {
    let mut runtime = with_status("idle");
    runtime.snapshot.navigator.agents[0].row_facts = Some(crate::request_view::RowFacts {
        operator_request: Some(crate::labels::facts::Request {
            text: "리뷰 맡겨".into(),
            offset: Some(1),
            cut: false,
            images: 0,
            at_unix_ms: 1_000,
            requester: crate::labels::facts::Requester::Operator,
            first: true,
        }),
        ..Default::default()
    });
    assert!(runtime.sync_request_rows());
    let letters = |runtime: &Runtime| {
        runtime.snapshot.navigator.agents[0]
            .request
            .as_ref()
            .and_then(|request| request.letters.clone())
    };
    assert_eq!(letters(&runtime), None);
    let mut letter: crate::delivery::ledger::Letter = serde_json::from_value(json!({
        "id": "letter-1", "intent": "review", "kind": "block", "body": "막혔습니다\n자세히",
        "sender": {"pane_id": "child", "name": "reviewer", "kind": "claude", "device_id": "d", "session": "s"},
        "recipient": {"pane_id": "session", "name": "lead", "kind": "codex", "device_id": "d", "session": "t"},
        "state": "pending", "waiting_answer": true, "reply_to": null,
        "created_at_unix_ms": 2_000, "finished_at_unix_ms": null, "bell_errors": 0, "bell_sent": false
    }))
    .unwrap();
    let mut ledger = crate::delivery::ledger::Ledger {
        next_id: 2,
        letters: vec![letter.clone()],
        ..Default::default()
    };
    assert!(runtime.publish_delivery(std::sync::Arc::new(ledger.clone()), false));
    let shown = letters(&runtime).expect("the letter came after the request");
    assert_eq!(
        (shown.total, shown.recent[0].line.as_deref()),
        (1, Some("막혔습니다"))
    );
    // Its delivery moves no line of the card.
    letter.state = crate::delivery::ledger::State::Delivered;
    ledger.letters = vec![letter];
    let before = runtime.snapshot.navigator.agents.clone();
    runtime.publish_delivery(std::sync::Arc::new(ledger), false);
    assert_eq!(runtime.snapshot.navigator.agents, before);
}

fn two_sessions() -> Runtime {
    let mut runtime = runtime();
    runtime.snapshot.navigator.agents = project_agents(serde_json::from_value(json!({
        "agents": [
            {"pane_id":"lead", "agent":"claude", "agent_status":"idle", "state_change_seq":1},
            {"pane_id":"worker", "agent":"claude", "agent_status":"working", "state_change_seq":2},
        ]
    })).unwrap()).agents;
    runtime
}

fn pinned_at(runtime: &Runtime, pane: &str) -> Option<u64> {
    runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|row| row.pane_id == pane)
        .and_then(|row| row.pinned_at_unix_ms)
}

/// with-hide/hide#3587: Pin on a session's row lays the pin on the row and
/// keeps it across a save; pinning twice keeps the first place, Unpin takes
/// it off, and a pane that closes takes its pin with it.
#[test]
fn a_pinned_session_keeps_its_pin_on_its_row_until_unpinned_or_its_pane_closes() {
    let mut runtime = two_sessions();
    let _dirs = hold_dirs(&mut runtime);
    assert!(runtime.set_session_pinned("lead", true));
    let first = pinned_at(&runtime, "lead").expect("the row carries its pin");
    assert!(
        !runtime.set_session_pinned("lead", true),
        "pinned twice keeps its place"
    );
    assert_eq!(pinned_at(&runtime, "lead"), Some(first));
    assert!(runtime.set_session_pinned("worker", true));
    assert!(
        pinned_at(&runtime, "worker").unwrap() > first,
        "a later pin stands after an earlier one"
    );
    assert_eq!(
        runtime.snapshot.ui_state.pinned_sessions.get("lead"),
        Some(&first)
    );
    assert!(!runtime.set_session_pinned("gone", true));
    assert!(
        !runtime
            .snapshot
            .ui_state
            .pinned_sessions
            .contains_key("gone")
    );

    assert!(runtime.set_session_pinned("worker", false));
    assert_eq!(pinned_at(&runtime, "worker"), None);
    assert!(!runtime.set_session_pinned("worker", false));

    runtime.prune_resolved_sessions(|pane| pane == "lead");
    assert!(runtime.snapshot.ui_state.pinned_sessions.is_empty());
}

/// with-hide/hide#3587: the cap refuses the pin past it, says so, and takes
/// nothing from the pins there are.
#[test]
fn a_pin_past_the_cap_is_refused_and_the_earlier_pins_remain() {
    let mut runtime = runtime();
    let panes: Vec<String> = (0..=MAX_PINNED_SESSIONS)
        .map(|at| format!("p{at}"))
        .collect();
    let agents: Vec<_> = panes
        .iter()
        .map(|pane| {
            json!({"pane_id": pane, "agent": "claude", "agent_status": "idle", "state_change_seq": 1})
        })
        .collect();
    runtime.snapshot.navigator.agents =
        project_agents(serde_json::from_value(json!({ "agents": agents })).unwrap()).agents;
    let _dirs = hold_dirs(&mut runtime);
    let (past, held) = panes.split_last().unwrap();
    for pane in held {
        assert!(runtime.set_session_pinned(pane, true));
    }
    assert!(runtime.snapshot.status.last_error.is_none());
    let before = runtime.snapshot.ui_state.pinned_sessions.clone();
    assert_eq!(before.len(), MAX_PINNED_SESSIONS);

    runtime.set_session_pinned(past, true);
    assert_eq!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("session_pin.capacity")
    );
    assert_eq!(runtime.snapshot.ui_state.pinned_sessions, before);
    assert_eq!(pinned_at(&runtime, past), None);
}

/// Work that waits for a save finds the state it was asked with on disk,
/// one asked while another save runs included.
#[test]
fn work_that_waits_for_a_save_finds_its_own_state_on_disk() {
    fn told(tell: &std::sync::mpsc::Sender<(bool, Option<u32>)>, runtime: &Runtime, saved: bool) {
        let disk = crate::persistence::load(&runtime.state_path).0;
        tell.send((saved, disk.agent_sleep_after_hours)).unwrap();
    }
    let shared = SharedRuntime::new(runtime());
    let (tell, saves) = std::sync::mpsc::channel();
    {
        let mut guard = shared.lock().unwrap();
        guard.install_worker_context(shared.weak(), ChangeNotifier::noop());
        guard.snapshot.ui_state.agent_sleep_after_hours = Some(2);
        guard.after_saved(move |runtime, saved| {
            told(&tell, runtime, saved);
            // The save thread still runs, and wrote the state before this.
            runtime.snapshot.ui_state.agent_sleep_after_hours = Some(4);
            runtime.after_saved(move |runtime, saved| told(&tell, runtime, saved));
        });
    }
    let next = || saves.recv_timeout(Duration::from_secs(10));
    assert_eq!(next(), Ok((true, Some(2))));
    assert_eq!(next(), Ok((true, Some(4))));
}
