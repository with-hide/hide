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

/// The subjects of the cells telling a Conductor a node's repository is not
/// recorded (`status_cells::repo_subject`).
fn repo_cells(runtime: &crate::runtime::Runtime) -> Vec<String> {
    runtime
        .status_cells(None)
        .into_iter()
        .map(|addressed| addressed.cell.subject)
        .filter(|subject| subject.starts_with("repo:"))
        .collect()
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
    let background = runtime
        .github_background_request(None, std::time::Instant::now())
        .expect("both repositories are read even with no window");
    let requested: std::collections::BTreeSet<_> = background
        .projects
        .iter()
        .map(|project| project.root.to_string_lossy().into_owned())
        .collect();
    assert_eq!(requested, [be.clone(), fe.clone()].into());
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
    let both = |api: PullRequestBadge| {
        let mut read = read_of(&be, vec![pull(12, head, api, None)]);
        let mut fe_read = read_of(&fe, vec![pull(12, head, PullRequestBadge::Open, None)]);
        fe_read.projects[0].pull_requests[0].url = "https://github.com/acme/fe-a/pull/12".into();
        read.projects.extend(fe_read.projects);
        read
    };
    // First read both open, then be-a's #12 merged.
    runtime.note_mission_pulls(crate::node::TEST_NODE, &both(PullRequestBadge::Open));
    let read = both(PullRequestBadge::Merged);
    let woken = runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.github = read;
    // The merge of be-a's #12 wakes for api alone: login's #12 is open.
    assert!(
        woken.iter().any(|key| key.contains(":merged:api:12:")),
        "{woken:?}"
    );
    assert!(
        woken.iter().all(|key| !key.contains(":merged:login:")),
        "{woken:?}"
    );
    let view = runtime.mission_view_of("mission-1").unwrap();
    // The merge turn each node holds, as the view the screens read makes it
    // (review O3): login's open #12 by its repository, api's none.
    let merge = |key: &str| {
        let node = view.nodes.iter().find(|node| node.key == key).unwrap();
        node.merge
            .as_ref()
            .map(|merge| (merge.prs.clone(), merge.pulls.clone()))
    };
    assert_eq!(
        merge("login"),
        Some((
            vec![12],
            vec![crate::mission_repos::RepoPr {
                repo: "fe-a".into(),
                number: 12
            }]
        ))
    );
    assert_eq!(merge("api"), Some((Vec::new(), Vec::new())));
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

fn full_mission(
    runtime: &mut crate::runtime::Runtime,
    has_pull: bool,
) -> crate::delivery::ledger::Ledger {
    let (ledger, _) = upgraded(runtime, &[("deploy", "agent-2", "/work/Web App", 17)]);
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.conductor.agent_id = Some("agent-1".into());
    if !has_pull {
        mission.nodes[0].prs.clear();
    }
    // The home and fifteen repositories already named by working nodes.
    for i in 1..16 {
        let key = format!("lib-{i}");
        let root = format!("/work/{key}");
        mission
            .blueprint
            .repos
            .push(crate::mission_repos::RepoPlan {
                key: key.clone(),
                path: root.clone(),
                root,
                destination: None,
                check: None,
            });
        let mut plan = mission.blueprint.nodes[0].clone();
        plan.key = key.clone();
        plan.repos = vec![key.clone()];
        mission.blueprint.nodes.push(plan);
        let mut state = mission.nodes[0].clone();
        state.key = key;
        state.agent_id = None;
        state.prs = vec![i];
        state.criteria[0].evidence = Some(format!("deployed {i}"));
        mission.nodes.push(state);
    }
    ledger
}

#[test]
fn a_refused_plan_keeps_the_work_in_the_missions_existing_repositories() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    full_mission(&mut runtime, true);
    let mut nodes = vec![
        json!({"key":"deploy","title":"deploy","kind":"general","preset":"deploy",
        "criteria":["it is deployed"],"gate":null}),
    ];
    for i in 1..=16 {
        let key = format!("lib-{i}");
        nodes.push(
            json!({"key":key,"title":key,"kind":"general","preset":"deploy","repos":[key],
            "criteria":["it is deployed"],"gate":null}),
        );
    }
    let error = command(
        &mut runtime,
        "sender",
        json!({"op":"plan","plan":{"nodes":nodes}}),
    )
    .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&error),
        ("mission_repos_too_many", Some("the mission: at most 16"))
    );
    let saved = runtime.missions.book.get("mission-1").unwrap();
    assert!(saved.node("lib-16").is_none());
    let kept = saved.node("lib-1").unwrap();
    assert_eq!(kept.plan.repos, ["lib-1"]);
    assert_eq!(kept.prs, [1]);
    assert_eq!(kept.criteria[0].evidence.as_deref(), Some("deployed 1"));
}

#[test]
fn a_late_worker_repository_refusal_alone_rings_an_idle_conductor_once() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let ledger = full_mission(&mut runtime, false);
    runtime.forget_status_seen();
    assert!(runtime.status_seen_of("agent-1").is_empty());
    assert!(runtime.status_rings_due().is_empty());
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .wakes
            .is_empty()
    );
    let due = runtime.status_rings_due();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].recipient, "agent-1");
    assert_eq!(due[0].subjects, ["repo:mission-1:deploy"]);
    assert!(due[0].line.contains("16"));
    runtime.status_rung(&due[0]);
    assert!(runtime.status_rings_due().is_empty());
}

#[test]
fn a_late_worker_repository_notice_follows_each_change_of_reason_in_a_pane() {
    changing_reason(false);
}

#[test]
fn a_late_worker_repository_notice_follows_each_change_of_reason_in_a_thread() {
    changing_reason(true);
}

fn registered_thread(
    runtime: &mut crate::runtime::Runtime,
    ledger: &mut crate::delivery::ledger::Ledger,
) -> u64 {
    runtime.open_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_mission(thread, "mission-1");
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.conductor.actor = crate::delivery::Actor::desk_thread(thread, crate::node::TEST_NODE);
    ledger.agents[0].actor = mission.conductor.actor.clone();
    thread
}

