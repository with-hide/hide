//! `hide agent spawn --group` (with-hide/hide#4265): the tab a spawn opens
//! goes in the operator's group of the name it gives, in the checkout the
//! catalog lists the tab under, whatever comes between the start and that
//! listing.
//!
//! Each spawn runs through the executor against the engine `beside_spawn`
//! fakes, which opens it pane `w2:p1` in tab `w2:t2`; the engine's sessions
//! that list the tab are then read as the core reads them.

use super::beside_spawn::{
    CHECKOUT, DEVICE, LOCAL_CHECKOUT, Spawner, caller_here_with_device, device_read, local_spawner,
    owner, project,
};
use super::device_catalog::{engine_workspace, session};
use super::*;
use crate::coordination::Command;
use crate::device_catalog::Fact;
use hide_node_link::catalog::{PathFact, PathFacts, RepositoryPlace};
use serde_json::{Value, json};

const HERE: &str = crate::node::TEST_NODE;
const REPO: &str = "/srv/repo";
/// The worktree of branch `fresh`, which the spawn makes or finds.
const FRESH: &str = "/srv/fresh";
const TAB: &str = "w2:t2";

struct Asked<'a> {
    group: Option<&'a str>,
    repo: &'a str,
    branch: Option<&'a str>,
    machine: Option<&'a str>,
    beside: bool,
    parent: Option<&'a str>,
}

const FRESH_IN_COMMANDER: Asked<'static> = Asked {
    group: Some("commander"),
    repo: REPO,
    branch: Some("fresh"),
    machine: None,
    beside: false,
    parent: None,
};

/// A caller on this machine with its own checkout in front, whose catalog has
/// the node's answer for its own folder and for the repository.
fn here() -> Spawner {
    let spawner = local_spawner();
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        runtime.catalog_from_coordinator = true;
        // No kit worker runs here: the read each start asks of it is answered
        // already, so none waits out its bound.
        runtime
            .start_passes
            .entry(HERE.to_owned())
            .or_default()
            .answered = u64::MAX;
        for path in [LOCAL_CHECKOUT, REPO] {
            let row = crate::workspace::registration(path, "", HERE).unwrap();
            runtime.snapshot.ui_state.workspace_registrations.push(row);
        }
    }
    answered(&spawner, &[LOCAL_CHECKOUT, REPO]);
    listed(&spawner, &[]);
    in_front(&spawner, LOCAL_CHECKOUT);
    spawner
}

/// The operator chooses the checkout at `path`.
fn in_front(spawner: &Spawner, path: &str) {
    let mut runtime = spawner.runtime.lock().unwrap();
    let (workspace, checkout) = runtime
        .catalog_workspaces()
        .flat_map(|workspace| &workspace.checkouts)
        .find(|row| row.path == path)
        .map(|row| (row.workspace_id.clone(), row.id.clone()))
        .expect("the checkout is listed");
    runtime.focus_checkout(&workspace, &checkout);
    runtime.sync_workspace_view();
    assert_eq!(
        runtime.front_workspace_key(),
        Some((HERE.to_owned(), path.to_owned()))
    );
}

/// The node answered for `paths`: the repository and its worktree, and every
/// other one as a plain folder.
fn answered(spawner: &Spawner, paths: &[&str]) {
    let mut facts = PathFacts::default();
    for path in paths {
        let branch = match *path {
            REPO => Some("main"),
            FRESH => Some("fresh"),
            _ => None,
        };
        facts.paths.insert(
            (*path).to_owned(),
            PathFact {
                comparison: (*path).to_owned(),
                exists: true,
                project: None,
                project_unread: None,
                repository: branch.map(|branch| RepositoryPlace {
                    root: (*path).to_owned(),
                    main_root: REPO.to_owned(),
                    branch: Some(branch.to_owned()),
                    head_oid: None,
                }),
            },
        );
    }
    spawner.runtime.lock().unwrap().catalog_paths =
        Arc::new(crate::workspace::PathIndex::new(facts));
}

