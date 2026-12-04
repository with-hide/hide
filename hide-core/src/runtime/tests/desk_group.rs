use super::workspace_view::with_new_views;
use super::*;
use crate::agent_groups::GroupRole;
use crate::coordination::started::tests::{Child, register, spawn};
use crate::delivery::Actor;
use crate::delivery::ledger::Ledger;
use crate::model::{AgentGroupSnapshot, DeskJobActivity, DeskJobState};
use serde_json::{Value, json};

// Expected outcomes come from PRD Desk 1차 B20, B37 and B38 and the
// operator's decision of 2026-12-04: a session a bot thread started goes
// into its bot's group, in its thread's one tab, without changing the screen
// in front; the operator's move out of the group and close are kept.
const PATH: &str = "/desk-group";
const TABS: [&str; 4] = ["w-order:t1", "w-order:t2", "w-order:t3", "w-order:t4"];

/// A runtime running Hide Bot with one checkout of four tabs, the first in
/// front, in which thread 1 (the default bot's) started a session in the
/// pane of the second tab.
fn setup() -> Runtime {
    setup_in(&[TABS[1]])
}

/// The same runtime with thread 1's sessions in the panes of `tabs`, started
/// in that order.
fn setup_in(tabs: &[&str]) -> Runtime {
    let (runtime, _) = tab_order_runtime(PATH);
    let mut runtime = with_new_views(runtime, "desk-group");
    runtime.live = Some(FakeEngine::absent().live());
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    runtime.start_test_desk();
    let thread = runtime.test_new_thread();
    let mut ledger = Ledger::default();
    let actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
    let origin = register(&mut ledger, &actor);
    for (at, tab) in tabs.iter().enumerate() {
        let pane = format!("{tab}:p");
        let branch = format!("fix{at}");
        spawn(
            &mut ledger,
            &actor,
            &origin,
            true,
            None,
            &branch,
            Child {
                machine: crate::node::TEST_NODE,
                pane: &pane,
                session: &branch,
            },
        )
        .unwrap();
        runtime.test_thread_started(thread, None, &format!("intent-{branch}"));
    }
    install(&mut runtime, ledger);
    thread_rows(&mut runtime, thread, tabs);
    runtime
}

/// The ledger as the core installs it.
fn install(runtime: &mut Runtime, ledger: Ledger) {
    let ledger = Arc::new(ledger);
    runtime.hide_started = crate::coordination::started::hide_started(&ledger);
    runtime.delivery_ledger = Ok(ledger);
}

/// Thread `thread`'s sessions' rows, one per tab of `tabs`, as the rows'
/// pass lays them (`lay_bot_work`).
fn thread_rows(runtime: &mut Runtime, thread: u64, tabs: &[&str]) {
    let agents: Vec<Value> = tabs
        .iter()
        .map(|tab| {
            json!({"pane_id": format!("{tab}:p"), "workspace_id": "w-order", "tab_id": tab,
                   "terminal_id": tab, "revision": 1, "focused": false,
                   "agent_status": "working", "agent": "claude", "name": "child-fix",
                   "cwd": PATH, "state_change_seq": 1})
        })
        .collect();
    let payload: crate::sidebar::SessionSnapshotPayload =
        serde_json::from_value(json!({ "agents": agents })).unwrap();
    runtime.snapshot.navigator.agents = crate::sidebar::project_agents(payload).agents;
    for row in &mut runtime.snapshot.navigator.agents {
        row.bot_thread = Some(thread);
    }
}

/// Runs the step that places panes, as an engine update does.
fn place(runtime: &mut Runtime) {
    runtime.relocate_delegated_child_panes();
    runtime.sync_workspace_view();
}

fn groups(runtime: &Runtime) -> (Option<String>, Vec<AgentGroupSnapshot>) {
    let layout = runtime
        .snapshot()
        .workspace_view
        .as_ref()
        .unwrap()
        .agent_layout
        .as_ref()
        .unwrap();
    (layout.group_id.clone(), layout.groups.clone())
}

/// The bot's group, as a window reads it.
fn bot_group(runtime: &Runtime, bot: &str) -> Option<AgentGroupSnapshot> {
    groups(runtime)
        .1
        .into_iter()
        .find(|group| group.role == Some(GroupRole::Desk) && group.bot.as_deref() == Some(bot))
}

