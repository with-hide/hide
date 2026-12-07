//! The phone's agent list and the desktop's 태스크 list are cut by one rule
//! (mission-131 list-rules): the same sessions, fed through the core's own
//! scope, stand in the same group on both, in the same order and folds; the
//! phone mixes the tasks of every connected device and keeps a task's
//! children under its root.

use super::*;
use crate::agent_state::phone::{GroupRow, Projection};
use crate::agent_state::sessions::{Resolution, ResolveSource, Revisit};
use crate::agent_state::tally::tasks::TaskGroup;
use serde_json::json;

/// One agent row per pane, `working` ones at work and the rest idle.
fn agents(panes: &[(&str, &str)]) -> Vec<SidebarAgentSnapshot> {
    let rows: Vec<_> = panes
        .iter()
        .enumerate()
        .map(|(at, (pane, status))| json!({"pane_id": pane, "agent": "claude", "agent_status": status, "state_change_seq": at + 1}))
        .collect();
    project_agents(serde_json::from_value(json!({ "agents": rows })).unwrap()).agents
}

/// Sets what makes a session stand where it does, as the scope tests do.
fn stand(agent: &mut SidebarAgentSnapshot, group: &str, demand: &str, activity: &str, at: &str) {
    agent.group = group.into();
    agent.demand = demand.into();
    agent.set_activity(activity);
    agent.last_activity = at.into();
}

/// A runtime holding a session in every state a task takes on this Mac, and
/// one at work on a connected device, with its scopes refreshed.
fn every_state() -> Runtime {
    let mut runtime = runtime();
    let local_id = runtime.snapshot.navigator.devices[0].id.clone();
    let mut local = agents(&[
        ("ask", "idle"),
        ("stuck", "idle"),
        ("done", "idle"),
        ("works", "working"),
        ("kid", "working"),
        ("waits", "idle"),
        ("starred", "idle"),
        ("read", "idle"),
        ("resolved", "idle"),
        ("quiet", "idle"),
        ("old-ask", "idle"),
    ]);
    let names: Vec<String> = local.iter().map(|row| row.pane_id.clone()).collect();
    let at = |pane: &str| names.iter().position(|name| name == pane).unwrap();
    let ask = at("ask");
    stand(&mut local[ask], "needs_you", "question", "stopped", "1");
    local[ask].state.request_since = Some(30);
    let old_ask = at("old-ask");
    stand(&mut local[old_ask], "needs_you", "question", "stopped", "9");
    local[old_ask].state.request_since = Some(10);
    let stuck = at("stuck");
    stand(&mut local[stuck], "needs_you", "error", "stopped", "2");
    let done = at("done");
    stand(&mut local[done], "done", "none", "stopped", "3");
    let works = at("works");
    stand(&mut local[works], "working", "none", "working", "4");
    local[works].lineage_child_pane_ids = vec!["kid".into()];
    let kid = at("kid");
    stand(&mut local[kid], "working", "none", "working", "8");
    local[kid].lineage_parent_pane_id = Some("works".into());
    local[kid].delegated = true;
    let waits = at("waits");
    stand(&mut local[waits], "working", "none", "stopped", "7");
    local[waits].wait = Some(crate::model::AgentWait::Children);
    // 작업 중 stands by the latest request, a wait as a working row: works
    // was asked last, then the remote row, then waits.
    local[works].last_prompt_at_unix_ms = Some(40);
    local[waits].last_prompt_at_unix_ms = Some(20);
    let starred = at("starred");
    stand(&mut local[starred], "seen", "none", "stopped", "5");
    local[starred].revisit = Some(Revisit {
        starred: true,
        read_ask: false,
        since_unix_ms: 10,
    });
    let read = at("read");
    stand(&mut local[read], "seen", "none", "stopped", "6");
    local[read].revisit = Some(Revisit {
        starred: false,
        read_ask: true,
        since_unix_ms: 20,
    });
    let resolved = at("resolved");
    stand(
        &mut local[resolved],
        "needs_you",
        "question",
        "stopped",
        "8",
    );
    local[resolved].resolved = Some(Resolution {
        at_unix_ms: 1,
        source: ResolveSource::Operator,
        session: None,
        activity: "stopped".into(),
    });
    let quiet = at("quiet");
    stand(&mut local[quiet], "seen", "none", "stopped", "9");
    local[quiet].last_prompt_at_unix_ms = Some(50);
    let panes: Vec<String> = local.iter().map(|row| row.pane_id.clone()).collect();
    runtime.snapshot.navigator.agents = local;
    let mut project = workspace(
        "ide",
        "ide",
        "/ide",
        panes
            .iter()
            .map(|name| {
                checkout(
                    "ide",
                    name,
                    &format!("/ide/{name}"),
                    Some(pane(name, &format!("/ide/{name}"))),
                )
            })
            .collect(),
    );
    project.device_id.clone_from(&local_id);
    runtime.snapshot.navigator.workspaces = vec![project];

    let away = "remote:mini:pane:p1";
    let mut device = crate::workspace::local_device(&crate::node::test_node(), None, None);
    device.id = "mini".into();
    device.label = Some("mini".into());
    device.kind = "remote".into();
    runtime.snapshot.navigator.devices.push(device);
    let mut remote = agents(&[(away, "working")]);
    stand(&mut remote[0], "working", "none", "working", "5");
    remote[0].last_prompt_at_unix_ms = Some(30);
    let mut remote_project = workspace(
        "docs",
        "docs",
        "/docs",
        vec![checkout("docs", "main", "/docs", Some(pane(away, "/docs")))],
    );
    remote_project.device_id = "mini".into();
    runtime.snapshot.status.remote = vec![RemoteStatusSnapshot {
        target_id: "mini".into(),
        state: "connected".into(),
        unreachable_since_unix_ms: None,
        message: None,
        files: RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        session: Some(RemoteSessionSnapshot {
            workspaces: vec![remote_project],
            agents: remote,
            active_tab_ids: Default::default(),
            focused_workspace_id: None,
            focused_checkout_id: None,
            focused_tab_id: None,
            focused_pane_id: None,
            pane_layouts: Vec::new(),
            pane_hook_tokens: Default::default(),
            issue_tokens: Default::default(),
            issue_links: Default::default(),
        }),
    }];
    assert!(runtime.refresh_agent_scopes());
    runtime
}