/// The engine's session on this machine: the caller's tab, and `tabs` as
/// (tab, pane, folder).
fn listed(spawner: &Spawner, tabs: &[(&str, &str, &str)]) {
    let caller = ("w1:t1", "sender", LOCAL_CHECKOUT);
    let all: Vec<_> = std::iter::once(&caller).chain(tabs).collect();
    let workspace = |tab: &str| tab.split_once(':').unwrap().0.to_owned();
    let payload = crate::sidebar::owned_label_fixture(json!({
        "agents": [],
        "focused_workspace_id": "w1",
        "focused_pane_id": "sender",
        "workspaces": all.iter().map(|(tab, ..)| json!({
            "workspace_id": workspace(tab), "label": "", "active_tab_id": tab
        })).collect::<Vec<_>>(),
        "tabs": all.iter().map(|(tab, ..)| json!({
            "workspace_id": workspace(tab), "tab_id": tab, "label": "", "number": 1
        })).collect::<Vec<_>>(),
        "panes": all.iter().map(|(tab, pane, cwd)| json!({
            "workspace_id": workspace(tab), "tab_id": tab, "pane_id": pane, "cwd": cwd,
            "terminal_id": format!("terminal-{pane}")
        })).collect::<Vec<_>>(),
        "layouts": all.iter().map(|(tab, pane, _)| json!({
            "workspace_id": workspace(tab), "tab_id": tab, "zoomed": false,
            "area": {"x": 0, "y": 0, "width": 80, "height": 24},
            "focused_pane_id": pane,
            "panes": [{"pane_id": pane, "rect": {"x": 0, "y": 0, "width": 80, "height": 24}}],
            "splits": []
        })).collect::<Vec<_>>(),
    }))
    .expect("a session");
    let mut runtime = spawner.runtime.lock().unwrap();
    runtime.ingest_session(Ok(payload));
    runtime.sync_workspace_view();
}

/// The spawn as the core admits it, run off its lock.
fn spawn(spawner: &Spawner, intent: &str, asked: Asked<'_>) -> Result<Value, String> {
    let context = {
        let mut runtime = spawner.runtime.lock().unwrap();
        runtime.install_delivery_client(spawner.client.clone());
        runtime
            .workspace_control_query(
                &spawner.actor.device_id,
                &spawner.actor.pane_id,
                crate::workspace_control::Query::Info,
            )
            .expect("the caller's checkout")
            .context
    };
    crate::coordination::run(
        spawner.client.clone(),
        crate::delivery::worker::Authority {
            caller: spawner.actor.pane_id.clone(),
            context,
            also_reads: Vec::new(),
            proven: crate::delivery::worker::Proven::Now,
            registers: Vec::new(),
            written: None,
        },
        spawner.actor.clone(),
        Command::Spawn {
            pick: None,
            mission: None,
            plan_node: None,
            plan: None,
            parent: asked.parent.map(str::to_owned),
            machine: asked.machine.map(str::to_owned),
            name: "worker".into(),
            intent: intent.into(),
            kind: "codex".into(),
            repo: Some(asked.repo.into()),
            branch: asked.branch.map(str::to_owned),
            path: None,
            args: Vec::new(),
            launch: Default::default(),
            task: None,
            brief: None,
            beside: asked.beside,
            group: asked.group.map(str::to_owned),
            profile: None,
        },
    )
}

/// The checkout's groups as a window reads them, the ungrouped tabs first;
/// none when Hide keeps nothing for it.
fn groups(spawner: &Spawner, device: &str, path: &str) -> Vec<(String, Vec<String>)> {
    let runtime = spawner.runtime.lock().unwrap();
    let store = runtime.workspace_views.as_ref().unwrap();
    store.views.get(device, path).map_or(Vec::new(), |view| {
        view.agent_groups_snapshot(&|_| None)
            .groups
            .into_iter()
            .map(|group| (group.name.unwrap_or_default(), group.tabs))
            .collect()
    })
}