fn job_state(runtime: &Runtime) -> DeskJobState {
    runtime.snapshot.desk_jobs.as_ref().unwrap().jobs[0].state
}

fn move_tab(runtime: &mut Runtime, group: Option<&str>) {
    let mut payload: Value = json!({"action": "move", "tab_id": TABS[1], "request_id": "move"});
    if let Some(group) = group {
        payload["group_id"] = json!(group);
    }
    payload["workspace"] = json!({"device_id": crate::node::TEST_NODE, "path": PATH});
    runtime.dispatch_json(&explorer_event("agent_group", payload));
    runtime.sync_workspace_view();
}

/// The engine's session with `joined`'s pane moved into `into`'s tab, to
/// the right of its pane, and `joined`'s own tab gone, as a join leaves it.
fn joined_payload(into: &str, joined: &str) -> crate::sidebar::SessionSnapshotPayload {
    let left: Vec<&str> = TABS.iter().copied().filter(|tab| *tab != joined).collect();
    let rect = |x: u32, width: u32| json!({"x": x, "y": 0, "width": width, "height": 24});
    let layouts: Vec<Value> = left
        .iter()
        .map(|tab| {
            let mut panes = vec![json!({"pane_id": format!("{tab}:p"), "rect": rect(0, 80)})];
            let mut splits = Vec::new();
            if *tab == into {
                panes = vec![
                    json!({"pane_id": format!("{tab}:p"), "rect": rect(0, 40)}),
                    json!({"pane_id": format!("{joined}:p"), "rect": rect(40, 40)}),
                ];
                splits.push(json!({"direction": "right", "ratio": 0.5, "rect": rect(0, 80)}));
            }
            json!({"workspace_id": "w-order", "tab_id": tab, "zoomed": false,
                   "area": rect(0, 80), "focused_pane_id": format!("{tab}:p"),
                   "panes": panes, "splits": splits})
        })
        .collect();
    let panes: Vec<Value> = TABS
        .iter()
        .map(|tab| json!({"pane_id": format!("{tab}:p"), "cwd": PATH}))
        .collect();
    let tabs: Vec<Value> = left
        .iter()
        .map(|tab| {
            json!({"workspace_id": "w-order", "tab_id": tab, "label": "",
                   "number": tab.rsplit(":t").next().unwrap().parse::<u32>().unwrap()})
        })
        .collect();
    crate::sidebar::owned_label_fixture(json!({
        "agents": [],
        "focused_workspace_id": "w-order",
        "focused_pane_id": format!("{}:p", TABS[0]),
        "workspaces": [{"workspace_id": "w-order", "label": "order", "active_tab_id": TABS[0]}],
        "tabs": tabs,
        "panes": panes,
        "layouts": layouts
    }))
    .unwrap()
}

#[test]
fn a_thread_s_first_session_makes_its_tab_in_its_bot_s_group_and_the_screen_stays() {
    let mut runtime = setup();
    let thread = runtime.test_thread();
    let (selected, _) = groups(&runtime);
    place(&mut runtime);
    runtime.refresh_desk_jobs();

    let (after, _) = groups(&runtime);
    assert_eq!(after, selected, "the group in front does not move");
    let group = bot_group(&runtime, "hide").expect("the bot's group was made");
    assert_eq!(group.name.as_deref(), Some("Hide"), "named after its bot");
    assert_eq!(group.tabs, [TABS[1]]);
    assert_eq!(
        group.threads,
        [crate::model::AgentGroupThreadSnapshot {
            thread,
            tab_id: TABS[1].into()
        }]
    );
    assert_eq!(job_state(&runtime), DeskJobState::Open);
    assert!(
        runtime.pane_relocations_in_flight.is_empty(),
        "no engine move"
    );

    // A second pass places nothing again.
    place(&mut runtime);
    let (_, again) = groups(&runtime);
    assert_eq!(
        again
            .iter()
            .filter(|group| group.role == Some(GroupRole::Desk))
            .count(),
        1
    );
}