/// The phone's list of a settled runtime, from the snapshot sections hided
/// keeps for it (`hided/src/mobile/projection.rs`, `update_inputs`).
fn phone_of(runtime: &Runtime) -> Projection {
    let rest = json!({
        "navigator": {
            "agents": &runtime.snapshot.navigator.agents,
            "workspaces": &runtime.snapshot.navigator.workspaces,
            "devices": &runtime.snapshot.navigator.devices,
        },
        "status": {"remote": &runtime.snapshot.status.remote},
    });
    crate::agent_state::phone::project(&rest, &runtime.snapshot.navigator.devices[0].id)
}

/// Each top row of the phone's list by its group id, in the order drawn,
/// shown rows before folded ones.
fn phone_rows(phone: &Projection) -> Vec<(String, String)> {
    phone
        .groups
        .iter()
        .flat_map(|group| {
            group.rows.iter().chain(&group.more).map(|row| {
                let id = match row {
                    GroupRow::Agent(agent) => agent.pane_id.clone(),
                    GroupRow::Sleeping(session) => session.sleep_id.as_str().to_owned(),
                };
                (group.group.clone(), id)
            })
        })
        .collect()
}

/// The phone's id of a 태스크 list group: its own name, but 쉬는 중's is
/// protocol 5's `seen`, where 정리할 것's tasks rest too.
fn phone_id(group: TaskGroup) -> String {
    match group {
        TaskGroup::Resting | TaskGroup::Cleanup => "seen".into(),
        group => serde_json::to_value(group)
            .unwrap()
            .as_str()
            .unwrap()
            .into(),
    }
}

