//! A mission whose nodes work in their own repositories (PRD
//! mission-multi-repo): the plan reads each repository on the mission's
//! machine, each node's pull requests are read in its own repository, and
//! two repositories' pull requests of one number stay apart.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use serde_json::json;

use super::missions::{PROJECT, command, conducting, github, pull, with_worker_and_reviewer};
use super::path_read;
use crate::missions::NodeStatus;
use crate::model::{GithubSnapshot, PullRequestBadge};

/// A Git repository at `dir` with one commit on `main`, as its machine
/// reads it: its main worktree, in the spelling the machine compares.
pub(super) fn repository(dir: &Path) -> String {
    std::fs::create_dir_all(dir).unwrap();
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=Hide",
                "-c",
                "user.email=hide@example.invalid",
            ])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    hide_platform::path::to_wire(&hide_platform::fs::identity::canonical(dir).unwrap()).unwrap()
}

/// The read of the repository at `root` with `pulls`.
fn read_of(root: &str, pulls: Vec<crate::model::PullRequestSnapshot>) -> GithubSnapshot {
    let mut read = github(pulls, false);
    read.projects[0].root_path = root.into();
    read
}

/// c3's flow in the core (PRD mission-multi-repo B-1, B-3, B-9, B-27): a
/// mission in a plain folder plans its nodes in two Git repositories no
/// project row holds, by their paths; each node's `#12` is read in its own
/// repository, the operator's merge turn names fe-a's alone, a node on a
/// line of another repository's node merges after it without stacking, and
/// a pull request written with another repository's key is not attached.
#[test]
fn a_plain_folder_missions_nodes_work_in_two_unregistered_repositories_apart() {
    let folder = tempfile::tempdir().unwrap();
    let be = repository(&folder.path().join("be-a"));
    let fe = repository(&folder.path().join("fe-a"));
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.own_node = Arc::new(hide_node::Local::new(Some(folder.path().to_owned())));
    runtime.worktree_catalog.projects.clear();
    runtime.catalog_paths = path_read(PROJECT, Some(hide_project::ProjectKind::Folder));
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "로그인 개편"}),
    )
    .unwrap();
    let plan = json!({"op": "plan", "plan": {
    "scope": "merge",
    "repos": {"be-a": {"path": be}, "fe-a": {"path": fe}},
    "nodes": [
        {"key": "api", "title": "API", "kind": "change", "delivery": "pr", "repos": ["be-a"],
         "criteria": ["the contract test passes"], "gate": null},
        {"key": "login", "title": "Login", "kind": "change", "delivery": "pr", "repos": ["fe-a"],
         "depends_on": ["api:c1"], "criteria": ["it logs in"], "gate": null},
    ]}});
    command(&mut runtime, "sender", plan).unwrap();
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(mission.plain_folder);
    let roots: Vec<&str> = mission
        .blueprint
        .repos
        .iter()
        .map(|repo| repo.root.as_str())
        .collect();
    assert_eq!(roots, [be.as_str(), fe.as_str()]);
    let (api, login) = (mission.node_at(0), mission.node_at(1));
    // Another repository's line: merged after, never stacked on.
    assert!(mission.stacks_on(login).is_none());
    assert_eq!(
        mission.merges_after(login).map(|node| node.key.clone()),
        Some(api.key.clone())
    );
    // Read beside the rows the sidebar shows, and no row is made of them.
    assert_eq!(runtime.mission_read_roots(), [be.clone(), fe.clone()]);
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    // `fe-a#12` names a repository the api node does not work in.
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "api", "patch": {"pr": 12, "pr_place": {"repo": "fe-a"}}}),
    )
    .unwrap_err();
    assert!(
        refused.starts_with("change_request_other_repository"),
        "{refused}"
    );
    assert!(
        runtime.missions.book.get("mission-1").unwrap().nodes[0]
            .prs
            .is_empty()
    );
    for (node, written) in [("api", "be-a"), ("login", "fe-a")] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": "working", "pr": 12, "pr_place": {"repo": written}}}),
        )
        .unwrap();
    }
    let head = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    let mut read = read_of(&be, vec![pull(12, head, PullRequestBadge::Merged, None)]);
    let mut fe_read = read_of(&fe, vec![pull(12, head, PullRequestBadge::Open, None)]);
    fe_read.projects[0].pull_requests[0].url = "https://github.com/acme/fe-a/pull/12".into();
    read.projects.extend(fe_read.projects);
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.github = read;
    let view = runtime.mission_view_of("mission-1").unwrap();
    let keys: Vec<(&str, bool, bool)> = view
        .repos
        .iter()
        .map(|repo| (repo.key.as_str(), repo.git, repo.worked))
        .collect();
    assert_eq!(keys[1..], [("be-a", true, true), ("fe-a", true, true)]);
    assert_eq!((keys[0].1, keys[0].2), (false, false));
    let node = |key: &str| view.nodes.iter().find(|node| node.key == key).unwrap();
    let pr = |key: &str| (node(key).prs[0].repo.clone(), node(key).pr_state);
    assert_eq!(
        pr("api"),
        ("be-a".to_owned(), Some(crate::model::PrState::Merged))
    );
    assert_ne!(pr("login").1, Some(crate::model::PrState::Merged));
    assert_eq!(pr("login").0, "fe-a");
    assert_eq!(
        node("login").pr_url.as_deref(),
        Some("https://github.com/acme/fe-a/pull/12")
    );
    assert_eq!(node("login").repos[0].key, "fe-a");
    // Each node is read in its own repository: the merged #12 is api's.
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let seen = |at: usize| mission.nodes[at].pr_seen.first().map(|seen| seen.merged);
    assert_eq!((seen(0), seen(1)), (Some(true), Some(false)));
    assert_ne!(mission.nodes[1].status, NodeStatus::Done);
}