/// The tab in front is the thread's first session: it stays on screen, so
/// the group in front is the bot's group it went into, never the one it left
/// empty (with-hide/hide-private#466).
#[test]
fn a_thread_s_first_session_in_the_tab_in_front_stays_on_screen_in_its_bot_s_group() {
    let mut runtime = setup_in(&[TABS[0]]);
    // The group in front and the tab it shows.
    let shown = |runtime: &Runtime| {
        let view = runtime
            .workspace_views
            .as_ref()
            .unwrap()
            .views
            .get(crate::node::TEST_NODE, PATH)
            .unwrap();
        (
            view.agent_groups.selected.clone(),
            view.selected_agent_layout().active().map(str::to_owned),
        )
    };
    assert_eq!(shown(&runtime), (None, Some(TABS[0].to_owned())));
    place(&mut runtime);
    // The engine's next answer can land before the next publish follows the
    // focused tab, and it reads whatever group is in front then.
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();

    let group = bot_group(&runtime, "hide").expect("the bot's group was made");
    assert_eq!(group.tabs, [TABS[0]]);
    assert_eq!(
        shown(&runtime),
        (group.id.clone(), Some(TABS[0].to_owned()))
    );
}

/// Operator decision 2026-12-04: every later session of the thread is split
/// into its tab, one at a time, halving the largest pane, the newest of
/// equal ones (drawing 3-b); a tab no window measured reads at a window's
/// usual shape, so the second session goes to the first's right and the
/// third below the second.
#[test]
fn a_thread_s_later_sessions_join_its_tab_one_at_a_time() {
    let mut runtime = setup_in(&[TABS[1], TABS[2], TABS[3]]);
    let thread = runtime.test_thread();
    let into = |runtime: &Runtime, pane: &str| {
        runtime
            .pane_relocations_in_flight
            .get(pane)
            .map(|asked| asked.into.clone())
    };
    let join = |runtime: &mut Runtime, pane: &str| match runtime.desk_thread_place(pane, thread) {
        crate::runtime::desk::thread_tab::ThreadPlace::Join(join) => {
            (join.tab, join.target, join.down)
        }
        _ => panic!("{pane} joins its thread's tab"),
    };
    place(&mut runtime);
    let group = bot_group(&runtime, "hide").unwrap();
    assert_eq!(group.tabs, [TABS[1]], "the first session made the tab");
    assert_eq!(
        into(&runtime, "w-order:t3:p"),
        Some(Some(TABS[1].to_owned()))
    );
    assert_eq!(
        into(&runtime, "w-order:t4:p"),
        None,
        "the tab takes one move at a time"
    );
    assert_eq!(
        join(&mut runtime, "w-order:t3:p"),
        (TABS[1].to_owned(), "w-order:t2:p".to_owned(), false)
    );

    // The engine's layout shows the second session beside the first.
    runtime.ingest_session(Ok(joined_payload(TABS[1], TABS[2])));
    runtime.sync_workspace_view();
    thread_rows(&mut runtime, thread, &[TABS[1], TABS[2], TABS[3]]);
    place(&mut runtime);
    assert_eq!(into(&runtime, "w-order:t3:p"), None, "that move is done");
    assert_eq!(
        into(&runtime, "w-order:t4:p"),
        Some(Some(TABS[1].to_owned()))
    );
    assert_eq!(
        join(&mut runtime, "w-order:t4:p"),
        (TABS[1].to_owned(), "w-order:t3:p".to_owned(), true)
    );
    assert_eq!(bot_group(&runtime, "hide").unwrap().tabs, [TABS[1]]);
}

/// A session whose thread tab's layout a pass did not read is asked to join
/// on the next pass that reads it, however soon: nothing else wakes the step,
/// so a wait there would leave it in its own tab until some unrelated update.
#[test]
fn a_session_waiting_for_its_thread_tab_s_layout_joins_on_the_pass_that_reads_it() {
    let mut runtime = setup_in(&[TABS[1], TABS[2], TABS[3]]);
    let thread = runtime.test_thread();
    let into = |runtime: &Runtime, pane: &str| {
        runtime
            .pane_relocations_in_flight
            .get(pane)
            .map(|asked| asked.into.clone())
    };
    place(&mut runtime);
    assert_eq!(
        into(&runtime, "w-order:t3:p"),
        Some(Some(TABS[1].to_owned()))
    );
    // The second session landed, and the next frame lacks the thread tab's layout.
    runtime.ingest_session(Ok(joined_payload(TABS[1], TABS[2])));
    runtime.sync_workspace_view();
    thread_rows(&mut runtime, thread, &[TABS[1], TABS[2], TABS[3]]);
    runtime
        .snapshot
        .pane_layouts
        .retain(|layout| layout.tab_id != TABS[1]);
    runtime.relocate_delegated_child_panes();
    assert_eq!(into(&runtime, "w-order:t4:p"), None, "nothing to halve yet");
    // The frame after it has the layout again, well inside the retry interval.
    runtime.ingest_session(Ok(joined_payload(TABS[1], TABS[2])));
    runtime.sync_workspace_view();
    thread_rows(&mut runtime, thread, &[TABS[1], TABS[2], TABS[3]]);
    place(&mut runtime);
    assert_eq!(
        into(&runtime, "w-order:t4:p"),
        Some(Some(TABS[1].to_owned()))
    );
}