fn grouped(name: &str, tab: &str) -> Vec<(String, Vec<String>)> {
    vec![
        (String::new(), Vec::new()),
        (name.to_owned(), vec![tab.to_owned()]),
    ]
}

fn view_of<T>(
    spawner: &Spawner,
    change: impl FnOnce(&mut crate::workspace_views::WorkspaceView) -> T,
) -> T {
    let mut runtime = spawner.runtime.lock().unwrap();
    let store = runtime.workspace_views.as_mut().unwrap();
    change(store.views.entry(HERE, FRESH))
}

/// A new worktree is listed a while after the spawn made it, and its folder's
/// project is known later still. The tab waits for both, then goes in the
/// group, made there, with the ungrouped tabs still in front.
#[test]
fn the_tab_of_a_new_worktree_goes_in_its_group_once_the_worktree_is_listed() {
    let spawner = here();
    spawner.unmade(true);
    let child = spawn(&spawner, "daily", FRESH_IN_COMMANDER).unwrap();
    assert_eq!(child["project"], FRESH);
    assert!(child.get("group_unplaced").is_none());

    listed(&spawner, &[]);
    assert!(groups(&spawner, HERE, FRESH).is_empty());
    listed(&spawner, &[(TAB, "w2:p1", FRESH)]);
    assert!(groups(&spawner, HERE, FRESH).is_empty());

    answered(&spawner, &[LOCAL_CHECKOUT, REPO, FRESH]);
    listed(&spawner, &[(TAB, "w2:p1", FRESH)]);
    assert_eq!(groups(&spawner, HERE, FRESH), grouped("commander", TAB));
    assert_eq!(
        view_of(&spawner, |view| view.agent_groups.selected.clone()),
        None
    );
}

/// The tab can be listed before the spawn has recorded its pane; the record
/// places it then, in the group the operator has already.
#[test]
fn a_tab_listed_before_its_spawn_is_recorded_goes_in_the_group_that_exists() {
    let spawner = here();
    answered(&spawner, &[LOCAL_CHECKOUT, REPO, FRESH]);
    listed(
        &spawner,
        &[("w3:t1", "w3:p1", FRESH), (TAB, "w2:p1", FRESH)],
    );
    view_of(&spawner, |view| {
        let group = view.create_agent_group("commander").unwrap();
        view.move_agent_to_group("w3:t1", Some(&group), 1).unwrap();
    });
    spawn(
        &spawner,
        "daily",
        Asked {
            group: Some("  commander "),
            ..FRESH_IN_COMMANDER
        },
    )
    .unwrap();
    assert_eq!(
        groups(&spawner, HERE, FRESH),
        [
            (String::new(), Vec::new()),
            (
                "commander".to_owned(),
                vec!["w3:t1".to_owned(), TAB.to_owned()]
            ),
        ]
    );
    assert_eq!(
        view_of(&spawner, |view| view
            .selected_agent_layout()
            .active()
            .map(str::to_owned)),
        Some("w3:t1".to_owned()),
        "the tab the group shows stays"
    );
}

/// `--repo` names a folder inside a registered one, so the sidebar lists the
/// tab under the registered folder: the group is made there, and nothing is
/// kept for the folder as it was typed.
#[test]
fn the_tab_of_a_folder_below_a_registered_one_goes_in_the_registered_folders_group() {
    const NOTES: &str = "/home/me/notes";
    const BELOW: &str = "/home/me/notes/daily";
    let spawner = here();
    let row = crate::workspace::registration(NOTES, "", HERE).unwrap();
    spawner
        .runtime
        .lock()
        .unwrap()
        .snapshot
        .ui_state
        .workspace_registrations
        .push(row);
    answered(&spawner, &[LOCAL_CHECKOUT, REPO, NOTES, BELOW]);
    listed(&spawner, &[]);
    owner(&spawner, HERE, BELOW);
    spawn(
        &spawner,
        "daily",
        Asked {
            repo: BELOW,
            branch: None,
            ..FRESH_IN_COMMANDER
        },
    )
    .unwrap();
    listed(&spawner, &[(TAB, "w2:p1", BELOW)]);
    assert_eq!(groups(&spawner, HERE, NOTES), grouped("commander", TAB));
    assert!(groups(&spawner, HERE, BELOW).is_empty());
}