fn changing_reason(in_thread: bool) {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let mut ledger = full_mission(&mut runtime, true);
    let thread = in_thread.then(|| registered_thread(&mut runtime, &mut ledger));
    let take = |runtime: &mut crate::runtime::Runtime| {
        let subject = "repo:mission-1:deploy";
        if let Some(thread) = thread {
            let (recipient, _, cell) = runtime
                .thread_cells(runtime.delivery_ledger.as_deref().ok())
                .remove(&thread)?
                .into_iter()
                .find(|(_, _, cell)| cell.subject == subject)?;
            runtime.cells_taken(&recipient, std::slice::from_ref(&cell));
            Some(cell.line)
        } else {
            runtime
                .take_conductor_cells("mission-1")
                .into_iter()
                .find(|cell| cell.subject == subject)
                .map(|cell| cell.line)
        }
    };
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    let catalog = runtime.worktree_catalog.clone();
    for (listed, reason) in [
        (true, "limit of 16"),
        (false, "Git repository"),
        (true, "limit of 16"),
    ] {
        let next = if listed {
            catalog.clone()
        } else {
            Default::default()
        };
        runtime.ingest_worktrees(next, 0);
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
        let moved = runtime.tick_desk_mission_inputs();
        let line = take(&mut runtime);
        assert!(
            line.as_deref().is_some_and(|text| text.contains(reason)),
            "expected {reason}, got {line:?}"
        );
        if in_thread {
            assert!(moved, "the new reason must reach the thread scheduler");
        }
        assert!(take(&mut runtime).is_none());
        assert!(runtime.status_rings_due().is_empty());
        assert!(take(&mut runtime).is_none());
    }
}

#[test]
fn a_late_worker_repository_reason_seen_before_restart_returns_after_a_ledger_outage() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let mut ledger = full_mission(&mut runtime, true);
    runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
    let take = |runtime: &mut crate::runtime::Runtime| {
        runtime
            .take_conductor_cells("mission-1")
            .into_iter()
            .find(|cell| cell.subject == "repo:mission-1:deploy")
            .map(|cell| cell.line)
    };
    assert!(take(&mut runtime).unwrap().contains("limit of 16"));
    ledger
        .status_seen
        .insert("agent-1".into(), runtime.status_seen_of("agent-1"));
    runtime.forget_status_seen();
    runtime.delivery_ledger = Err("ledger_unavailable".into());
    assert!(take(&mut runtime).unwrap().contains("ledger"));
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    assert!(take(&mut runtime).unwrap().contains("limit of 16"));
    assert!(take(&mut runtime).is_none());
}

/// A thread confirms its input only when its turn succeeds. The ledger
/// can reopen between handing the notice over and that confirmation.
#[test]
fn a_late_worker_repository_notice_survives_ledger_recovery_during_a_thread_turn() {
    for read_marks_loaded in [false, true] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        let mut ledger = full_mission(&mut runtime, true);
        let thread = registered_thread(&mut runtime, &mut ledger);
        let pending = |runtime: &crate::runtime::Runtime| {
            runtime
                .thread_cells(runtime.delivery_ledger.as_deref().ok())
                .remove(&thread)?
                .into_iter()
                .find(|(_, _, cell)| cell.subject == "repo:mission-1:deploy")
        };
        runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
        let (recipient, _, full) = pending(&runtime).unwrap();
        assert_eq!(recipient, "agent-1");
        assert!(full.line.contains("limit of 16"));
        runtime.cells_taken(&recipient, &[full]);
        ledger
            .status_seen
            .insert(recipient.clone(), runtime.status_seen_of(&recipient));
        runtime.forget_status_seen();
        runtime.invalidate_delivery();
        let (to, _, outage) = pending(&runtime).unwrap();
        assert_eq!(to, recipient);
        assert!(outage.line.contains("ledger"));

        runtime.delivery_ledger = Ok(Arc::new(ledger));
        if read_marks_loaded {
            assert!(!runtime.status_seen_of(&recipient).is_empty());
        }
        assert!(
            pending(&runtime).is_none(),
            "the outage turn has not finished"
        );
        runtime.cells_taken(&to, &[outage]);
        let (to, _, recovered) = pending(&runtime).expect("the next turn gets the limit again");
        assert_eq!(to, recipient);
        assert!(recovered.line.contains("limit of 16"));
        runtime.cells_taken(&to, &[recovered]);
        assert!(pending(&runtime).is_none());
    }
}

#[test]
fn a_late_worker_repository_refusal_reaches_the_conductor_even_before_a_pull_request() {
    for has_pull in [true, false] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        let ledger = full_mission(&mut runtime, has_pull);
        runtime.forget_status_seen();
        runtime.delivery_ledger = Err("ledger_unavailable".into());
        let notice = |runtime: &mut crate::runtime::Runtime| {
            runtime
                .take_conductor_cells("mission-1")
                .into_iter()
                .find(|cell| cell.subject == "repo:mission-1:deploy")
                .map(|cell| cell.line)
        };
        let first = notice(&mut runtime);
        assert_eq!(first.is_some(), has_pull);
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
        let (shown, _) =
            command(&mut runtime, "sender", json!({"op":"show","node":"deploy"})).unwrap();
        let given = notice(&mut runtime);
        for line in [shown["unread_reason"].as_str(), given.as_deref()] {
            let line = line.expect("the late refusal must reach both show and the Conductor");
            assert!(
                line.contains("limit") && line.contains("16") && !line.contains("ledger"),
                "{line}"
            );
        }
        assert!(notice(&mut runtime).is_none());
        let mission = runtime.missions.book.get("mission-1").unwrap();
        assert!(mission.node("deploy").unwrap().plan.repos.is_empty());
        let kept = mission.node("lib-1").unwrap();
        assert_eq!(kept.plan.repos, ["lib-1"]);
        assert_eq!(kept.prs, [1]);
        assert_eq!(kept.criteria[0].evidence.as_deref(), Some("deployed 1"));
    }
}

#[test]
fn a_late_worker_repository_missing_from_the_catalog_is_explained_after_the_ledger_reads() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (ledger, _) = upgraded(&mut runtime, &[("deploy", "agent-2", "/work/Web App", 17)]);
    runtime.worktree_catalog.projects.clear();
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let (shown, _) = command(&mut runtime, "sender", json!({"op":"show","node":"deploy"})).unwrap();
    let given = runtime.take_conductor_cells("mission-1");
    let notice = given
        .iter()
        .find(|cell| cell.subject == "repo:mission-1:deploy")
        .unwrap();
    for line in [
        shown["unread_reason"].as_str().unwrap(),
        notice.line.as_str(),
    ] {
        assert!(
            line.contains("Git repository")
                && line.contains("\"repos\"")
                && !line.contains("ledger"),
            "{line}"
        );
    }
}