/// Sessions found on one pass (an update, a restart) are placed in the
/// order they started, whatever order their rows come in: the thread's
/// first session makes its tab.
#[test]
fn sessions_found_together_make_the_thread_tab_where_the_first_started() {
    let mut runtime = setup_in(&[TABS[1], TABS[2], TABS[3]]);
    let thread = runtime.test_thread();
    // The rows list the newest first, as the engine's list does.
    thread_rows(&mut runtime, thread, &[TABS[3], TABS[2], TABS[1]]);
    place(&mut runtime);
    assert_eq!(bot_group(&runtime, "hide").unwrap().tabs, [TABS[1]]);
    assert_eq!(
        runtime
            .pane_relocations_in_flight
            .get("w-order:t3:p")
            .map(|asked| asked.into.clone()),
        Some(Some(TABS[1].to_owned())),
        "the second started joins first"
    );
}

/// A thread tab the operator closed is made again by the thread's next
/// session, as its first was.
#[test]
fn a_closed_thread_tab_is_made_again_by_the_thread_s_next_session() {
    let mut runtime = setup_in(&[TABS[1], TABS[2]]);
    let thread = runtime.test_thread();
    thread_rows(&mut runtime, thread, &[TABS[1]]);
    place(&mut runtime);
    assert_eq!(bot_group(&runtime, "hide").unwrap().tabs, [TABS[1]]);

    let left = [TABS[0], TABS[2], TABS[3]];
    runtime.ingest_session(Ok(tab_order_payload(PATH, &left, &left, TABS[0])));
    runtime.sync_workspace_view();
    let group = bot_group(&runtime, "hide").unwrap();
    assert!(group.threads.is_empty(), "its tab closed with it");

    thread_rows(&mut runtime, thread, &[TABS[2]]);
    place(&mut runtime);
    let group = bot_group(&runtime, "hide").unwrap();
    assert_eq!(group.tabs, [TABS[2]]);
    assert_eq!(group.threads[0].tab_id, TABS[2]);
    assert!(runtime.pane_relocations_in_flight.is_empty());
}