/// Hide restarts after the spawn recorded its pane and before its tab is
/// listed: the record alone places the tab in the next run.
#[test]
fn a_restart_before_the_tab_is_listed_still_groups_it() {
    let first = here();
    spawn(&first, "daily", FRESH_IN_COMMANDER).unwrap();
    let kept = first.ledger();
    drop(first);

    let next = here();
    answered(&next, &[LOCAL_CHECKOUT, REPO, FRESH]);
    next.runtime
        .lock()
        .unwrap()
        .publish_delivery(Arc::new(kept), false);
    listed(&next, &[(TAB, "w2:p1", FRESH)]);
    assert_eq!(groups(&next, HERE, FRESH), grouped("commander", TAB));
}

/// The same intent asked again answers the same agent and places nothing
/// again, so a tab the operator moved since stays where they put it, in the
/// next run too; the same intent with another group is another spawn.
#[test]
fn a_retry_places_nothing_and_the_operators_move_stands() {
    let spawner = here();
    answered(&spawner, &[LOCAL_CHECKOUT, REPO, FRESH]);
    let child = spawn(&spawner, "daily", FRESH_IN_COMMANDER).unwrap();
    let tab = [(TAB, "w2:p1", FRESH)];
    listed(&spawner, &tab);
    assert_eq!(groups(&spawner, HERE, FRESH), grouped("commander", TAB));

    view_of(&spawner, |view| {
        view.move_agent_to_group(TAB, None, 1).unwrap()
    });
    let moved = [
        (String::new(), vec![TAB.to_owned()]),
        ("commander".to_owned(), Vec::new()),
    ];
    let again = spawn(&spawner, "daily", FRESH_IN_COMMANDER).unwrap();
    assert_eq!(again["id"], child["id"]);
    listed(&spawner, &tab);
    assert_eq!(groups(&spawner, HERE, FRESH), moved);
    // The store took the record before the retry's own step.
    let record = &spawner.ledger().spawns[0];
    assert_eq!(record.grouped.as_deref(), Some("w2:p1"));
    assert!(!record.owes_group());
    assert!(
        matches!(record.command(), Command::Spawn { group: Some(name), .. } if name == "commander"),
        "a start tried again from its record names the group too"
    );

    for group in [None, Some("reviews")] {
        assert_eq!(
            spawn(
                &spawner,
                "daily",
                Asked {
                    group,
                    ..FRESH_IN_COMMANDER
                }
            ),
            Err("intent_conflict".to_owned())
        );
    }
    assert_eq!(spawner.ledger().spawns.len(), 1);
}

/// The operator put the tab in a group of theirs before the step reached it.
#[test]
fn a_tab_the_operator_grouped_first_stays_there() {
    let spawner = here();
    listed(&spawner, &[(TAB, "w2:p1", FRESH)]);
    view_of(&spawner, |view| {
        view.reconcile_agent_groups(
            &[(TAB.to_owned(), false)],
            0,
            &Default::default(),
            &Default::default(),
        )
        .unwrap();
        let theirs = view.create_agent_group("theirs").unwrap();
        view.move_agent_to_group(TAB, Some(&theirs), 1).unwrap();
    });
    answered(&spawner, &[LOCAL_CHECKOUT, REPO, FRESH]);
    listed(&spawner, &[(TAB, "w2:p1", FRESH)]);
    spawn(&spawner, "daily", FRESH_IN_COMMANDER).unwrap();
    assert_eq!(groups(&spawner, HERE, FRESH), grouped("theirs", TAB));
    // Out of it again, the tab is still theirs.
    view_of(&spawner, |view| {
        view.move_agent_to_group(TAB, None, 2).unwrap()
    });
    listed(&spawner, &[(TAB, "w2:p1", FRESH)]);
    assert_eq!(
        groups(&spawner, HERE, FRESH),
        [
            (String::new(), vec![TAB.to_owned()]),
            ("theirs".to_owned(), Vec::new()),
        ]
    );
}