/// An old state folder has no repository table. Neither an unread ledger
/// nor the later binding may discard its per-head CI history or check.
#[test]
fn an_upgrade_keeps_the_pull_requests_ci_and_the_checked_commit_in_its_repository() {
    use crate::mission_criteria::{Criterion, CriterionKind, CriterionState};
    use crate::missions::{CiResult, PrSeen};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (ledger, _) = upgraded(&mut runtime, &[("deploy", "agent-2", "/work/Web App", 17)]);
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    let head = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    let seen = PrSeen {
        number: 17,
        head: Some(head.into()),
        ci_told: vec![CiResult::Failed, CiResult::Passed],
        ..Default::default()
    };
    let mut check = Criterion::new("check", CriterionKind::Check);
    check.state = CriterionState::Pass;
    check.commit = Some(head.into());
    check.evidence = Some("deployment smoke test passed".into());
    let checkout = "/work/Web App.worktrees/agent-2";
    mission.nodes[0].pr_seen.push(seen.clone());
    mission.nodes[0].criteria.push(check.clone());
    mission.nodes[0].folder = Some(checkout.into());
    let state = tempfile::tempdir().unwrap();
    let store = crate::mission_store::MissionStore::new(state.path());
    std::fs::create_dir_all(store.dir()).unwrap();
    let file = hide_kit::layout::mission_file(store.dir(), "mission-1");
    assert_eq!(crate::missions::schema_of(mission), 5);
    std::fs::write(&file, crate::missions::encode_mission(mission).unwrap()).unwrap();
    *mission = crate::mission_store::read_mission(store.dir(), "mission-1")
        .unwrap()
        .unwrap();
    for ledger in [Err("ledger_unavailable".into()), Ok(Arc::new(ledger))] {
        let bound = ledger.is_ok();
        runtime.delivery_ledger = ledger;
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
        let mission = runtime.missions.book.get("mission-1").unwrap();
        std::fs::write(&file, crate::missions::encode_mission(mission).unwrap()).unwrap();
        let saved = crate::mission_store::read_mission(store.dir(), "mission-1")
            .unwrap()
            .unwrap();
        let deploy = saved.node("deploy").unwrap();
        if bound {
            assert_eq!(deploy.plan.repos, ["web-app"]);
            assert_eq!(
                saved.blueprint.repo("web-app").unwrap().root,
                "/work/Web App"
            );
        } else {
            assert!(deploy.plan.repos.is_empty());
        }
        assert_eq!(deploy.prs, [17]);
        assert_eq!(deploy.seen(17), Some(&seen));
        assert_eq!(deploy.folder.as_deref(), Some(checkout));
        assert_eq!(
            deploy.criteria.iter().find(|line| line.key == "check"),
            Some(&check)
        );
    }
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
    assert_eq!(repo_cells(&runtime), ["repo:mission-1:deploy"]);
    // The ledger reading again binds the worker's repository by a key made
    // from its folder's name, with no new pull request read (review S8),
    // the pull request and the evidence the node had kept.
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(mission.blueprint.nodes[0].repos, ["web-app"]);
    assert_eq!(mission.nodes[0].prs, [17]);
    assert!(repo_cells(&runtime).is_empty(), "bound: the cell goes");
    // It reads the pull request there.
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
    // It finishes there as it would have: its line met, its pull request
    // merged in its own repository (review O4).
    command(
        &mut runtime,
        "recipient",
        json!({"op": "record", "node": "deploy", "line": "c1", "pass": true, "evidence": "deployed"}),
    )
    .unwrap();
    let head = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    let mut merged = github(vec![pull(17, head, PullRequestBadge::Merged, None)], false);
    merged.projects[0].root_path = "/work/Web App".into();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    runtime.github = merged;
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(
        runtime.missions.book.get("mission-1").unwrap().nodes[0].status,
        NodeStatus::Done
    );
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
        // Each finishes there: its line met, its pull request merged.
        command(
            &mut runtime,
            "recipient",
            json!({"op": "record", "node": "deploy", "line": "c1", "pass": true, "evidence": "deployed"}),
        )
        .unwrap();
        let mut merged = github(
            vec![pull(
                17,
                "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678",
                PullRequestBadge::Merged,
                None,
            )],
            false,
        );
        merged.projects[0].root_path = root.into();
        runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
        runtime.github = merged;
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
        assert_eq!(
            runtime.missions.book.get("mission-1").unwrap().nodes[0].status,
            NodeStatus::Done,
            "{root}"
        );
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
fn a_shelved_mission_is_listed_shown_and_reopened_from_a_repository_outside_home() {
    use crate::mission_store::{MissionStore, Restored};
    use crate::runtime::delivery::tests::authority;
    let state = tempfile::tempdir().unwrap();
    let store = MissionStore::new(state.path());
    std::fs::create_dir_all(store.dir()).unwrap();
    let file = hide_kit::layout::mission_file(store.dir(), "mission-1");
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.install_mission_store(store, Restored::Fresh);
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
        mission.checkout_path.clone_from(&mission.project);
        mission.status = crate::missions::MissionStatus::Done;
    }
    missions[0].blueprint.repos = vec![crate::mission_repos::RepoPlan {
        key: "fixture".into(),
        path: PROJECT.into(),
        root: PROJECT.into(),
        destination: None,
        check: None,
    }];
    std::fs::write(file, crate::missions::encode_mission(&missions[0]).unwrap()).unwrap();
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
    drop(runtime);
    let execute = |op: &str| {
        let cmd = serde_json::from_value(json!({"op":op, "mission":"mission-1"})).unwrap();
        let read = fixture.runtime.lock().unwrap().shelved_files(&cmd).unwrap();
        let visiting = read.read().unwrap();
        fixture
            .runtime
            .lock()
            .unwrap()
            .mission_command_with(
                crate::node::TEST_NODE,
                "sender",
                &authority(&fixture.conductor).context,
                cmd,
                Some(Ok(visiting)),
            )
            .unwrap()
            .0
    };
    let shown = execute("show");
    assert_eq!(shown["mission"]["project"], "/work/mission-1");
    assert_eq!(shown["mission"]["status"], "done");
    assert!(
        fixture
            .runtime
            .lock()
            .unwrap()
            .missions
            .book
            .get("mission-1")
            .is_none()
    );
    let reopened = execute("reopen");
    assert_eq!(reopened["mission"]["status"], "running");
    let runtime = fixture.runtime.lock().unwrap();
    let book = &runtime.missions.book;
    assert!(book.shelf("mission-1").is_none());
    assert_eq!(
        book.get("mission-1")
            .unwrap()
            .blueprint
            .repo("fixture")
            .unwrap()
            .root,
        PROJECT
    );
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
    // The mission's home is a plain folder (review S5).
    runtime.worktree_catalog.projects.clear();
    runtime.catalog_paths = path_read(PROJECT, Some(hide_project::ProjectKind::Folder));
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
             "criteria": ["it works"], "checks": [{"as": "review", "by": [{"agent": "codex", "model": "gpt-6-astra"}]}]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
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
    // Listing no clone of it at all, a spawn naming a folder no project
    // there holds is still admitted, its folder's remotes read there before
    // anything is made (review S5).
    let zero = runtime
        .mission_spawn_admission_in(
            &conductor,
            Some(DEVICE),
            "mission-1:fix",
            true,
            Some("/Users/example/lib-unlisted"),
        )
        .unwrap()
        .unwrap();
    assert_eq!(zero.repository.as_deref(), Some("R_3"), "{zero:?}");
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
    // A folder named for it there must be that clone: another repository's
    // project, or a folder Hide reads nothing of there, is refused with the
    // clones to choose from (review S5).
    let mut both = repository_read(CLONE, Some("R_3"));
    both.projects
        .extend(repository_read(DEVICE_ROOT, Some("R_1")).projects);
    runtime.device_github.insert(DEVICE.into(), both);
    let named = |runtime: &crate::runtime::Runtime, place: &str| {
        runtime
            .mission_spawn_admission_in(
                &conductor,
                Some(DEVICE),
                "mission-1:fix",
                true,
                Some(place),
            )
            .map(|admission| admission.map(|admission| admission.mission))
    };
    assert_eq!(named(&runtime, CLONE).unwrap(), mission);
    // A clone of another repository there is refused at once.
    let refused = named(&runtime, DEVICE_ROOT).unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        (
            "mission_machine_no_repository",
            Some(
                format!(
                    "lib: {DEVICE_ROOT} is a clone of another repository; give --repo one of {CLONE}"
                )
                .as_str()
            )
        )
    );
    // A folder no project read there holds is admitted with the node's
    // repository by name, which the spawn checks against that folder's
    // remotes there before anything is made (`holds_repository`).
    let unlisted = runtime
        .mission_spawn_admission_in(
            &conductor,
            Some(DEVICE),
            "mission-1:fix",
            true,
            Some("/Users/example/nowhere"),
        )
        .unwrap()
        .unwrap();
    assert!(unlisted.repository.is_some(), "{unlisted:?}");
    // A checker bound from that device is judged by its registration's
    // folder: one in the node's clone is bound, one Hide reads nothing of
    // there is refused (review S5).
    let checker = |runtime: &mut crate::runtime::Runtime, id: &str, project: &str| {
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        let mut record = ledger.agents[2].clone();
        record.id = id.into();
        record.machine = DEVICE.into();
        record.project = Some(project.into());
        ledger.agents.push(record);
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        command(
            runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": {"reviewer": id}}),
        )
    };
    let refused = checker(&mut runtime, "agent-7", "/Users/example/nowhere").unwrap_err();
    assert!(
        refused.contains("is no project Hide reads there"),
        "{refused}"
    );
    checker(&mut runtime, "agent-8", CLONE).unwrap();
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(CLONE, Some("R_3")));
    // On the mission's machine the spawn's folder is matched to the node's
    // repository (`project`, which the spawn compares by Git directory).
    let local = runtime
        .mission_spawn_admission_in(&conductor, None, "mission-1:fix", true, Some(&lib))
        .unwrap()
        .unwrap();
    assert_eq!(local.project.as_deref(), Some(lib.as_str()));
    // With no destination recorded for it, a node's worker's folder is still
    // judged against the node's repository (review S5).
    let kept = runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .blueprint
        .repos[0]
        .destination
        .take();
    let undestined = runtime
        .mission_spawn_admission_in(&conductor, None, "mission-1:fix", true, Some(&lib))
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            undestined.project.as_deref(),
            undestined.destination.as_deref()
        ),
        (Some(lib.as_str()), None)
    );
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .blueprint
        .repos[0]
        .destination = kept;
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
    // A fresh worker is the node's worker everywhere: admitted on the
    // node's rules, and refused while the node is held (review S6).
    // With two clones there, a spawn or a checker that names no folder is
    // asked which (review S5); one that names a clone is admitted.
    let mut two = repository_read(CLONE, Some("R_3"));
    two.projects
        .extend(repository_read("/Users/example/lib-2", Some("R_3")).projects);
    runtime.device_github.insert(DEVICE.into(), two);
    let refused = admit(&runtime, "mission-1:fix:2").unwrap_err();
    assert!(refused.contains("which clone is not named"), "{refused}");
    assert_eq!(
        runtime
            .mission_spawn_admission_in(
                &conductor,
                Some(DEVICE),
                "mission-1:fix:2",
                true,
                Some(CLONE)
            )
            .map(|admission| admission.map(|admission| admission.mission))
            .unwrap(),
        mission
    );
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].hold =
        Some(crate::missions::NodeHold {
            why: "wait".into(),
            until_unix_ms: u64::MAX,
        });
    for intent in ["mission-1:fix", "mission-1:fix:2"] {
        let refused = runtime.mission_intent_refusal("mission-1", intent).unwrap();
        assert!(
            refused.starts_with("mission_node_held"),
            "{intent}: {refused}"
        );
    }
    // Two clones of it there: which one is asked, never guessed.
    let refused = runtime
        .node_worker_place(&conductor, Some(DEVICE), "mission-1:fix")
        .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        (
            "mission_machine_no_repository",
            Some("lib: give --repo, one of /Users/example/lib, /Users/example/lib-2")
        )
    );
}