/// The one group an older Hide kept for every bot is the default bot's after
/// an update, and each session in it that another bot's thread started moves
/// to that bot's group as it is, making its thread's tab: no pane is moved.
#[test]
fn an_older_hide_s_shared_bot_group_hands_each_session_to_its_own_bot_s_group() {
    let (runtime, _) = tab_order_runtime(PATH);
    let mut runtime = with_new_views(runtime, "desk-group-update");
    runtime.live = Some(FakeEngine::absent().live());
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    runtime.start_test_desk();
    runtime.test_make_bot("b1", "리뷰 봇");
    let mut ledger = Ledger::default();
    let mut threads = Vec::new();
    for (tab, bot) in [(TABS[1], None), (TABS[2], Some("b1"))] {
        let thread = runtime.test_new_thread();
        let actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
        let origin = register(&mut ledger, &actor);
        let pane = format!("{tab}:p");
        let branch = format!("fix{thread}");
        let at = Child {
            machine: crate::node::TEST_NODE,
            pane: &pane,
            session: &branch,
        };
        spawn(&mut ledger, &actor, &origin, true, None, &branch, at).unwrap();
        runtime.test_thread_started(thread, bot, &format!("intent-{branch}"));
        threads.push((thread, tab));
    }
    install(&mut runtime, ledger);
    // The shared group as an older Hide saved it, both sessions in it.
    let view = runtime
        .workspace_views
        .as_mut()
        .unwrap()
        .views
        .entry(crate::node::TEST_NODE, PATH);
    let shared = view.create_agent_group("Hide Bot").unwrap();
    view.move_agent_to_group(TABS[1], Some(&shared), 1).unwrap();
    view.move_agent_to_group(TABS[2], Some(&shared), 2).unwrap();
    view.select_agent_group(None).unwrap();
    let mut saved = serde_json::to_value(&view.agent_groups).unwrap();
    saved["items"][0]["role"] = json!("desk");
    view.agent_groups = serde_json::from_value(saved).unwrap();
    view.repair_agent_groups();
    // Hide Bot's start reads the saved views first, then follows the bots.
    runtime.desk_follow_bots();
    runtime.sync_workspace_view();
    runtime.refresh_desk_jobs();
    for mark in &mut runtime.test_desk_stored().marks {
        mark.grouped = true;
    }
    let mut rows = Vec::new();
    for (thread, tab) in &threads {
        thread_rows(&mut runtime, *thread, &[tab]);
        rows.append(&mut runtime.snapshot.navigator.agents);
    }
    runtime.snapshot.navigator.agents = rows;

    place(&mut runtime);
    runtime.refresh_desk_jobs();
    let hide = bot_group(&runtime, "hide").unwrap();
    assert_eq!(
        (hide.id.as_deref(), hide.name.as_deref()),
        (Some(shared.as_str()), Some("Hide"))
    );
    assert_eq!(hide.tabs, [TABS[1]]);
    assert_eq!(hide.threads[0].tab_id, TABS[1]);
    let review = bot_group(&runtime, "b1").expect("the other bot's group was made");
    assert_eq!(review.name.as_deref(), Some("리뷰 봇"));
    assert_eq!(review.tabs, [TABS[2]]);
    assert_eq!(review.threads[0].tab_id, TABS[2]);
    assert!(
        runtime.pane_relocations_in_flight.is_empty(),
        "no pane moved"
    );
    assert_eq!(groups(&runtime).0, None, "the group in front stays");
    assert!(
        runtime
            .snapshot
            .desk_jobs
            .as_ref()
            .unwrap()
            .jobs
            .iter()
            .all(|job| job.state != DeskJobState::MovedOut)
    );
}

#[test]
fn a_tab_moved_out_of_its_bot_s_group_reads_moved_out_and_stays_out() {
    let mut runtime = setup();
    place(&mut runtime);
    runtime.refresh_desk_jobs();
    move_tab(&mut runtime, None);
    runtime.refresh_desk_jobs();
    assert_eq!(job_state(&runtime), DeskJobState::MovedOut);
    assert_eq!(runtime.snapshot.desk_jobs.as_ref().unwrap().jobs.len(), 1);

    // It is not put back.
    place(&mut runtime);
    runtime.refresh_desk_jobs();
    let (_, groups_now) = groups(&runtime);
    assert!(
        groups_now
            .iter()
            .filter(|group| group.role == Some(GroupRole::Desk))
            .all(|group| !group.tabs.iter().any(|tab| tab == TABS[1]))
    );
}

/// Where a job stands for Desk and what its agent does are two facts: a
/// session moved out of the Desk group goes on working and asking, and its
/// card reads that from the session's sidebar row, the value the row's mark
/// shows, whatever the card's own place.
#[test]
fn a_moved_out_session_reads_what_its_agent_does_from_its_sidebar_row() {
    let mut runtime = setup();
    place(&mut runtime);
    runtime.refresh_desk_jobs();
    move_tab(&mut runtime, None);
    let row = |runtime: &mut Runtime, status: &str| {
        let payload: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [
                {"pane_id": format!("{}:p", TABS[1]), "workspace_id": "w-order",
                 "tab_id": TABS[1], "terminal_id": "t2", "revision": 1, "focused": false,
                 "agent_status": status, "agent": "claude", "name": "child-fix",
                 "cwd": PATH, "state_change_seq": 1},
            ]}))
            .unwrap();
        runtime.snapshot.navigator.agents = crate::sidebar::project_agents(payload).agents;
        runtime.refresh_desk_jobs();
        let row = runtime.snapshot.navigator.agents[0].state.clone();
        let card = runtime.snapshot.desk_jobs.as_ref().unwrap().jobs[0].clone();
        (row.working, row.asking, card)
    };

    let (working, asking, card) = row(&mut runtime, "working");
    assert_eq!((working, asking), (true, false));
    assert_eq!(card.state, DeskJobState::MovedOut);
    assert_eq!(card.activity, Some(DeskJobActivity::Working));

    let (working, asking, card) = row(&mut runtime, "blocked");
    assert_eq!((working, asking), (false, true));
    assert_eq!(card.state, DeskJobState::MovedOut);
    assert_eq!(card.activity, Some(DeskJobActivity::Asking));
    assert!(card.ask.is_some(), "its card says what it asks");

    let (working, asking, card) = row(&mut runtime, "done");
    assert_eq!((working, asking), (false, false));
    assert_eq!(card.state, DeskJobState::MovedOut);
    assert_eq!(card.activity, Some(DeskJobActivity::Done));
}