fn fill(spawner: &Spawner) {
    view_of(spawner, |view| {
        for n in 1..=crate::agent_groups::GROUP_LIMIT {
            view.create_agent_group(&format!("group {n}")).unwrap();
        }
        view.select_agent_group(None).unwrap();
    });
}

/// A listed checkout with 32 groups refuses a new one before anything is
/// registered, reserved or made, and still takes one of its own.
#[test]
fn a_listed_checkout_with_every_group_taken_refuses_a_new_one_first() {
    let spawner = here();
    answered(&spawner, &[LOCAL_CHECKOUT, REPO, FRESH]);
    listed(&spawner, &[("w3:t1", "w3:p1", FRESH)]);
    fill(&spawner);
    assert_eq!(
        spawn(&spawner, "daily", FRESH_IN_COMMANDER),
        Err("group_limit".to_owned())
    );
    assert!(spawner.ledger().spawns.is_empty());
    for method in ["create_worktree", "launch_tab", "start_agent"] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }

    spawn(
        &spawner,
        "daily",
        Asked {
            group: Some("group 32"),
            ..FRESH_IN_COMMANDER
        },
    )
    .unwrap();
    listed(
        &spawner,
        &[("w3:t1", "w3:p1", FRESH), (TAB, "w2:p1", FRESH)],
    );
    assert_eq!(
        groups(&spawner, HERE, FRESH).last(),
        Some(&("group 32".to_owned(), vec![TAB.to_owned()]))
    );
}

/// A checkout that turns out full once the agent runs says so in the spawn's
/// answer, and the tab goes in the group once there is room, on a machine
/// where nothing else moves too.
#[test]
fn a_checkout_found_full_is_told_in_the_answer_and_groups_the_tab_once_there_is_room() {
    let spawner = here();
    // What an earlier worktree at that path left behind.
    fill(&spawner);
    let answer = spawn(&spawner, "daily", FRESH_IN_COMMANDER).unwrap();
    assert_eq!(answer["group_unplaced"], "group_limit");

    answered(&spawner, &[LOCAL_CHECKOUT, REPO, FRESH]);
    listed(&spawner, &[(TAB, "w2:p1", FRESH)]);
    assert_eq!(
        groups(&spawner, HERE, FRESH)[0],
        (String::new(), vec![TAB.to_owned()])
    );
    let again = spawn(&spawner, "daily", FRESH_IN_COMMANDER).unwrap();
    assert_eq!(again["group_unplaced"], "group_limit");

    let first = view_of(&spawner, |view| view.agent_groups.items[0].id.clone());
    view_of(&spawner, |view| view.dissolve_agent_group(&first).unwrap());
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        let interval = crate::runtime::RELOCATION_RETRY_INTERVAL_MS;
        assert!(runtime.tick_relocation_retries(unix_milliseconds() + interval));
    }
    assert_eq!(
        groups(&spawner, HERE, FRESH).last(),
        Some(&("commander".to_owned(), vec![TAB.to_owned()]))
    );
    let placed = spawn(&spawner, "daily", FRESH_IN_COMMANDER).unwrap();
    assert!(placed.get("group_unplaced").is_none());
}