/// A plan that names a repository by one of its linked worktrees takes the
/// repository by its main worktree and its destination from the branch that
/// main worktree has out, not the linked worktree's topic branch (PRD
/// mission-multi-repo D-6, review S14).
#[test]
fn a_repository_named_by_a_linked_worktree_goes_to_its_main_worktrees_branch() {
    let folder = tempfile::tempdir().unwrap();
    let lib = repository(&folder.path().join("lib"));
    let linked = folder.path().join("lib-topic");
    let status = Command::new("git")
        .arg("-C")
        .arg(&lib)
        .args(["worktree", "add", "-q", "-b", "topic"])
        .arg(&linked)
        .status()
        .unwrap();
    assert!(status.success());
    let linked =
        hide_platform::path::to_wire(&hide_platform::fs::identity::canonical(&linked).unwrap())
            .unwrap();
    // Its remote names it on GitHub before Hide reads it there (review S13).
    let status = Command::new("git")
        .arg("-C")
        .arg(&lib)
        .args(["remote", "add", "origin", "https://github.com/acme/lib.git"])
        .status()
        .unwrap();
    assert!(status.success());
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.own_node = Arc::new(hide_node::Local::new(Some(folder.path().to_owned())));
    runtime.github = github(Vec::new(), false);
    runtime.worktree_catalog.projects.clear();
    runtime.catalog_paths = path_read(PROJECT, Some(hide_project::ProjectKind::Folder));
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "라이브러리"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"repos": {"lib": {"path": linked}}, "nodes": [
            {"key": "fix", "title": "Fix", "kind": "change", "delivery": "pr", "repos": ["lib"],
             "issues": ["acme/lib#12"], "criteria": ["it works"], "gate": null},
        ]}}),
    )
    .unwrap();
    let blueprint = &runtime.missions.book.get("mission-1").unwrap().blueprint;
    let repo = &blueprint.repos[0];
    assert_eq!(
        (repo.root.as_str(), repo.destination.as_deref()),
        (lib.as_str(), Some("main"))
    );
    // `acme/lib#12` is the node's own repository's, found by the linked
    // worktree's path its plan writes, not refused as unplaced (review S13).
    assert_eq!(
        blueprint.nodes[0].issues,
        [12],
        "{:?}",
        blueprint.nodes[0].issues
    );
}