#[test]
fn the_phone_list_stands_every_task_in_the_group_the_desktop_task_list_draws_it_in() {
    let runtime = every_state();
    let devices = &runtime.snapshot.navigator.devices;
    let cards: Vec<_> = devices
        .iter()
        .flat_map(|device| &device.agent_scope.tasks.cards)
        .collect();
    // The desktop's 태스크 list cuts by the card's group (`web/src/taskList.ts`).
    let desktop: Vec<(&str, TaskGroup)> = cards
        .iter()
        .map(|card| (card.root.as_str(), card.group))
        .collect();
    let mut sorted = desktop.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        [
            ("ask", TaskGroup::NeedsYou),
            ("done", TaskGroup::Done),
            ("old-ask", TaskGroup::NeedsYou),
            ("quiet", TaskGroup::Resting),
            ("read", TaskGroup::Resting),
            ("remote:mini:pane:p1", TaskGroup::Working),
            ("resolved", TaskGroup::Resting),
            ("starred", TaskGroup::Revisit),
            ("stuck", TaskGroup::NeedsYou),
            ("waits", TaskGroup::Working),
            ("works", TaskGroup::Working),
        ],
        "the fixture covers every group the phone draws"
    );
    let phone = phone_of(&runtime);
    let listed = phone_rows(&phone);
    for (root, group) in &desktop {
        let on_phone: Vec<_> = listed.iter().filter(|(_, pane)| pane == root).collect();
        assert_eq!(on_phone.len(), 1, "{root} is one top row on the phone");
        assert_eq!(on_phone[0].0, phone_id(*group), "{root} stands apart");
    }
    assert_eq!(
        listed.len(),
        desktop.len(),
        "the phone lists no row of its own"
    );
    assert!(phone.off_list.is_empty());
    let works = phone.find(&crate::agent_state::phone::AgentKey {
        device_id: devices[0].id.clone(),
        pane_id: "works".into(),
    });
    assert_eq!(
        works.map(|row| row
            .children
            .iter()
            .map(|kid| kid.pane_id.as_str())
            .collect::<Vec<_>>()),
        Some(vec!["kid"]),
        "a task's child stands under its root"
    );
}

#[test]
fn the_phone_list_keeps_the_desktop_order_and_folds() {
    let runtime = every_state();
    let local = &runtime.snapshot.navigator.devices[0]
        .agent_scope
        .tasks
        .cards;
    let phone = phone_of(&runtime);
    let listed = phone_rows(&phone);
    // Each group in the order the desktop draws this Mac's tasks in, the
    // device's task mixed in by the same order.
    for group in [
        TaskGroup::NeedsYou,
        TaskGroup::Done,
        TaskGroup::Revisit,
        TaskGroup::Working,
        TaskGroup::Resting,
    ] {
        let desktop: Vec<&str> = local
            .iter()
            .filter(|card| card.group == group)
            .map(|card| card.root.as_str())
            .collect();
        let on_phone: Vec<&str> = listed
            .iter()
            .filter(|(id, pane)| *id == phone_id(group) && !pane.starts_with("remote:"))
            .map(|(_, pane)| pane.as_str())
            .collect();
        assert_eq!(on_phone, desktop, "{group:?}");
    }
    assert_eq!(
        listed
            .iter()
            .map(|(_, pane)| pane.as_str())
            .collect::<Vec<_>>(),
        [
            "ask",
            "old-ask",
            "stuck",
            "done",
            "starred",
            "works",
            "remote:mini:pane:p1",
            "waits",
            "quiet",
            "read",
            "resolved"
        ],
        "내 차례 newest ask first, then the block; 작업 중 by the latest request; 쉬는 중 by the time each shows"
    );
    // As the desktop draws them: every open group whole, 쉬는 중 folded behind its count.
    let folds: Vec<_> = phone
        .groups
        .iter()
        .map(|group| {
            (
                group.group.as_str(),
                group.rows.len(),
                group.more.len(),
                group.count,
            )
        })
        .collect();
    assert_eq!(
        folds,
        [
            ("needs_you", 3, 0, 3),
            ("done", 1, 0, 1),
            ("revisit", 1, 0, 1),
            ("working", 3, 0, 3),
            ("seen", 0, 3, 3)
        ]
    );
}

#[test]
fn a_task_put_away_rests_on_the_phone_and_asks_nothing() {
    let runtime = every_state();
    let phone = phone_of(&runtime);
    let row = phone
        .agents()
        .find(|row| row.pane_id == "resolved")
        .expect("a resolved task is listed in 쉬는 중");
    // Its row still asks, but the row says the group its task rests in and
    // draws as a resting one.
    assert_eq!(
        (
            row.group.as_str(),
            row.emphasized,
            row.notice_group.as_str()
        ),
        ("seen", false, "seen")
    );
    assert!(!row.holds_notification);
    let list =
        crate::agent_state::push::TurnList::of(&phone, &Default::default(), &Default::default());
    let key = row.key();
    assert!(list.lists_root(&key));
    assert!(list.get(&key).is_none(), "no notice says it");
}