/// A plain-folder mission as a build before repositories kept it: each
/// of `nodes` (key, worker, the repository its worker started in, its pull
/// request) a general node with its worker in a worktree of that
/// repository, its pull request and no repository named. Answers the
/// ledger that records where each worker started, which the runtime is not
/// given yet, and the code host's read of each repository.
fn upgraded(
    runtime: &mut crate::runtime::Runtime,
    nodes: &[(&str, &str, &str, u32)],
) -> (crate::delivery::ledger::Ledger, GithubSnapshot) {
    runtime.worktree_catalog.projects.clear();
    runtime.catalog_paths = path_read(PROJECT, Some(hide_project::ProjectKind::Folder));
    command(runtime, "sender", json!({"op": "create", "title": "배포"})).unwrap();
    let plan: Vec<_> = nodes
        .iter()
        .map(|(key, ..)| {
            json!({"key": key, "title": key, "kind": "general", "preset": "deploy",
                "criteria": ["it is deployed"], "gate": null})
        })
        .collect();
    command(
        runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": plan}}),
    )
    .unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(runtime);
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let head = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    let mut read = github(Vec::new(), false);
    read.projects.clear();
    for (at, (_, agent, root, number)) in nodes.iter().enumerate() {
        let worktree = format!("{root}.worktrees/{agent}");
        for row in &mut ledger.agents {
            if row.id == *agent {
                row.project = Some(worktree.clone());
            }
        }
        runtime
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: (*root).into(),
                worktrees: vec![crate::model::WorktreeSnapshot {
                    path: worktree,
                    ..Default::default()
                }],
                ..Default::default()
            });
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        mission.nodes[at].agent_id = Some((*agent).into());
        mission.nodes[at].status = NodeStatus::Working;
        mission.nodes[at].prs = vec![*number];
        let mut pulls = github(
            vec![pull(*number, head, PullRequestBadge::Open, None)],
            false,
        );
        pulls.projects[0].root_path = (*root).into();
        pulls.projects[0].pull_requests[0].url =
            format!("https://github.com/acme/{agent}/pull/{number}");
        read.projects.extend(pulls.projects);
    }
    (ledger, read)
}