/// A plain folder's node whose worker works in the folder itself holds no
/// pull request, and `hide mission show <node>` does not call its
/// repository undecided (review S8).
#[test]
fn a_plain_folder_worker_with_no_pull_request_is_not_undecided() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (_, read) = upgraded(&mut runtime, &[("deploy", "agent-2", "/work/Web App", 17)]);
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0]
        .prs
        .clear();
    runtime.delivery_ledger = Err("ledger_unavailable".into());
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    let (shown, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "show", "node": "deploy"}),
    )
    .unwrap();
    assert!(shown.get("unread_reason").is_none(), "{shown}");
    assert!(
        repo_cells(&runtime).is_empty(),
        "a worker with no pull request is quiet"
    );
}

/// Review S4 (PRD mission-multi-repo B-9, D-8): a node on a finish line of
/// another repository's node starts and opens its pull request, but is not
/// done on its readiness nor the operator's merge turn until that node's
/// pull request is merged, before that one is opened too.
#[test]
fn a_node_after_another_repositorys_node_waits_for_its_merge_before_its_own_turn() {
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
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"scope": "merge",
            "repos": {"be-a": {"path": be}, "fe-a": {"path": fe}},
            "nodes": [
                {"key": "api", "title": "API", "kind": "change", "delivery": "pr", "repos": ["be-a"],
                 "criteria": ["the contract test passes"], "gate": null},
                {"key": "login", "title": "Login", "kind": "change", "delivery": "pr", "repos": ["fe-a"],
                 "depends_on": ["api:c1"], "operator_merge": "release", "criteria": ["it logs in"],
                 "gate": null},
            ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    for (node, agent, pane) in [
        ("api", "agent-3", "reviewer"),
        ("login", "agent-2", "recipient"),
    ] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": "working", "agent_id": agent}}),
        )
        .unwrap();
        command(
            &mut runtime,
            pane,
            json!({"op": "record", "node": node, "line": "c1", "pass": true, "evidence": "it ran"}),
        )
        .unwrap();
    }
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "login", "patch": {"pr": 12, "pr_place": {"repo": "fe-a"}}}),
    )
    .unwrap();
    let head = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    let read = |api: Option<PullRequestBadge>| {
        let mut read = read_of(&fe, vec![pull(12, head, PullRequestBadge::Open, None)]);
        if let Some(badge) = api {
            read.projects
                .extend(read_of(&be, vec![pull(12, head, badge, None)]).projects);
        }
        read
    };
    let login = |runtime: &crate::runtime::Runtime| {
        let view = runtime.mission_view_of("mission-1").unwrap();
        let node = view
            .nodes
            .into_iter()
            .find(|node| node.key == "login")
            .unwrap();
        (node.status, node.merge.map(|merge| merge.state))
    };
    use crate::runtime::mission_landing::MergeStep;
    // api has no pull request yet, then an open one: login is ready but waits.
    for (api, pr) in [(None, false), (Some(PullRequestBadge::Open), true)] {
        if pr {
            command(
                &mut runtime,
                "sender",
                json!({"op": "node", "node": "api", "patch": {"pr": 12, "pr_place": {"repo": "be-a"}}}),
            )
            .unwrap();
        }
        let read = read(api);
        runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
        runtime.github = read;
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
        assert_eq!(
            login(&runtime),
            (NodeStatus::Working, Some(MergeStep::Ahead)),
            "{api:?}"
        );
    }
    // api's is merged: login is done and the operator's turn.
    let read = read(Some(PullRequestBadge::Merged));
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.github = read;
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(login(&runtime), (NodeStatus::Done, Some(MergeStep::Due)));
}

