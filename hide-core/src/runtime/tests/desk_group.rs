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
    started_in(&mut runtime, thread, &[], tabs);
    runtime
}

/// Thread `thread`, which started its sessions in the panes of `before`,
/// starts one more in the pane of each of `tabs`, in that order: the ledger
/// as the core installs it then, and the sessions' rows.
fn started_in(runtime: &mut Runtime, thread: u64, before: &[&str], tabs: &[&str]) {
    started_as(runtime, thread, before, tabs, &[]);
}

/// `started_in`, with the sessions in the panes of `handoffs` handed off by
/// the thread (no `--parent`), as it hands a mission to its Conductor.
fn started_as(
    runtime: &mut Runtime,
    thread: u64,
    before: &[&str],
    tabs: &[&str],
    handoffs: &[&str],
) {
    let mut ledger = Ledger::default();
    let actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
    let origin = register(&mut ledger, &actor);
    let all: Vec<&str> = before.iter().chain(tabs).copied().collect();
    for (at, tab) in all.iter().enumerate() {
        let pane = format!("{tab}:p");
        let branch = format!("fix{at}");
        spawn(
            &mut ledger,
            &actor,
            &origin,
            !handoffs.contains(tab),
            None,
            &branch,
            Child {
                machine: crate::node::TEST_NODE,
                pane: &pane,
                session: &branch,
            },
        )
        .unwrap();
        if at >= before.len() {
            runtime.test_thread_started(thread, None, &format!("intent-{branch}"));
        }
    }
    install(runtime, ledger);
    thread_rows(runtime, thread, &all);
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
        row.bot_owner = Some(crate::model::BotOwner::kept(thread));
    }
}

/// The spawn that started the session in `pane`, as the threads' work
/// names it.
fn intent_of(runtime: &Runtime, pane: &str) -> String {
    runtime
        .hide_started
        .bot_work
        .iter()
        .find(|work| work.pane(crate::node::TEST_NODE) == pane)
        .and_then(|work| work.intent.clone())
        .expect("a session the thread started")
}

/// The thread tab a join of the session in `pane` holds, while it does.
fn joining(runtime: &Runtime, pane: &str) -> Option<String> {
    runtime
        .pane_relocations_in_flight
        .get(pane)
        .and_then(|asked| asked.join.as_ref())
        .map(|join| join.into.clone())
}

/// The engine's answer to the join of `pane` into `tab`: done, refused
/// (`Err(Some(_))`), or lost on its way (`Err(None)`).
fn answer(runtime: &mut Runtime, pane: &str, tab: &str, outcome: Result<(), Option<&str>>) {
    let action = PaneControlAction::MoveBeside {
        pane_id: pane.to_owned(),
        tab_id: tab.to_owned(),
        target_pane_id: format!("{tab}:p"),
        down: false,
    };
    let result = match outcome {
        Ok(()) => Ok(crate::live::PaneControlOutcome::Acknowledged {
            created_pane_id: None,
        }),
        Err(Some(refusal)) => Err(crate::live::ControlFailure::Definite(refusal.to_owned())),
        Err(None) => Err(crate::live::ControlFailure::Ambiguous(
            "the answer never came".to_owned(),
        )),
    };
    runtime.ingest_pane_control_failure_with_generation(action, result, 3, None);
}

/// The engine's session with every tab as it was, read again (a layout read
/// before a move's answer), and the placing pass that reads it with the rows
/// of the sessions `rows`, each its thread's and the tab it started in.
fn unmoved(runtime: &mut Runtime, rows: &[(u64, &str)]) {
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    started_rows(runtime, rows);
    place(runtime);
}

/// The engine's session with `joined`'s session moved into `into`, and the
/// placing pass that reads it with the rows `rows`.
fn landed(runtime: &mut Runtime, into: &str, joined: &str, rows: &[(u64, &str)]) {
    runtime.ingest_session(Ok(joined_payload(into, joined)));
    runtime.sync_workspace_view();
    started_rows(runtime, rows);
    place(runtime);
}

/// What a restart reads back: the views file and Desk's marks as they were
/// saved; no move in flight survives it.
fn reopen(runtime: &mut Runtime) {
    let path = runtime.workspace_views.as_ref().unwrap().path.clone();
    let panel = (
        runtime.snapshot.ui_state.right_panel_visible,
        runtime.snapshot.ui_state.right_panel_section,
    );
    runtime.workspace_views =
        Some(crate::runtime::workspace_view::WorkspaceViewStore::open(path, panel).0);
    let marks = serde_json::to_value(&runtime.test_desk_stored().marks).unwrap();
    runtime.test_desk_stored().marks = serde_json::from_value(marks).unwrap();
    runtime.pane_relocations_in_flight.clear();
    runtime.sync_workspace_view();
}

/// The operator's split of `tab`'s pane, the terminal in front, and how
/// many of `tab`'s geometry operations wait their turn after it.
fn split_queued(runtime: &mut Runtime, tab: &str) -> usize {
    runtime.snapshot.terminal.pane_id = Some(format!("{tab}:p"));
    runtime.dispatch_json(&explorer_event(
        "create_pane",
        json!({"tab_id": tab, "cwd": PATH, "command": null, "direction": "down"}),
    ));
    queued(runtime, tab)
}