/// Verification row 1, the upgrade fixture (PRD mission-multi-repo B-26,
/// B-36, D-19): a plain folder's general node a build before kept with its
/// worker's pull request and no repository is given its worker's
/// repository by the first read the ledger answers, never while it does
/// not, keeps its pull request meanwhile and says why it reads none, and
/// reads the pull request there; the key stays through a save and a reload.
#[test]
fn an_upgraded_plain_folder_node_works_in_its_workers_repository_once_the_ledger_reads() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (ledger, read) = upgraded(&mut runtime, &[("deploy", "agent-2", "/work/Web App", 17)]);
    // The ledger unread: the node stays as it was, its pull request kept,
    // and `hide mission show <node>` says why and what decides it.
    runtime.delivery_ledger = Err("ledger_unavailable".into());
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(mission.blueprint.nodes[0].repos.is_empty());
    assert_eq!(mission.nodes[0].prs, [17]);
    let (shown, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "show", "node": "deploy"}),
    )
    .unwrap();
    let reason = shown["unread_reason"].as_str().unwrap();
    assert!(reason.starts_with("repo undecided"), "{reason}");
    assert!(reason.contains("\"repos\""), "{reason}");
    // Read again, it binds the worker's repository by a key made from its
    // folder's name, and reads the pull request there.
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.github = read.clone();
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(mission.blueprint.nodes[0].repos, ["web-app"]);
    assert_eq!(mission.blueprint.repos[0].root, "/work/Web App");
    let view = runtime.mission_view_of("mission-1").unwrap();
    assert_eq!(
        view.nodes[0].pr_url.as_deref(),
        Some("https://github.com/acme/agent-2/pull/17")
    );
    let (shown, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "show", "node": "deploy"}),
    )
    .unwrap();
    assert!(shown.get("unread_reason").is_none(), "{shown}");
    // The same read again changes nothing, and a save and a reload keep it.
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let before = mission.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(mission.blueprint, before.blueprint);
    let again = crate::missions::decode(&crate::missions::encode_mission(mission).unwrap())
        .unwrap()
        .book
        .missions
        .remove(0);
    assert_eq!(again.blueprint.nodes[0].repos, ["web-app"]);
    assert_eq!(crate::missions::schema_of(&again), 6);
}

/// The same upgrade for each folder name a worker's repository may have
/// (PRD mission-multi-repo B-36, D-2): Hide makes a key every system keeps
/// from it, the home's name included, reads its pull request there, and
/// makes the same key again on a reload; two nodes whose workers started
/// in two repositories are each given their own.
#[test]
fn an_upgraded_nodes_key_is_made_from_any_folder_name_and_kept() {
    let long = format!("/work/{}.x", "a".repeat(47));
    for (root, key) in [
        ("/work/Web App", "web-app"),
        ("/work/FE-A", "fe-a"),
        ("/work/서비스", "repo"),
        ("/work/_web", "web"),
        (long.as_str(), &"a".repeat(47)[..]),
        ("/work/con", "repo"),
        ("/work/fixture", "fixture-2"),
    ] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        let (ledger, read) = upgraded(&mut runtime, &[("deploy", "agent-2", root, 17)]);
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
        runtime.github = read.clone();
        let mission = runtime.missions.book.get("mission-1").unwrap();
        assert_eq!(mission.blueprint.nodes[0].repos, [key], "{root}");
        let view = runtime.mission_view_of("mission-1").unwrap();
        assert!(view.nodes[0].pr_url.is_some(), "{root}");
        let again = crate::missions::decode(&crate::missions::encode_mission(mission).unwrap())
            .unwrap()
            .book
            .missions
            .remove(0);
        runtime.missions.book.missions = vec![again];
        runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
        let mission = runtime.missions.book.get("mission-1").unwrap();
        assert_eq!(mission.blueprint.nodes[0].repos, [key], "{root} reloaded");
        assert_eq!(mission.blueprint.repos.len(), 1, "{root}");
    }
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (ledger, read) = upgraded(
        &mut runtime,
        &[
            ("deploy", "agent-2", "/work/fe", 17),
            ("docs", "agent-3", "/work/be", 17),
        ],
    );
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.github = read;
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let repos: Vec<&[String]> = mission
        .blueprint
        .nodes
        .iter()
        .map(|node| &node.repos[..])
        .collect();
    assert_eq!(repos, [&["fe".to_owned()][..], &["be".to_owned()][..]]);
    let view = runtime.mission_view_of("mission-1").unwrap();
    let urls: Vec<_> = view
        .nodes
        .iter()
        .map(|node| node.pr_url.as_deref())
        .collect();
    assert_eq!(
        urls,
        [
            Some("https://github.com/acme/agent-2/pull/17"),
            Some("https://github.com/acme/agent-3/pull/17")
        ]
    );
}