/// Review S9 (PRD mission-multi-repo D-16): the Conductor's check of a node
/// no worker took is recorded in the node's own repository, not the
/// Conductor's folder, and is held against that repository's head, which
/// moves with its own commits.
#[test]
fn a_conductors_check_of_another_repositorys_node_is_held_against_that_repository() {
    let folder = tempfile::tempdir().unwrap();
    let fe_dir = folder.path().join("fe-a");
    let fe = repository(&fe_dir);
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.own_node = Arc::new(hide_node::Local::new(Some(folder.path().to_owned())));
    runtime.worktree_catalog.projects.clear();
    runtime.catalog_paths = path_read(PROJECT, Some(hide_project::ProjectKind::Folder));
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "로그인"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"check": "true", "repos": {"fe-a": {"path": fe}},
            "nodes": [
                {"key": "login", "title": "Login", "kind": "change", "delivery": "pr", "repos": ["fe-a"],
                 "criteria": ["it logs in"], "gate": null},
            ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let sha = String::from_utf8(
        Command::new("git")
            .arg("-C")
            .arg(&fe_dir)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_owned();
    command(
        &mut runtime,
        "sender",
        json!({"op": "record", "node": "login", "line": "check", "pass": true, "evidence": "true",
            "commit": sha}),
    )
    .unwrap();
    let mission = runtime.missions.book.get("mission-1").unwrap().clone();
    let node = &mission.nodes[0];
    assert_eq!(
        node.check_folder(&mission.device_id)
            .map(|(_, folder)| folder.to_owned()),
        Some(fe.clone())
    );
    let head = |runtime: &crate::runtime::Runtime| {
        let mission = runtime.missions.book.get("mission-1").unwrap();
        runtime.node_head(mission, &mission.nodes[0], None)
    };
    let read = |runtime: &mut crate::runtime::Runtime| {
        let node = runtime.own_node.clone();
        runtime.catalog_paths =
            Arc::new(crate::workspace::PathIndex::ask(node.as_ref(), [fe.clone()].into()).unwrap());
    };
    read(&mut runtime);
    let first = head(&runtime).expect("fe-a's head is read by its path");
    let status = Command::new("git")
        .arg("-C")
        .arg(&fe_dir)
        .args([
            "-c",
            "user.name=Hide",
            "-c",
            "user.email=hide@example.invalid",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "next",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    read(&mut runtime);
    let next = head(&runtime).unwrap();
    assert_ne!(first, next, "the check is held against fe-a's own head");
}

/// Review S13 (PRD mission-multi-repo D-10): a node's issues are placed on
/// the host of the repository it works in by the plan that names it; the
/// home's issue named by its address stays the home's for a node of another
/// repository, never that repository's `#12`.
#[test]
fn a_nodes_issue_is_placed_by_its_own_repository_never_the_homes() {
    let folder = tempfile::tempdir().unwrap();
    let fe = repository(&folder.path().join("fe-a"));
    // Its remote names it on GitHub before Hide reads it there.
    let status = Command::new("git")
        .arg("-C")
        .arg(folder.path().join("fe-a"))
        .args([
            "remote",
            "add",
            "origin",
            "https://github.com/acme/fe-a.git",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.own_node = Arc::new(hide_node::Local::new(Some(folder.path().to_owned())));
    runtime.github = github(Vec::new(), false);
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "로그인"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"repos": {"fe-a": {"path": fe}}, "nodes": [
            {"key": "login", "title": "Login", "kind": "change", "delivery": "pr", "repos": ["fe-a"],
             "issues": ["acme/fe-a#12", "https://github.com/acme/project/issues/12"], "criteria": ["it logs in"],
             "gate": null},
        ]}}),
    )
    .unwrap();
    let node = &runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .blueprint
        .nodes[0];
    // `acme/fe-a#12` is the node's own repository's on this first plan;
    // the home's issue stays the home's.
    assert_eq!(node.issues, [12], "{:?}", node.issues);
    assert_eq!(node.other_issues.len(), 1, "{:?}", node.other_issues);
}

/// Review S8 (PRD mission-multi-repo D-19): while the ledger does not read,
/// the step `hide mission show` gives works: a replan names the node's
/// repository, and the node keeps its pull request and its worker.
#[test]
fn a_replan_names_an_undecided_nodes_repository_while_the_ledger_does_not_read() {
    let folder = tempfile::tempdir().unwrap();
    let web = repository(&folder.path().join("web"));
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.own_node = Arc::new(hide_node::Local::new(Some(folder.path().to_owned())));
    let _ = upgraded(&mut runtime, &[("deploy", "agent-2", &web, 17)]);
    runtime.delivery_ledger = Err("ledger_unavailable".into());
    // Its Conductor is told how to name it while the ledger does not read.
    assert_eq!(repo_cells(&runtime), ["repo:mission-1:deploy"]);
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"repos": {"web": {"path": web}}, "nodes": [
            {"key": "deploy", "title": "deploy", "kind": "general", "preset": "deploy",
             "repos": ["web"], "criteria": ["it is deployed"], "gate": null},
        ]}}),
    )
    .unwrap();
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(mission.blueprint.nodes[0].repos, ["web"]);
    assert_eq!(mission.blueprint.repos[0].root, web);
    assert_eq!(
        (
            mission.nodes[0].prs.as_slice(),
            mission.nodes[0].agent_id.as_deref()
        ),
        (&[17][..], Some("agent-2"))
    );
    assert!(repo_cells(&runtime).is_empty(), "named: the cell goes");
}