/// A runtime running Hide Bot whose thread's start failed after its tab
/// opened, the pane of the second tab: its pane made and its agent started,
/// no child bound and the spawn not completed, as `brief_not_submitted`
/// leaves it.
fn failed_start() -> Runtime {
    use crate::coordination::{Command, Mutation, apply};
    let (runtime, _) = tab_order_runtime(PATH);
    let mut runtime = with_new_views(runtime, "desk-group-failed-start");
    runtime.live = Some(FakeEngine::absent().live());
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    runtime.start_test_desk();
    let thread = runtime.test_new_thread();
    let pane = format!("{}:p", TABS[1]);
    let desk = Actor::desk_thread(thread, crate::node::TEST_NODE);
    let mut ledger = Ledger::default();
    let origin = register(&mut ledger, &desk);
    let command = Command::Spawn {
        pick: None,
        mission: None,
        plan_node: None,
        plan: None,
        parent: Some(origin.clone()),
        machine: None,
        name: "child-fix".into(),
        intent: "intent-fix".into(),
        kind: "claude".into(),
        repo: Some("/repo".into()),
        branch: Some("fix".into()),
        path: None,
        args: Vec::new(),
        launch: Default::default(),
        brief: Some("fix it".into()),
        task: None,
        beside: false,
        profile: None,
    };
    // The ledger as the failed start left it: its pane made and its agent
    // started, no child bound and the spawn not completed.
    let reserved = apply(
        &mut ledger,
        &desk,
        &Mutation::Reserve {
            parent: origin,
            command: command.clone(),
        },
        1,
    )
    .unwrap();
    apply(
        &mut ledger,
        &desk,
        &Mutation::Advance {
            seed_tab: None,
            id: reserved["id"].as_str().unwrap().into(),
            path: Some(PATH.into()),
            made: false,
            pane: Some(pane.clone()),
            terminal: None,
            shell: None,
            child: None,
        },
        1,
    )
    .unwrap();
    runtime.test_thread_started(thread, None, "intent-fix");
    install(&mut runtime, ledger);
    runtime.fail_test_desk_start(command, "brief_not_submitted");
    runtime
}

/// A start of Desk's that failed after its tab opened (its brief not taken
/// in time) leaves its agent in that tab: the tab is Desk's like any other,
/// and the card follows the pane while its agent works, reading failed while
/// it rests, where `다시 시도` hands the brief over in the same pane.
#[test]
fn a_start_that_failed_after_its_tab_opened_joins_the_group_and_its_card_follows_the_pane() {
    let mut runtime = failed_start();
    let pane = format!("{}:p", TABS[1]);
    // The start's pane is the thread's while it waits for its agent, and is
    // placed as any of its sessions is; then its agent rests.
    let thread = runtime.test_thread();
    thread_rows(&mut runtime, thread, &[TABS[1]]);
    place(&mut runtime);
    runtime.snapshot.navigator.agents.clear();
    runtime.refresh_desk_jobs();

    let group = bot_group(&runtime, "hide").expect("the bot's group was made");
    assert_eq!(group.tabs, [TABS[1]]);
    let card = |runtime: &Runtime| runtime.snapshot.desk_jobs.as_ref().unwrap().jobs[0].clone();
    assert_eq!(card(&runtime).state, DeskJobState::Failed);
    assert_eq!(card(&runtime).pane_id.as_deref(), Some(pane.as_str()));

    let payload: crate::sidebar::SessionSnapshotPayload =
        serde_json::from_value(json!({"agents": [
            {"pane_id": pane, "workspace_id": "w-order", "tab_id": TABS[1], "terminal_id": "t2",
             "revision": 1, "focused": false, "agent_status": "working", "agent": "claude",
             "name": "child-fix", "cwd": PATH, "state_change_seq": 1},
        ]}))
        .unwrap();
    runtime.snapshot.navigator.agents = crate::sidebar::project_agents(payload).agents;
    runtime.refresh_desk_jobs();
    assert_eq!(card(&runtime).state, DeskJobState::Open);
    assert_eq!(card(&runtime).activity, Some(DeskJobActivity::Working));
    assert_eq!(card(&runtime).failure, None);
}