/// The operator looks at the tab when it is placed: it stays on screen with
/// the keyboard, and its group comes to the front with it.
#[test]
fn a_tab_on_screen_stays_there_as_it_joins_its_group() {
    let spawner = here();
    spawn(&spawner, "daily", FRESH_IN_COMMANDER).unwrap();
    // The operator is on the tab before the spawn's record reaches this run.
    answered(&spawner, &[LOCAL_CHECKOUT, REPO, FRESH]);
    let mut kept = (*spawner.runtime.lock().unwrap().delivery_state().unwrap()).clone();
    let owed = kept.clone();
    kept.spawns.clear();
    spawner
        .runtime
        .lock()
        .unwrap()
        .publish_delivery(Arc::new(kept), false);
    listed(&spawner, &[(TAB, "w2:p1", FRESH)]);
    in_front(&spawner, FRESH);
    let mut runtime = spawner.runtime.lock().unwrap();
    assert_eq!(runtime.focused_visible_tab_id().as_deref(), Some(TAB));
    let keyboard = runtime.snapshot.focused.pane_id.clone();

    runtime.publish_delivery(Arc::new(owed), false);
    runtime.sync_workspace_view();
    assert_eq!(runtime.focused_visible_tab_id().as_deref(), Some(TAB));
    assert_eq!(runtime.snapshot.focused.pane_id, keyboard);
    let view = runtime
        .workspace_views
        .as_ref()
        .unwrap()
        .views
        .get(HERE, FRESH)
        .unwrap();
    assert_eq!(
        view.agent_groups.selected.as_deref(),
        view.agent_tab_group(TAB).flatten()
    );
    assert_eq!(view.selected_agent_layout().active(), Some(TAB));
}

/// A spawn on a connected device: its tab waits until the device answered
/// which project its folder belongs to, then goes in the group of that
/// device's checkout.
#[test]
fn a_devices_tab_goes_in_the_group_of_the_devices_checkout() {
    let spawner = caller_here_with_device();
    spawn(
        &spawner,
        "daily",
        Asked {
            branch: Some("topic"),
            machine: Some(DEVICE),
            ..FRESH_IN_COMMANDER
        },
    )
    .unwrap();
    let mut row = engine_workspace(DEVICE, "w2", CHECKOUT, &[(TAB, CHECKOUT)]);
    let pane = &mut row.checkouts[0].tabs[0].panes[0];
    pane.id = format!("remote:{DEVICE}:pane:w2:p1");
    pane.terminal_id = Some("terminal-w2:p1".into());
    spawner
        .runtime
        .lock()
        .unwrap()
        .ingest_remote_session(DEVICE, Ok(session(vec![row])));
    let tab = format!("remote:{DEVICE}:tab:{TAB}");
    assert_eq!(
        groups(&spawner, DEVICE, CHECKOUT),
        [(String::new(), vec![tab.clone()])]
    );
    device_read(
        &spawner,
        Fact::Known(project(hide_project::ProjectKind::Git)),
    );
    assert_eq!(
        groups(&spawner, DEVICE, CHECKOUT),
        grouped("commander", &tab)
    );
}

/// A group holds the operator's own tabs, so `--group` with `--beside` or
/// `--parent`, and a name no group can take, are refused before anything is
/// registered, reserved or made.
#[test]
fn a_spawn_no_group_can_hold_is_refused_before_anything_is_made() {
    let spawner = here();
    for (asked, refusal) in [
        (
            Asked {
                beside: true,
                ..FRESH_IN_COMMANDER
            },
            "group_with_beside",
        ),
        (
            Asked {
                parent: Some("here"),
                ..FRESH_IN_COMMANDER
            },
            "group_with_parent",
        ),
        (
            Asked {
                group: Some("two\nlines"),
                ..FRESH_IN_COMMANDER
            },
            "invalid_group_name",
        ),
        (
            Asked {
                group: Some("   "),
                ..FRESH_IN_COMMANDER
            },
            "invalid_group_name",
        ),
    ] {
        assert_eq!(spawn(&spawner, "daily", asked), Err(refusal.to_owned()));
    }
    assert!(spawner.ledger().spawns.is_empty());
    for method in ["split_beside", "create_worktree", "launch_tab"] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }
}