/// Review S5 (PRD mission-multi-repo D-13): a device folder no project there
/// holds is judged by the id its code host gives the repository its
/// `origin` names, read there by that name as the device's projects are.
/// While that read has not answered, a checker bound there is told to try
/// again (`mission_projects_loading`), never called another repository;
/// once read with the node's repository's id the spawn and the bind take
/// it; one read with another id (a fork whose origin is its own), or whose
/// read failed, is refused with why, and one whose read is pending again is
/// not.
#[test]
fn a_device_folder_is_judged_by_its_repositorys_id_once_its_device_read_it() {
    use super::missions::{DEVICE, device_status, repository_read};
    use crate::runtime::missions::FolderRead;
    const FOLDER: &str = "/Users/example/lib";
    const FORK: &str = "/Users/example/lib-fork";
    let folder = tempfile::tempdir().unwrap();
    let lib = repository(&folder.path().join("lib"));
    let fixture = conducting();
    let conductor = fixture.conductor.clone();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.own_node = Arc::new(hide_node::Local::new(Some(folder.path().to_owned())));
    runtime.worktree_catalog.projects.clear();
    runtime.catalog_paths = path_read(PROJECT, Some(hide_project::ProjectKind::Folder));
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
             "criteria": ["it works"], "checks": [{"as": "review", "by": [{"agent": "codex", "model": "gpt-6-astra"}]}]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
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
    runtime
        .device_github
        .insert(DEVICE.into(), GithubSnapshot::default());
    let spawn = |runtime: &crate::runtime::Runtime, place: &str| {
        runtime
            .mission_spawn_admission_in(
                &conductor,
                Some(DEVICE),
                "mission-1:fix",
                true,
                Some(place),
            )
            .map(|admission| admission.map(|admission| (admission.mission, admission.repository)))
    };
    let bind = |runtime: &mut crate::runtime::Runtime, id: &str, project: &str, worker: bool| {
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        let mut record = ledger.agents[if worker { 1 } else { 2 }].clone();
        record.id = id.into();
        record.machine = DEVICE.into();
        record.project = Some(project.into());
        ledger.agents.push(record);
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        let patch = if worker {
            json!({"agent_id": id})
        } else {
            json!({"reviewer": id})
        };
        command(
            runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": patch}),
        )
    };
    let checker = |runtime: &mut crate::runtime::Runtime, id: &str, project: &str| {
        bind(runtime, id, project, false)
    };
    // A listed Git folder with neither a named link nor a usable origin
    // will never produce a host answer. A named link makes a read possible.
    const NO_ORIGIN: &str = "/Users/example/no-origin";
    runtime
        .device_worktrees
        .get_mut(DEVICE)
        .unwrap()
        .projects
        .insert(
            NO_ORIGIN.into(),
            crate::model::ProjectWorktreesSnapshot {
                root_path: NO_ORIGIN.into(),
                ..Default::default()
            },
        );
    let refused = spawn(&runtime, NO_ORIGIN).unwrap_err();
    let (code, why) = crate::coordination::split_refusal(&refused);
    assert_eq!(code, "mission_machine_no_repository");
    assert!(
        why.is_some_and(|why| why.contains(NO_ORIGIN) && why.contains("origin")),
        "{refused}"
    );
    let mut settings = crate::project_settings::ProjectSettings::new(DEVICE, NO_ORIGIN);
    settings.repository = Some(crate::project_settings::RepositoryConnection::Repository {
        repository: "acme/lib".into(),
    });
    runtime
        .snapshot
        .ui_state
        .project_settings
        .insert(crate::project_settings::key(DEVICE, NO_ORIGIN), settings);
    assert_eq!(
        spawn(&runtime, NO_ORIGIN).unwrap_err(),
        "mission_projects_loading"
    );
    assert!(
        runtime
            .device_github_request(DEVICE, std::time::Instant::now())
            .projects
            .iter()
            .any(|project| project.root == Path::new(NO_ORIGIN))
    );
    // The spawn into a folder the device lists no project of is admitted
    // with the node's repository's id, which it compares with what the
    // device reads there before anything is made.
    assert_eq!(
        spawn(&runtime, FOLDER).unwrap(),
        Some(("mission-1".to_owned(), Some("R_3".to_owned())))
    );
    assert_eq!(
        runtime.mission_folder_read(DEVICE, FOLDER),
        FolderRead::Unread
    );
    // It asks that read: the device's next read of its projects reads the
    // folder by its origin's name.
    runtime.read_spawn_folder(
        DEVICE,
        FOLDER,
        Some("https://github.com/acme/lib.git".into()),
    );
    assert!(runtime.mission_folder_asked(DEVICE, FOLDER));
    let request = runtime.device_github_request(DEVICE, std::time::Instant::now());
    assert!(
        request
            .projects
            .iter()
            .any(|project| project.root == Path::new(FOLDER)),
        "{request:?}"
    );
    // A checker bound there meanwhile is told to try again; one in a folder
    // no spawn asked a read of is refused.
    assert_eq!(
        checker(&mut runtime, "agent-7", FOLDER).unwrap_err(),
        "mission_projects_loading"
    );
    let refused = checker(&mut runtime, "agent-9", "/Users/example/nowhere").unwrap_err();
    assert!(
        refused.contains("is no project Hide reads there"),
        "{refused}"
    );
    // The device can publish the new origin before the host answers.
    // Neither the old node nor the new one can use the old id meanwhile.
    const LISTED: &str = "/Users/example/listed";
    list_origin(&mut runtime, LISTED, "acme/project");
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(LISTED, Some("R_3")));
    assert!(spawn(&runtime, LISTED).is_ok());
    list_origin(&mut runtime, LISTED, "fork/project");
    assert_eq!(
        checker(&mut runtime, "agent-10", LISTED).unwrap_err(),
        "mission_projects_loading"
    );
    assert_eq!(
        spawn(&runtime, LISTED).unwrap_err(),
        "mission_projects_loading"
    );
    let set_node_id = |runtime: &mut crate::runtime::Runtime, id: &str| {
        runtime.github.projects[1].repository.as_mut().unwrap().id = Some(id.into());
    };
    set_node_id(&mut runtime, "R_9");
    assert_eq!(
        spawn(&runtime, LISTED).unwrap_err(),
        "mission_projects_loading"
    );
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(LISTED, Some("R_9")));
    assert!(spawn(&runtime, LISTED).is_ok());
    set_node_id(&mut runtime, "R_3");
    for refusal in [
        spawn(&runtime, LISTED).unwrap_err(),
        checker(&mut runtime, "agent-11", LISTED).unwrap_err(),
    ] {
        assert_eq!(
            crate::coordination::split_refusal(&refusal).0,
            "mission_machine_no_repository"
        );
    }
    // An explicit link to acme/lib still takes precedence over a changed origin.
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(NO_ORIGIN, Some("R_3")));
    list_origin(&mut runtime, NO_ORIGIN, "fork/project");
    assert!(spawn(&runtime, NO_ORIGIN).is_ok());

    // Read with the node's repository's id: the bind and the spawn take it.
    let mut there = repository_read(FOLDER, Some("R_3"));
    there
        .projects
        .extend(repository_read(FORK, Some("R_9")).projects);
    runtime.device_github.insert(DEVICE.into(), there);
    assert_eq!(
        runtime.mission_folder_read(DEVICE, FOLDER),
        FolderRead::Id("R_3".into())
    );
    // Neither folder is a registered project on the device. The admission
    // and the actual bind must agree even when the two clones look alike.
    assert!(
        !runtime.device_worktrees[DEVICE]
            .projects
            .contains_key(FOLDER)
    );
    assert!(!runtime.device_worktrees[DEVICE].projects.contains_key(FORK));
    let wrong = bind(&mut runtime, "agent-12", FORK, true).unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&wrong).0,
        "mission_machine_no_repository"
    );
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .node("fix")
            .unwrap()
            .agent_id
            .is_none()
    );
    checker(&mut runtime, "agent-8", FOLDER).unwrap();
    bind(&mut runtime, "agent-13", FOLDER, true).unwrap();
    let fix = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .node("fix")
        .unwrap();
    assert_eq!(fix.agent_id.as_deref(), Some("agent-13"));
    assert!(fix.checker_agents().any(|id| id == "agent-8"));
    assert_eq!(
        spawn(&runtime, FOLDER).unwrap().map(|(mission, _)| mission),
        Some("mission-1".to_owned())
    );
    // Read with another id, a fork whose origin is its own: refused at once,
    // with the clone to give instead.
    let refused = spawn(&runtime, FORK).unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        (
            "mission_machine_no_repository",
            Some(
                format!(
                    "lib: {FORK} is a clone of another repository; give --repo one of {FOLDER}"
                )
                .as_str()
            )
        )
    );
    // Its read pending again is not known to be another repository; a read
    // that failed says what to fix.
    let fork = &mut runtime.device_github.get_mut(DEVICE).unwrap().projects[1];
    fork.repository.as_mut().unwrap().id = None;
    assert_eq!(
        spawn(&runtime, FORK).unwrap_err(),
        "mission_projects_loading"
    );
    runtime.device_github.get_mut(DEVICE).unwrap().projects[1]
        .status
        .failure_category = Some(hide_node_link::gh::GithubFailureCategory::Outdated);
    assert!(matches!(
        runtime.mission_folder_read(DEVICE, FORK),
        FolderRead::Failed(_)
    ));
    let refused = spawn(&runtime, FORK).unwrap_err();
    assert!(
        refused.starts_with("mission_machine_no_repository") && refused.contains("older than"),
        "{refused}"
    );
}