/// A start that failed after Desk put its tab in the Desk group and was
/// started again in a new tab, its first tab gone with its pane: the new tab
/// goes into the group too, the job is not read as moved out, and 한눈에 lists
/// the new session. Desk's placement and its 한눈에 mark were about the first
/// pane; reading them for the new one marked a session moved out seconds
/// after it started and left it out of 한눈에. A second retry ends the same
/// way, and a refresh of the same pane does not list again a session 한눈에
/// let go.
#[test]
fn a_start_retried_in_a_new_tab_joins_the_desk_group_and_is_not_moved_out() {
    let mut runtime = failed_start();
    let thread = runtime.test_thread();
    thread_rows(&mut runtime, thread, &[TABS[1]]);
    place(&mut runtime);
    runtime.refresh_desk_jobs();
    for (left, session) in [
        ([TABS[0], TABS[2]], "retried"),
        ([TABS[0], "w-order:t4"], "again"),
    ] {
        let tab = left[1];
        let pane = format!("{tab}:p");
        runtime.ingest_session(Ok(tab_order_payload(PATH, &left, &left, TABS[0])));
        runtime.sync_workspace_view();
        let mut ledger = Ledger::default();
        let desk = Actor::desk_thread(thread, crate::node::TEST_NODE);
        let origin = register(&mut ledger, &desk);
        spawn(
            &mut ledger,
            &desk,
            &origin,
            true,
            None,
            "fix",
            Child {
                machine: crate::node::TEST_NODE,
                pane: &pane,
                session,
            },
        )
        .unwrap();
        install(&mut runtime, ledger);
        thread_rows(&mut runtime, thread, &[tab]);
        place(&mut runtime);
        runtime.refresh_desk_jobs();

        let group = bot_group(&runtime, "hide").expect("the bot's group was kept");
        assert_eq!(group.tabs, [tab], "{session}");
        assert_eq!(group.threads[0].tab_id, tab, "{session}");
        assert_eq!(job_state(&runtime), DeskJobState::Open, "{session}");
        assert_eq!(glance_sessions(&runtime), vec![pane.clone()], "{session}");
    }

    // 한눈에 let go of it (a full list pushes the oldest out): the same pane
    // is not listed again.
    let pane = "w-order:t4:p";
    runtime
        .test_desk_stored()
        .glance
        .retain(|kept| kept.pane_id != pane);
    runtime.refresh_desk_jobs();
    assert!(glance_sessions(&runtime).is_empty());
}

/// A mark a release saved before marks named their pane is about the pane
/// there now: what it says of 한눈에 and of the tab's move out of the group
/// stays, so an upgrade lists no session again and puts no tab back.
#[test]
fn a_mark_saved_without_its_pane_keeps_what_it_says_of_the_pane_there_now() {
    let mut runtime = setup();
    place(&mut runtime);
    runtime.refresh_desk_jobs();
    move_tab(&mut runtime, None);
    runtime.refresh_desk_jobs();
    let pane = format!("{}:p", TABS[1]);
    for mark in &mut runtime.test_desk_stored().marks {
        assert_eq!(mark.pane.as_deref(), Some(pane.as_str()));
        mark.pane = None;
    }
    runtime
        .test_desk_stored()
        .glance
        .retain(|kept| kept.pane_id != pane);

    place(&mut runtime);
    runtime.refresh_desk_jobs();
    assert!(glance_sessions(&runtime).is_empty(), "not listed again");
    assert_eq!(job_state(&runtime), DeskJobState::MovedOut);
    let (_, groups_now) = groups(&runtime);
    assert!(
        groups_now
            .iter()
            .filter(|group| group.role == Some(GroupRole::Desk))
            .all(|group| !group.tabs.iter().any(|tab| tab == TABS[1])),
        "its tab is not put back"
    );
    let marks = &runtime.test_desk_stored().marks;
    assert!(
        marks
            .iter()
            .all(|mark| mark.pane.as_deref() == Some(pane.as_str()))
    );
}

fn glance_sessions(runtime: &Runtime) -> Vec<String> {
    runtime
        .snapshot
        .desk_jobs
        .as_ref()
        .unwrap()
        .glance
        .sessions
        .clone()
}