/// Verification row 1, a shelved mission found from another repository's
/// project (PRD mission-multi-repo B-31): a mission whose home is another
/// folder but whose plan names this project's repository is listed here
/// once it is shelved, and one that names neither is not.
#[test]
fn a_shelved_mission_is_listed_in_the_project_of_a_repository_it_names() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "상점"}),
    )
    .unwrap();
    let book = &mut runtime.missions.book;
    let mut missions = std::mem::take(&mut book.missions);
    let mut other = missions[0].clone();
    other.id = "mission-2".into();
    missions.push(other);
    for mission in &mut missions {
        mission.project = format!("/work/{}", mission.id);
    }
    missions[0].blueprint.repos = vec![crate::mission_repos::RepoPlan {
        key: "fixture".into(),
        path: PROJECT.into(),
        root: PROJECT.into(),
        destination: None,
        check: None,
    }];
    book.shelved = missions
        .iter()
        .map(crate::missions::MissionLine::of)
        .collect();
    let (list, _) = command(&mut runtime, "sender", json!({"op": "list"})).unwrap();
    let items: Vec<(&str, bool)> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| (item["id"].as_str().unwrap(), item["shelved"] == true))
        .collect();
    assert_eq!(items, [("mission-1", true)]);
}

/// A node working in a repository besides its mission's home starts its
/// worker on another device where that device holds a clone of the node's
/// own repository, by the id its code host gives it, never where it holds
/// only the home's (PRD mission-multi-repo D-13, B-33); a checker, whose
/// intent names no node, is admitted on the same facts; and a device with
/// two clones of it is asked which one, by the repository's key and their
/// folders.
#[test]
fn a_nodes_worker_on_another_device_starts_where_its_own_repository_is_cloned() {
    use super::missions::{DEVICE, DEVICE_ROOT, device_status, repository_read};
    let folder = tempfile::tempdir().unwrap();
    let lib = repository(&folder.path().join("lib"));
    let fixture = conducting();
    let conductor = fixture.conductor.clone();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.own_node = Arc::new(hide_node::Local::new(Some(folder.path().to_owned())));
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "공유 라이브러리"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"repos": {"lib": {"path": lib}}, "nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr", "repos": ["lib"],
             "criteria": ["it works"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let mut read = repository_read(PROJECT, Some("R_1"));
    read.projects
        .extend(repository_read(&lib, Some("R_3")).projects);
    runtime.github = read;
    runtime
        .snapshot
        .status
        .remote
        .push(device_status("connected", Vec::new()));
    runtime
        .device_worktrees
        .insert(DEVICE.into(), Default::default());
    let admit = |runtime: &crate::runtime::Runtime, intent: &str| {
        runtime
            .mission_spawn_admission(&conductor, Some(DEVICE), intent, true)
            .map(|admission| admission.map(|admission| admission.mission))
    };
    // The device holds the home's repository alone: not the node's.
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(DEVICE_ROOT, Some("R_1")));
    assert_eq!(
        admit(&runtime, "mission-1:fix").unwrap_err(),
        "mission_machine_no_repository"
    );
    // It holds the node's: its worker works in that clone.
    const CLONE: &str = "/Users/example/lib";
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(CLONE, Some("R_3")));
    let mission = Some("mission-1".to_owned());
    assert_eq!(admit(&runtime, "mission-1:fix").unwrap(), mission);
    assert_eq!(admit(&runtime, "mission-1:review-fix").unwrap(), mission);
    assert_eq!(
        runtime
            .node_worker_place(&conductor, Some(DEVICE), "mission-1:fix")
            .unwrap()
            .as_deref(),
        Some(CLONE)
    );
    // On the mission's own machine it works in the node's repository, a
    // fresh worker's attempt (`:2`) too; a checker's intent names no node.
    for intent in ["mission-1:fix", "mission-1:fix:2"] {
        assert_eq!(
            runtime.node_worker_place(&conductor, None, intent).unwrap(),
            Some(lib.clone()),
            "{intent}"
        );
    }
    for intent in ["mission-1:review-fix", "mission-1:fix:x", "mission-1:fix:"] {
        assert_eq!(
            runtime.node_worker_place(&conductor, None, intent).unwrap(),
            None,
            "{intent}"
        );
    }
    // Two clones of it there: which one is asked, never guessed.
    let mut two = repository_read(CLONE, Some("R_3"));
    two.projects
        .extend(repository_read("/Users/example/lib-2", Some("R_3")).projects);
    runtime.device_github.insert(DEVICE.into(), two);
    let refused = runtime
        .node_worker_place(&conductor, Some(DEVICE), "mission-1:fix")
        .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        (
            "mission_device_no_repository",
            Some("lib: give --repo, one of /Users/example/lib, /Users/example/lib-2")
        )
    );
}