/// A successful worktree refresh on a connected device, before the next host read.
pub(super) fn list_origin(runtime: &mut crate::runtime::Runtime, root: &str, name: &str) {
    use super::missions::DEVICE;
    runtime.device_worktrees.get_mut(DEVICE).unwrap().in_flight = Some(42);
    runtime.ingest_device_worktrees(
        DEVICE,
        42,
        crate::runtime::device_catalog::WorktreesAnswer {
            answers: vec![(
                root.into(),
                Some(crate::model::ProjectWorktreesSnapshot {
                    root_path: root.into(),
                    origin_url: Some(format!("https://github.com/{name}.git")),
                    ..Default::default()
                }),
            )],
            notes: Vec::new(),
            failure: None,
        },
    );
    assert_eq!(
        runtime.device_worktrees[DEVICE].projects[root]
            .repository
            .as_deref(),
        Some(name)
    );
}

/// Review S8 (PRD mission-multi-repo D-19): a Conductor whose core started
/// while the agent ledger does not read, so nothing of what it saw is
/// loaded, is still told at its turn that a node holding a pull request has
/// no repository recorded, once; the notice goes once the ledger reads and
/// binds the worker's repository, and what the record says it saw before
/// is kept.
#[test]
fn a_conductor_is_told_of_an_undecided_repository_while_the_ledger_never_read() {
    unread_notice(false);
}

#[test]
fn inbox_gives_the_registered_conductor_its_repository_notice_when_the_ledger_never_read() {
    unread_notice(true);
}

fn unread_notice(inbox: bool) {
    use crate::delivery::Command;
    use crate::runtime::delivery::tests::authority;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (mut ledger, read) = upgraded(&mut runtime, &[("deploy", "agent-2", "/work/Web App", 17)]);
    let registration = "agent-conductor";
    let conductor = &mut runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .conductor;
    conductor.agent_id = Some(registration.into());
    conductor.actor.session = crate::engine::tokens::session_digest("current");
    ledger
        .status_seen
        .entry(registration.into())
        .or_default()
        .insert("node:mission-1:other".into(), 4);
    runtime.forget_status_seen();
    runtime.delivery_ledger = Err("ledger_unavailable".into());
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    drop(runtime);
    let take = |session: &str, reported: &str, inbox: bool| {
        let mut runtime = fixture.runtime.lock().unwrap();
        let observed = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"idle","state_change_seq":1,
            "lineage_session":crate::engine::tokens::session_digest(session)},
        ]})).unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &observed, None, None);
        let command = if inbox {
            Command::Inbox { bundle: true }
        } else {
            Command::Pull {
                point: hide_node_link::panes::PullPoint::Prompt,
                session: Some(reported.into()),
                prompt_digest: None,
                bundle: true,
            }
        };
        let prepared = runtime.prepare_delivery(
            crate::node::TEST_NODE,
            "sender",
            &authority(&fixture.conductor).context,
            None,
            command,
        )?;
        drop(runtime);
        prepared.run(std::time::Duration::from_secs(10))
    };
    // Reusing the pane must neither expose nor consume the notice.
    assert_eq!(
        take("other", "other", inbox).unwrap_err(),
        "ledger_unavailable"
    );
    if !inbox {
        // The old hook can still arrive after the pane has changed hands.
        assert_eq!(
            take("current", "other", false).unwrap_err(),
            "ledger_unavailable"
        );
    }
    let given = take("current", "current", inbox).unwrap();
    if inbox {
        assert_eq!(given["status"][0]["subject"], "repo:mission-1:deploy");
        assert!(
            given["status"][0]["line"]
                .as_str()
                .unwrap()
                .contains("\"repos\"")
        );
        assert_eq!(given["letters_error"], "ledger_unavailable");
        assert!(given.get("ack_command").is_none());
    } else {
        let context = given["context"].as_str().unwrap();
        assert!(
            context.contains("deploy") && context.contains("\"repos\""),
            "{context}"
        );
        assert_eq!(given["ids"], json!([]));
    }
    // No second handover, and no empty success pretending the mail was read.
    assert_eq!(
        take("current", "current", !inbox).unwrap_err(),
        "ledger_unavailable"
    );
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert!(repo_cells(&runtime).is_empty(), "bound: the cell goes");
    let seen = runtime.status_seen_of(registration);
    assert_eq!(seen.get("node:mission-1:other"), Some(&4), "{seen:?}");
}

/// Review S8 (PRD mission-multi-repo D-19): a Hide Bot thread conducting the
/// mission is handed the same notice as a pane's Conductor, while no
/// ledger has read, once; it goes once the ledger reads and binds the
/// worker's repository.
#[test]
fn a_thread_conductor_is_told_of_an_undecided_repository_until_it_is_bound() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (ledger, read) = upgraded(&mut runtime, &[("deploy", "agent-2", "/work/Web App", 17)]);
    runtime.open_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_mission(thread, "mission-1");
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.conductor.actor = crate::delivery::Actor::desk_thread(thread, crate::node::TEST_NODE);
    mission.conductor.agent_id = None;
    runtime.forget_status_seen();
    runtime.delivery_ledger = Err("ledger_unavailable".into());
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    let owed = |runtime: &crate::runtime::Runtime| {
        runtime
            .thread_cells(None)
            .remove(&thread)
            .unwrap_or_default()
    };
    let given = owed(&runtime);
    assert_eq!(
        given
            .iter()
            .map(|(_, mission, cell)| (mission.as_deref(), cell.subject.as_str()))
            .collect::<Vec<_>>(),
        [(Some("mission-1"), "repo:mission-1:deploy")]
    );
    // The thread's turn that took it ended: not handed again.
    let (recipient, _, cell) = given[0].clone();
    runtime.cells_taken(&recipient, &[cell]);
    assert!(owed(&runtime).is_empty());
    // The ledger reading binds the worker's repository: nothing stands.
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert!(repo_cells(&runtime).is_empty(), "bound: the cell goes");
    let ledger = runtime.delivery_ledger.clone().ok();
    assert!(
        runtime
            .thread_cells(ledger.as_deref())
            .remove(&thread)
            .unwrap_or_default()
            .iter()
            .all(|(_, _, cell)| !cell.subject.starts_with("repo:"))
    );
}