fn queued(runtime: &Runtime, tab: &str) -> usize {
    runtime
        .pane_operations
        .values()
        .filter(|operation| operation.scope_id == tab && operation.phase == "queued")
        .count()
}

/// The operator's close of the whole tab `tab`: whether it started.
fn close_tab(runtime: &mut Runtime, tab: &str) -> bool {
    let before = runtime.close_operations.len();
    runtime.dispatch_json(&explorer_event(
        "close_tab",
        json!({"tab_id": tab, "confirmed": true}),
    ));
    runtime.close_operations.len() > before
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
            tab_id: TABS[1].into(),
            title: Some("test".into()),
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

/// The tab in front is the thread's first session: it goes into its bot's
/// group and the operator's own tabs stay in front, showing another of
/// theirs (operator decision 2026-12-13, replacing with-hide/hide-private#466,
/// where the front followed it into the bot's group), even once the engine
/// next answers with that tab still focused.
#[test]
fn a_thread_s_first_session_in_the_tab_in_front_leaves_the_operator_s_tabs_in_front() {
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
    let (front, tab) = shown(&runtime);
    assert_eq!(front, None, "the operator's own tabs stay in front");
    assert_ne!(tab.as_deref(), Some(TABS[0]), "the bot's tab left them");
}

/// Operator decision 2026-12-13: a checkout the operator chooses comes
/// forward on their own collection, the one they focused a tab of last, even
/// after a press on a bot's tab brought its group forward; only such a press
/// brings a bot's group forward.
#[test]
fn a_checkout_the_operator_chooses_comes_forward_on_their_own_collection_never_a_bot_s() {
    let mut runtime = setup_in(&[TABS[0]]);
    place(&mut runtime);
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    let selected = |runtime: &Runtime| groups(runtime).0;
    let bot = bot_group(&runtime, "hide")
        .expect("the bot's group was made")
        .id;
    assert_eq!(
        selected(&runtime),
        None,
        "placing it moved nothing in front"
    );
    let checkout =
        crate::workspace::checkout_id_for_path("workspace:order", std::path::Path::new(PATH));
    // The operator presses the bot's thread tab: its group comes forward.
    let event = serde_json::to_vec(&json!({"schema_version": 2, "kind": "focus_tab",
        "payload": {"workspace_id": "workspace:order", "checkout_id": checkout, "tab_id": TABS[0]}}))
    .unwrap();
    assert!(runtime.dispatch_json(&event));
    runtime.sync_workspace_view();
    assert_eq!(
        selected(&runtime),
        bot,
        "a press on the bot's tab brings its group forward"
    );
    let choose = |runtime: &mut Runtime| {
        let event = serde_json::to_vec(&json!({"schema_version": 2, "kind": "focus_checkout",
            "payload": {"workspace_id": "workspace:order", "checkout_id": checkout}}))
        .unwrap();
        assert!(runtime.dispatch_json(&event));
        runtime.sync_workspace_view();
    };
    choose(&mut runtime);
    assert_eq!(
        selected(&runtime),
        None,
        "the operator's ungrouped tabs, not the bot's"
    );
    assert_eq!(
        bot_group(&runtime, "hide").unwrap().tabs,
        [TABS[0]],
        "the bot's tab stays in its group"
    );

    // A group of the operator's own whose tab they focused last is the one
    // the checkout comes forward on.
    let view = runtime
        .workspace_views
        .as_mut()
        .unwrap()
        .views
        .get_mut(crate::node::TEST_NODE, PATH)
        .unwrap();
    let own = view.create_agent_group("mine").unwrap();
    view.move_agent_to_group(
        TABS[2],
        Some(&own),
        crate::runtime::unix_milliseconds() + 60_000,
    )
    .unwrap();
    view.select_agent_group(bot.as_deref()).unwrap();
    choose(&mut runtime);
    assert_eq!(selected(&runtime), Some(own));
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
            .map(|asked| asked.join.as_ref().map(|join| join.into.clone()))
    };
    let join = |runtime: &mut Runtime, pane: &str| match runtime.desk_thread_place(
        pane,
        thread,
        &intent_of(runtime, pane),
    ) {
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

/// A Conductor a thread handed a mission to has no parent and stays the
/// operator's (D-39), yet it goes into the tab of the thread that started it,
/// by the thread's spawn, as a session under the thread does (mission-132,
/// final.html ⑤): it joins the thread's tab, beside the thread's session.
#[test]
fn a_conductor_a_thread_handed_off_joins_the_thread_s_tab() {
    let (runtime, _) = tab_order_runtime(PATH);
    let mut runtime = with_new_views(runtime, "desk-group");
    runtime.live = Some(FakeEngine::absent().live());
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    runtime.start_test_desk();
    let thread = runtime.test_new_thread();
    started_as(&mut runtime, thread, &[], &[TABS[1], TABS[2]], &[TABS[2]]);
    assert_eq!(
        runtime
            .hide_started
            .bot_work
            .iter()
            .map(|work| work.pane(crate::node::TEST_NODE))
            .collect::<Vec<_>>(),
        ["w-order:t2:p"],
        "the Conductor is no work the thread keeps"
    );
    place(&mut runtime);
    assert_eq!(
        bot_group(&runtime, "hide").unwrap().tabs,
        [TABS[1]],
        "the thread's session made its tab"
    );
    assert_eq!(
        joining(&runtime, "w-order:t3:p"),
        Some(TABS[1].to_owned()),
        "the Conductor joins the tab of the thread that started it"
    );

    runtime.ingest_session(Ok(joined_payload(TABS[1], TABS[2])));
    runtime.sync_workspace_view();
    place(&mut runtime);
    assert_eq!(joining(&runtime, "w-order:t3:p"), None, "that move is done");
    assert_eq!(bot_group(&runtime, "hide").unwrap().tabs, [TABS[1]]);
}

/// A Conductor a thread handed off is no work the thread keeps (D-39): its
/// row is the thread's as the Conductor of the mission it started
/// (`BotHold::Conductor`, mission-150), with that thread's bot, so in the
/// thread's tab it wears the bot's face and a press opens the thread
/// (`opens`), and the thread's row stands for it on the operator's lists
/// (mission-147), which list it no more; the thread's own session stays the
/// thread's work and opens itself.
#[test]
fn a_conductor_a_thread_handed_off_names_its_thread_and_bot_on_its_row() {
    use crate::model::{BotHold, BotOwner, BotThreadRef};
    let (runtime, _) = tab_order_runtime(PATH);
    let mut runtime = with_new_views(runtime, "desk-group");
    runtime.live = Some(FakeEngine::absent().live());
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    runtime.start_test_desk();
    let thread = runtime.test_new_thread();
    started_as(&mut runtime, thread, &[], &[TABS[1], TABS[2]], &[TABS[2]]);
    runtime.test_thread_started(thread, Some("planner"), "intent-named");
    let mut rows = runtime.snapshot.navigator.agents.clone();
    let started = &runtime.hide_started;
    for row in &mut rows {
        row.bot_owner = None;
        row.lineage_session = started
            .bot_work
            .iter()
            .chain(&started.bot_handoffs)
            .find(|work| work.pane(crate::node::TEST_NODE) == row.pane_id)
            .and_then(|work| work.session.clone());
    }
    runtime.lay_bot_work(&mut rows);
    let of = |pane: &str| rows.iter().find(|row| row.pane_id == pane).unwrap();
    let owner = |hold| BotOwner {
        thread,
        bot: Some("planner".into()),
        hold,
    };
    assert_eq!(
        of("w-order:t2:p").bot_owner,
        Some(owner(BotHold::Kept)),
        "the thread's own session"
    );
    assert_eq!(of("w-order:t2:p").opens, None, "it opens itself");
    assert_eq!(
        of("w-order:t3:p").bot_owner,
        Some(owner(BotHold::Conductor)),
        "the Conductor is no work the thread keeps"
    );
    assert!(!crate::agent_state::listed_for_operator(of("w-order:t3:p")));
    assert_eq!(
        of("w-order:t3:p").opens,
        Some(BotThreadRef {
            bot: Some("planner".into()),
            thread
        })
    );

    runtime.test_desk_stored().settings.enabled = false;
    runtime.lay_bot_work(&mut rows);
    let conductor = rows
        .iter()
        .find(|row| row.pane_id == "w-order:t3:p")
        .unwrap();
    assert_eq!(
        conductor.bot_owner, None,
        "with Hide Bot off no thread owns it"
    );
    assert_eq!(conductor.opens, None, "a press opens it again");
    assert!(
        crate::agent_state::listed_for_operator(conductor),
        "the operator's own row again"
    );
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
            .map(|asked| asked.join.as_ref().map(|join| join.into.clone()))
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
            .map(|asked| asked.join.as_ref().map(|join| join.into.clone())),
        Some(Some(TABS[1].to_owned())),
        "the second started joins first"
    );
}

/// The thread started its first session, then its second; the second is
/// registered and the first still owed its registration when one pass finds
/// both, so the ledger lists the second first: the first's tab is the
/// thread's, and the second joins it (review of #3537, round 2).
#[test]
fn a_thread_s_first_session_makes_its_tab_while_it_still_waits_for_its_registration() {
    let (runtime, _) = tab_order_runtime(PATH);
    let mut runtime = with_new_views(runtime, "desk-group-owed");
    runtime.live = Some(FakeEngine::absent().live());
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    runtime.start_test_desk();
    let thread = runtime.test_new_thread();
    let desk = Actor::desk_thread(thread, crate::node::TEST_NODE);
    let mut ledger = Ledger::default();
    let origin = register(&mut ledger, &desk);
    let (first, second) = (format!("{}:p", TABS[1]), format!("{}:p", TABS[2]));
    owed_start(&mut ledger, &desk, &origin, "first", &first);
    let at = Child {
        machine: crate::node::TEST_NODE,
        pane: &second,
        session: "second",
    };
    spawn(&mut ledger, &desk, &origin, true, None, "second", at).unwrap();
    runtime.test_thread_started(thread, None, "intent-first");
    runtime.test_thread_started(thread, None, "intent-second");
    install(&mut runtime, ledger);
    let listed: Vec<String> = runtime
        .hide_started
        .bot_work
        .iter()
        .map(|work| work.pane(crate::node::TEST_NODE))
        .collect();
    assert_eq!(
        listed,
        [second.clone(), first],
        "the ledger lists the second first"
    );
    thread_rows(&mut runtime, thread, &[TABS[1], TABS[2]]);
    place(&mut runtime);
    assert_eq!(bot_group(&runtime, "hide").unwrap().tabs, [TABS[1]]);
    assert_eq!(joining(&runtime, &second), Some(TABS[1].to_owned()));
}

/// A thread tab the operator closed is made again by the thread's next
/// session, as its first was.
#[test]
fn a_closed_thread_tab_is_made_again_by_the_thread_s_next_session() {
    let mut runtime = setup_in(&[TABS[1]]);
    let thread = runtime.test_thread();
    place(&mut runtime);
    assert_eq!(bot_group(&runtime, "hide").unwrap().tabs, [TABS[1]]);

    let left = [TABS[0], TABS[2], TABS[3]];
    runtime.ingest_session(Ok(tab_order_payload(PATH, &left, &left, TABS[0])));
    runtime.sync_workspace_view();
    let group = bot_group(&runtime, "hide").unwrap();
    assert!(group.threads.is_empty(), "its tab closed with it");

    started_in(&mut runtime, thread, &[TABS[1]], &[TABS[2]]);
    place(&mut runtime);
    let group = bot_group(&runtime, "hide").unwrap();
    assert_eq!(group.tabs, [TABS[2]]);
    assert_eq!(group.threads[0].tab_id, TABS[2]);
    assert!(runtime.pane_relocations_in_flight.is_empty());
}

/// A runtime whose views an older Hide saved: each of `threads` (its bot,
/// none for the default one, and its sessions' tabs in the order they
/// started) has its sessions in the one group that Hide kept for every bot,
/// placed there by its marks, and Hide Bot starts on them.
fn older_hide(name: &str, threads: &[(Option<&str>, &[&str])]) -> (Runtime, String) {
    let (runtime, _) = tab_order_runtime(PATH);
    let mut runtime = with_new_views(runtime, name);
    runtime.live = Some(FakeEngine::absent().live());
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    runtime.start_test_desk();
    runtime.test_make_bot("b1", "리뷰 봇");
    let mut ledger = Ledger::default();
    let mut started = Vec::new();
    for (bot, tabs) in threads {
        let thread = runtime.test_new_thread();
        let actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
        let origin = register(&mut ledger, &actor);
        for tab in *tabs {
            let pane = format!("{tab}:p");
            let branch = format!("fix{thread}-{}", started.len());
            let at = Child {
                machine: crate::node::TEST_NODE,
                pane: &pane,
                session: &branch,
            };
            spawn(&mut ledger, &actor, &origin, true, None, &branch, at).unwrap();
            runtime.test_thread_started(thread, *bot, &format!("intent-{branch}"));
            started.push((thread, *tab));
        }
    }
    install(&mut runtime, ledger);
    let view = runtime
        .workspace_views
        .as_mut()
        .unwrap()
        .views
        .entry(crate::node::TEST_NODE, PATH);
    let shared = view.create_agent_group("Hide Bot").unwrap();
    for (at, (_, tab)) in started.iter().enumerate() {
        view.move_agent_to_group(tab, Some(&shared), at as u64 + 1)
            .unwrap();
    }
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
    started_rows(&mut runtime, &started);
    (runtime, shared)
}

/// The rows of the sessions `started`, each its thread's and its tab's.
fn started_rows(runtime: &mut Runtime, started: &[(u64, &str)]) {
    let mut rows = Vec::new();
    for (thread, tab) in started {
        thread_rows(runtime, *thread, &[tab]);
        rows.append(&mut runtime.snapshot.navigator.agents);
    }
    runtime.snapshot.navigator.agents = rows;
}

/// The one group an older Hide kept for every bot is the default bot's after
/// an update, and each session in it that another bot's thread started moves
/// to that bot's group as it is, making its thread's tab: no pane is moved.
#[test]
fn an_older_hide_s_shared_bot_group_hands_each_session_to_its_own_bot_s_group() {
    let (mut runtime, shared) = older_hide(
        "desk-group-update",
        &[(None, &[TABS[1]]), (Some("b1"), &[TABS[2]])],
    );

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

/// An older Hide gave each session of a thread a tab of its own in the group
/// every bot shared. After the update the first started keeps its tab as the
/// thread's and the second joins it with nothing else asked, for the default
/// bot and for another, and a restart finds one tab.
#[test]
fn an_older_hide_s_two_sessions_of_one_thread_end_in_one_tab_of_its_bot_s_group() {
    for bot in [None, Some("b1")] {
        let (mut runtime, _) = older_hide("desk-group-two-sessions", &[(bot, &[TABS[1], TABS[2]])]);
        let thread = runtime.test_thread();
        let rows = [(thread, TABS[1]), (thread, TABS[2])];
        let owner = bot.unwrap_or("hide");
        let second = format!("{}:p", TABS[2]);
        place(&mut runtime);
        let group = bot_group(&runtime, owner).unwrap();
        assert_eq!(
            group.threads[0].tab_id, TABS[1],
            "{owner}: the first keeps its tab"
        );
        assert_eq!(
            joining(&runtime, &second),
            Some(TABS[1].to_owned()),
            "{owner}: the second joins it"
        );

        // The engine moves it, and the read after its answer shows it there.
        answer(&mut runtime, &second, TABS[1], Ok(()));
        runtime.release_join_barriers(None, std::time::Instant::now());
        landed(&mut runtime, TABS[1], TABS[2], &rows);
        assert_eq!(
            bot_group(&runtime, owner).unwrap().tabs,
            [TABS[1]],
            "{owner}"
        );
        assert!(runtime.pane_relocations_in_flight.is_empty(), "{owner}");

        reopen(&mut runtime);
        landed(&mut runtime, TABS[1], TABS[2], &rows);
        let group = bot_group(&runtime, owner).unwrap();
        assert_eq!(group.tabs, [TABS[1]], "{owner}: one tab after a restart");
        assert_eq!(group.threads[0].tab_id, TABS[1], "{owner}");
        assert!(runtime.pane_relocations_in_flight.is_empty(), "{owner}");
    }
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
/// A start thread `desk` asked for under `origin`, its pane `pane` made and
/// its agent started, still owed its registration: no child bound, the spawn
/// not completed, and the wait for its agent's session written. Its intent
/// is `intent-{branch}`.
fn owed_start(
    ledger: &mut Ledger,
    desk: &Actor,
    origin: &str,
    branch: &str,
    pane: &str,
) -> crate::coordination::Command {
    use crate::coordination::{Command, Mutation, apply};
    let command = Command::Spawn {
        pick: None,
        mission: None,
        plan_node: None,
        plan: None,
        parent: Some(origin.to_owned()),
        machine: None,
        name: format!("child-{branch}"),
        intent: format!("intent-{branch}"),
        kind: "claude".into(),
        repo: Some("/repo".into()),
        branch: Some(branch.into()),
        path: None,
        args: Vec::new(),
        launch: Default::default(),
        brief: Some(format!("{branch} it")),
        task: None,
        beside: false,
        profile: None,
    };
    let reserved = apply(
        ledger,
        desk,
        &Mutation::Reserve {
            parent: origin.to_owned(),
            command: command.clone(),
        },
        1,
    )
    .unwrap();
    apply(
        ledger,
        desk,
        &Mutation::Advance {
            seed_tab: None,
            id: reserved["id"].as_str().unwrap().into(),
            path: Some(PATH.into()),
            made: false,
            pane: Some(pane.to_owned()),
            terminal: None,
            shell: None,
            child: None,
        },
        1,
    )
    .unwrap();
    // Its run wrote the wait for its agent's session before the agent ran.
    ledger
        .identity_waits
        .push(crate::coordination::identity_wait::IdentityWait {
            id: format!("wait-{branch}"),
            machine: crate::node::TEST_NODE.into(),
            pane: pane.to_owned(),
            name: format!("child-{branch}"),
            kind: "claude".into(),
            owed: crate::coordination::identity_wait::Owed::Spawn {
                spawn: reserved["id"].as_str().unwrap().into(),
            },
        });
    command
}

fn failed_start() -> Runtime {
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
    // The ledger as the failed start left it.
    let command = owed_start(&mut ledger, &desk, &origin, "fix", &pane);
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

/// Moves the ask of `pane`'s join back past the retry interval.
fn past_the_interval(runtime: &mut Runtime, pane: &str) -> u64 {
    let asked = runtime.pane_relocations_in_flight.get_mut(pane).unwrap();
    asked.asked_at = asked
        .asked_at
        .saturating_sub(crate::runtime::RELOCATION_RETRY_INTERVAL_MS + 1);
    asked.asked_at
}

/// A join is one geometry operation of both tabs it touches, held from its
/// ask until a layout read after its answer shows the pane: however long the
/// engine takes, no split or close goes ahead of it in either tab and it is
/// not asked twice; then what waited goes on (review of #3537, round 1).
#[test]
fn a_join_holds_both_tabs_until_a_layout_read_after_its_answer_shows_the_pane() {
    let mut runtime = setup_in(&[TABS[1], TABS[2]]);
    let thread = runtime.test_thread();
    let rows = [(thread, TABS[1]), (thread, TABS[2])];
    let second = format!("{}:p", TABS[2]);
    place(&mut runtime);
    assert_eq!(joining(&runtime, &second), Some(TABS[1].to_owned()));
    assert_eq!(
        split_queued(&mut runtime, TABS[1]),
        1,
        "the thread's tab waits"
    );
    assert!(
        !close_tab(&mut runtime, TABS[2]),
        "the tab it leaves is not closed"
    );
    assert!(!close_tab(&mut runtime, TABS[1]), "nor the tab it enters");

    // Past the retry interval it is still the one move.
    let asked_at = past_the_interval(&mut runtime, &second);
    place(&mut runtime);
    assert_eq!(
        runtime.pane_relocations_in_flight[&second].asked_at,
        asked_at
    );
    assert_eq!(joining(&runtime, &second), Some(TABS[1].to_owned()));

    // Answered, and a layout read before the answer shows it where it was.
    answer(&mut runtime, &second, TABS[1], Ok(()));
    unmoved(&mut runtime, &rows);
    assert_eq!(
        runtime.pane_relocations_in_flight[&second].asked_at, asked_at,
        "not asked again"
    );
    assert_eq!(joining(&runtime, &second), Some(TABS[1].to_owned()));
    assert_eq!(queued(&runtime, TABS[1]), 1);

    // The read begun after the answer shows it in the thread's tab.
    runtime.release_join_barriers(None, std::time::Instant::now());
    landed(&mut runtime, TABS[1], TABS[2], &rows);
    assert!(runtime.pane_relocations_in_flight.is_empty());
    assert_eq!(queued(&runtime, TABS[1]), 0, "the split went");
    assert_eq!(bot_group(&runtime, "hide").unwrap().tabs, [TABS[1]]);
}

/// The engine refuses a join: both tabs go on at once, the next session
/// joins, and the refused one is asked again once its interval ends, by the
/// operation tick when nothing else moves, and not before (review of #3537,
/// rounds 1 and 2).
#[test]
fn a_refused_join_lets_both_tabs_go_and_the_session_joins_after_its_interval() {
    let mut runtime = setup_in(&[TABS[1], TABS[2], TABS[3]]);
    let thread = runtime.test_thread();
    let rows = [(thread, TABS[1]), (thread, TABS[2]), (thread, TABS[3])];
    let (second, third) = (format!("{}:p", TABS[2]), format!("{}:p", TABS[3]));
    place(&mut runtime);
    assert_eq!(joining(&runtime, &second), Some(TABS[1].to_owned()));
    assert_eq!(joining(&runtime, &third), None, "one join at a time");
    assert_eq!(split_queued(&mut runtime, TABS[2]), 1);

    answer(
        &mut runtime,
        &second,
        TABS[1],
        Err(Some("the engine refused the move")),
    );
    assert_eq!(joining(&runtime, &second), None);
    assert_eq!(queued(&runtime, TABS[2]), 0, "what waited went at once");
    // That split changes nothing, and ends.
    let split = runtime
        .pane_operations
        .values()
        .find(|operation| operation.scope_id == TABS[2])
        .map(|operation| operation.id.clone())
        .expect("the split was sent");
    runtime.ingest_pane_mutation_result(&split, Ok(crate::live::PaneControlOutcome::Unchanged), 0);
    unmoved(&mut runtime, &rows);
    assert_eq!(
        joining(&runtime, &second),
        None,
        "it waits out its interval"
    );
    assert_eq!(
        joining(&runtime, &third),
        Some(TABS[1].to_owned()),
        "the next one joins"
    );

    // The third lands, and nothing moves after it.
    answer(&mut runtime, &third, TABS[1], Ok(()));
    runtime.release_join_barriers(None, std::time::Instant::now());
    landed(&mut runtime, TABS[1], TABS[3], &rows);
    let interval = crate::runtime::RELOCATION_RETRY_INTERVAL_MS;
    let ends = runtime.pane_relocations_in_flight[&second].asked_at + interval;
    assert!(!runtime.tick_relocation_retries(ends - 1));
    assert_eq!(joining(&runtime, &second), None, "not before its interval");
    assert!(runtime.tick_relocation_retries(ends));
    assert_eq!(joining(&runtime, &second), Some(TABS[1].to_owned()));
}

/// The engine's refusal comes after the join's interval ended, as a busy
/// runtime can take it, so the tick passed that end while the join still
/// held its tabs: the interval counts from the refusal, and the tick asks
/// the session again once that one ends, with no layout in between (review
/// of #3537, round 3).
#[test]
fn a_join_refused_after_its_interval_ended_is_asked_again_by_the_tick() {
    let mut runtime = setup_in(&[TABS[1], TABS[2]]);
    let second = format!("{}:p", TABS[2]);
    let interval = crate::runtime::RELOCATION_RETRY_INTERVAL_MS;
    place(&mut runtime);
    let asked = past_the_interval(&mut runtime, &second);
    assert!(!runtime.tick_relocation_retries(asked + interval));
    assert_eq!(joining(&runtime, &second), Some(TABS[1].to_owned()));

    answer(
        &mut runtime,
        &second,
        TABS[1],
        Err(Some("the engine refused the move")),
    );
    assert_eq!(joining(&runtime, &second), None);
    let refused = runtime.pane_relocations_in_flight[&second].asked_at;
    assert!(refused > asked + interval, "counted from the refusal");
    assert!(!runtime.tick_relocation_retries(refused + interval - 1));
    assert!(runtime.tick_relocation_retries(refused + interval));
    assert_eq!(joining(&runtime, &second), Some(TABS[1].to_owned()));
}

/// The thread's tab is zoomed when its next session comes, and the engine
/// moves nothing into a zoomed tab: the session waits without asking, and
/// joins on the layout that unzooms the tab, however soon, with nothing else
/// moving (review of #3537, round 2).
#[test]
fn a_session_waits_for_its_thread_tab_to_unzoom_and_joins_on_the_layout_that_does() {
    let mut runtime = setup_in(&[TABS[1], TABS[2]]);
    let second = format!("{}:p", TABS[2]);
    let zoom = |runtime: &mut Runtime, zoomed: bool| {
        let layout = runtime
            .snapshot
            .pane_layouts
            .iter_mut()
            .find(|layout| layout.tab_id == TABS[1])
            .unwrap();
        layout.zoomed = zoomed;
    };
    zoom(&mut runtime, true);
    place(&mut runtime);
    assert_eq!(bot_group(&runtime, "hide").unwrap().tabs, [TABS[1]]);
    place(&mut runtime);
    assert!(
        !runtime.pane_relocations_in_flight.contains_key(&second),
        "nothing is asked while it is zoomed"
    );
    zoom(&mut runtime, false);
    place(&mut runtime);
    assert_eq!(joining(&runtime, &second), Some(TABS[1].to_owned()));
}

/// A join whose answer was lost is judged by the first layout read after
/// it: moved, it is placed and was never asked twice, and no close of either
/// tab went in between without it; not moved, its tabs go and it is asked
/// again after its interval (review of #3537, round 1).
#[test]
fn a_join_whose_answer_was_lost_waits_for_a_fresh_layout_and_is_never_sent_twice() {
    for moved in [true, false] {
        let mut runtime = setup_in(&[TABS[1], TABS[2]]);
        let thread = runtime.test_thread();
        let rows = [(thread, TABS[1]), (thread, TABS[2])];
        let second = format!("{}:p", TABS[2]);
        place(&mut runtime);
        answer(&mut runtime, &second, TABS[1], Err(None));
        let asked_at = past_the_interval(&mut runtime, &second);
        unmoved(&mut runtime, &rows);
        assert_eq!(
            runtime.pane_relocations_in_flight[&second].asked_at, asked_at,
            "{moved}"
        );
        assert_eq!(
            joining(&runtime, &second),
            Some(TABS[1].to_owned()),
            "{moved}"
        );
        assert!(
            !close_tab(&mut runtime, TABS[1]),
            "{moved}: no close without it"
        );

        runtime.release_join_barriers(None, std::time::Instant::now());
        if moved {
            landed(&mut runtime, TABS[1], TABS[2], &rows);
            assert!(runtime.pane_relocations_in_flight.is_empty());
            assert!(close_tab(&mut runtime, TABS[1]), "the tab closes with it");
        } else {
            unmoved(&mut runtime, &rows);
            assert_eq!(
                joining(&runtime, &second),
                Some(TABS[1].to_owned()),
                "past its interval, asked again"
            );
            assert!(runtime.pane_relocations_in_flight[&second].asked_at > asked_at);
        }
    }
}

/// A close of the thread's tab on its way takes the panes it captured: a
/// session arriving would be closed outside them, so it waits, and once the
/// tab is gone the session makes the thread's tab again.
#[test]
fn a_session_does_not_join_a_thread_tab_whose_close_is_on_its_way() {
    let mut runtime = setup_in(&[TABS[1]]);
    let thread = runtime.test_thread();
    place(&mut runtime);
    assert!(close_tab(&mut runtime, TABS[1]));
    started_in(&mut runtime, thread, &[TABS[1]], &[TABS[2]]);
    place(&mut runtime);
    assert!(
        runtime.pane_relocations_in_flight.is_empty(),
        "no join asked"
    );

    let left = [TABS[0], TABS[2], TABS[3]];
    runtime.ingest_session(Ok(tab_order_payload(PATH, &left, &left, TABS[0])));
    runtime.sync_workspace_view();
    place(&mut runtime);
    let group = bot_group(&runtime, "hide").unwrap();
    assert_eq!(group.tabs, [TABS[2]]);
    assert_eq!(group.threads[0].tab_id, TABS[2]);
}

/// Hide placed the session; the operator moves its tab into another bot's
/// group before the jobs' pass reads it: the move is theirs, kept on the next
/// pass and after a restart (review of #3537, round 1).
#[test]
fn a_placed_session_the_operator_moves_to_another_bot_s_group_stays_there() {
    let mut runtime = setup();
    runtime.test_make_bot("b1", "리뷰 봇");
    let other = runtime
        .workspace_views
        .as_mut()
        .unwrap()
        .views
        .entry(crate::node::TEST_NODE, PATH)
        .ensure_bot_group("b1", "리뷰 봇")
        .unwrap();
    runtime.sync_workspace_view();
    place(&mut runtime);
    assert_eq!(bot_group(&runtime, "hide").unwrap().tabs, [TABS[1]]);

    move_tab(&mut runtime, Some(&other));
    place(&mut runtime);
    assert_eq!(bot_group(&runtime, "b1").unwrap().tabs, [TABS[1]]);
    assert!(bot_group(&runtime, "hide").is_none_or(|group| group.tabs.is_empty()));

    reopen(&mut runtime);
    place(&mut runtime);
    runtime.refresh_desk_jobs();
    assert_eq!(bot_group(&runtime, "b1").unwrap().tabs, [TABS[1]]);
    assert_eq!(job_state(&runtime), DeskJobState::MovedOut);
}

/// A session a thread started on a connected device stays in the tab it
/// opened in there: the placing step moves only this machine's panes
/// (`docs/INSTALL.md`, What each system supports).
#[test]
fn a_device_s_session_stays_in_its_own_tab() {
    let (runtime, _) = tab_order_runtime(PATH);
    let mut runtime = with_new_views(runtime, "desk-group-device");
    runtime.live = Some(FakeEngine::absent().live());
    runtime.ingest_session(Ok(tab_order_payload(PATH, &TABS, &TABS, TABS[0])));
    runtime.sync_workspace_view();
    runtime.start_test_desk();
    let thread = runtime.test_new_thread();
    let mut ledger = Ledger::default();
    let actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
    let origin = register(&mut ledger, &actor);
    let pane = format!("{}:p", TABS[1]);
    let at = Child {
        machine: "studio",
        pane: &pane,
        session: "fix0",
    };
    spawn(&mut ledger, &actor, &origin, true, None, "fix0", at).unwrap();
    runtime.test_thread_started(thread, None, "intent-fix0");
    install(&mut runtime, ledger);
    assert_eq!(
        runtime.hide_started.bot_work.len(),
        1,
        "the thread's session"
    );
    place(&mut runtime);
    assert!(bot_group(&runtime, "hide").is_none(), "no group was made");
    assert!(runtime.pane_relocations_in_flight.is_empty());
}

/// A window measured the tab the second session opened in, never the
/// thread's: once the second joins, the third reads the thread's tab at the
/// usual size, not at the size of the tab the second left, so it goes below
/// the second (review of #3537, round 2).
#[test]
fn a_joined_session_carries_no_measure_of_the_tab_it_left() {
    let mut runtime = setup_in(&[TABS[1], TABS[2], TABS[3]]);
    let thread = runtime.test_thread();
    let rows = [(thread, TABS[1]), (thread, TABS[2]), (thread, TABS[3])];
    runtime.ui_attached = true;
    runtime.dispatch_json(&explorer_event(
        "terminal_resize",
        json!({"pane_id": format!("{}:p", TABS[2]), "rows": 44, "cols": 220, "floor": null}),
    ));
    place(&mut runtime);
    answer(&mut runtime, &format!("{}:p", TABS[2]), TABS[1], Ok(()));
    runtime.release_join_barriers(None, std::time::Instant::now());
    landed(&mut runtime, TABS[1], TABS[2], &rows);
    let third = format!("{}:p", TABS[3]);
    let intent = intent_of(&runtime, &third);
    match runtime.desk_thread_place(&third, thread, &intent) {
        crate::runtime::desk::thread_tab::ThreadPlace::Join(join) => assert_eq!(
            (join.tab, join.target, join.down),
            (TABS[1].to_owned(), format!("{}:p", TABS[2]), true)
        ),
        _ => panic!("the third session joins the thread's tab"),
    }
}

/// A window measured the thread's tab while its first session filled it, and
/// the tab left the screen before the second split it: the third reads the
/// tab at the size the window measured, so it goes below the second, as the
/// drawing (3-b) has it, rather than to its right (verify of #3537, round 1).
#[test]
fn a_tab_measured_before_a_split_off_screen_is_cut_at_its_measured_size() {
    let mut runtime = setup_in(&[TABS[1], TABS[2], TABS[3]]);
    let thread = runtime.test_thread();
    let rows = [(thread, TABS[1]), (thread, TABS[2]), (thread, TABS[3])];
    runtime.ui_attached = true;
    runtime.dispatch_json(&explorer_event(
        "terminal_resize",
        json!({"pane_id": format!("{}:p", TABS[1]), "rows": 40, "cols": 129, "floor": null}),
    ));
    place(&mut runtime);
    answer(&mut runtime, &format!("{}:p", TABS[2]), TABS[1], Ok(()));
    runtime.release_join_barriers(None, std::time::Instant::now());
    landed(&mut runtime, TABS[1], TABS[2], &rows);
    let third = format!("{}:p", TABS[3]);
    let intent = intent_of(&runtime, &third);
    match runtime.desk_thread_place(&third, thread, &intent) {
        crate::runtime::desk::thread_tab::ThreadPlace::Join(join) => assert_eq!(
            (join.tab, join.target, join.down),
            (TABS[1].to_owned(), format!("{}:p", TABS[2]), true)
        ),
        _ => panic!("the third session joins the thread's tab"),
    }
}