#[test]
fn the_notice_list_s_turn_is_the_desktop_task_list_s_and_holds_no_task_put_away_or_delegated_child()
{
    // A task the operator put away (해결) asks again, and a delegated child
    // asks its parent: the notice list leaves both out, as the 태스크 list's
    // 내 차례 and the app's number do, so the tile and the phone's numbers
    // counted from the list say what the desktop says.
    let mut runtime = every_state();
    let kid = runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .position(|row| row.pane_id == "kid")
        .unwrap();
    stand(
        &mut runtime.snapshot.navigator.agents[kid],
        "needs_you",
        "question",
        "stopped",
        "8",
    );
    assert!(runtime.refresh_agent_scopes());
    let here = runtime.snapshot.navigator.devices[0].id.clone();
    let list = crate::agent_state::notices::Memo::default().compose(&runtime.snapshot);
    let needs_you = || {
        list.items
            .iter()
            .filter(|item| item.group == crate::agent_state::AgentGroup::NeedsYou)
    };
    let turn: Vec<&str> = needs_you()
        .filter_map(|item| match &item.place {
            crate::agent_state::notices::NoticePlace::Pane { device, pane_id }
                if *device == here =>
            {
                Some(pane_id.as_str())
            }
            _ => None,
        })
        .collect();
    let tasks = &runtime.snapshot.navigator.devices[0].agent_scope.tasks;
    assert!(
        !turn.contains(&"resolved") && !turn.contains(&"kid"),
        "{turn:?}"
    );
    assert_eq!(turn.len(), tasks.needs_you, "{turn:?}");
    let tile = list.tiles.iter().find(|tile| tile.device == here).unwrap();
    assert_eq!(tile.needs_you, tasks.needs_you);
    assert_eq!(
        needs_you().count(),
        runtime.snapshot.navigator.agent_scope.needs_you_lines,
        "the list's 내 차례 is the app's number"
    );
}

#[test]
fn a_starred_task_put_away_waits_in_revisit_wearing_its_star() {
    // Its row still stands in 내 차례, but the task waits in 다시 볼 것, so the
    // phone draws the ★ in the mark's place as the desktop does.
    let mut runtime = every_state();
    let row = runtime
        .snapshot
        .navigator
        .agents
        .iter_mut()
        .find(|row| row.pane_id == "resolved")
        .unwrap();
    row.revisit = Some(Revisit {
        starred: true,
        read_ask: false,
        since_unix_ms: 5,
    });
    assert!(runtime.refresh_agent_scopes());
    let phone = phone_of(&runtime);
    let revisit = phone
        .groups
        .iter()
        .find(|group| group.group == "revisit")
        .unwrap();
    let rows: Vec<_> = revisit
        .rows
        .iter()
        .map(|row| match row {
            GroupRow::Agent(agent) => (agent.pane_id.as_str(), agent.group.as_str(), agent.starred),
            GroupRow::Sleeping(_) => panic!("no sleeping task"),
        })
        .collect();
    assert_eq!(
        rows,
        [("resolved", "revisit", true), ("starred", "revisit", true)],
        "longest waiting first"
    );
}

#[test]
fn a_starred_task_that_waits_stays_at_work_with_its_star_after_the_title() {
    // The current state wins over the mark (operator decision 2026-11-11):
    // the ★ lifts a task into 다시 볼 것 only from rest, on both lists.
    let mut runtime = every_state();
    let row = runtime
        .snapshot
        .navigator
        .agents
        .iter_mut()
        .find(|row| row.pane_id == "waits")
        .unwrap();
    row.revisit = Some(Revisit {
        starred: true,
        read_ask: false,
        since_unix_ms: 1,
    });
    runtime.refresh_agent_scopes();
    let card = runtime.snapshot.navigator.devices[0]
        .agent_scope
        .tasks
        .cards
        .iter()
        .find(|card| card.root == "waits")
        .unwrap();
    assert_eq!(card.group, TaskGroup::Working);
    let phone = phone_of(&runtime);
    let row = phone.agents().find(|row| row.pane_id == "waits").unwrap();
    assert_eq!((row.group.as_str(), row.starred), ("working", true));
}
