use super::*;
use crate::issues::{IssueReference, IssueSnapshot, ProjectIssuesSnapshot};
use crate::model::{
    PrCardPart, PrLinkStep, PrWriteAction, PrWriteFailure, ReadPhase, RequestPhase, WritePhase,
};
use crate::model::{PullRequestBadge, PullRequestChecks, PullRequestSnapshot};

const DAY: u64 = 24 * 60 * 60 * 1000;

fn issue(number: u32) -> IssueSnapshot {
    IssueSnapshot {
        reference: reference(number),
        title: format!("Task {number}"),
        url: format!("https://github.com/acme/project/issues/{number}"),
        state: "OPEN".into(),
        project_status: None,
        updated_at_unix_ms: Some(1),
        created_at_unix_ms: None,
        closed_at_unix_ms: None,
        blocked_by: Vec::new(),
        sub_issues: Default::default(),
        labels: Vec::new(),
        author: None,
        assignees: Vec::new(),
    }
}

fn reference(number: u32) -> IssueReference {
    IssueReference {
        repository: "acme/project".into(),
        number,
    }
}

fn pull_request(
    number: u32,
    branch: &str,
    badge: PullRequestBadge,
    merged_at: Option<u64>,
) -> PullRequestSnapshot {
    PullRequestSnapshot {
        reference: None,
        closing_issues: Vec::new(),
        title: format!("PR {number}"),
        checks: PullRequestChecks::Failed,
        number,
        head_branch: branch.into(),
        base_branch: "main".into(),
        url: format!("https://github.com/acme/project/pull/{number}"),
        badge,
        review: None,
        is_draft: false,
        merged_at_unix_ms: merged_at,
        updated_at_unix_ms: Some(1),
        created_at_unix_ms: None,
        closed_at_unix_ms: None,
        head_oid: None,
        cross_repository: false,
        work: Default::default(),
    }
}

/// A GitHub project `/repo` whose worktree `c` is on `4-task`, and the pull
/// requests `gh` listed for it.
fn pr_runtime(pull_requests: Vec<PullRequestSnapshot>) -> Runtime {
    let mut runtime = runtime();
    let mut checkout = checkout("w", "c", "/repo/task", Some(pane("p", "/repo/task")));
    checkout.is_worktree = true;
    checkout.branch = Some("4-task".into());
    let mut workspace = workspace("w", "Repo", "/repo", vec![checkout]);
    workspace.is_git = true;
    runtime.snapshot.navigator.workspaces = vec![workspace];
    runtime
        .github
        .projects
        .push(crate::model::GithubProjectSnapshot {
            held: None,
            pull_requests_cut: crate::model::ListCut::default(),
            remotes_not_known: false,
            viewer: None,
            root_path: "/repo".into(),
            issues: ProjectIssuesSnapshot {
                repository: Some("acme/project".into()),
                issues: (1..=4).map(issue).collect(),
                overflow: false,
                dependencies_failure: None,
            },
            status: crate::model::GithubStatusSnapshot {
                available: true,
                last_success_at_unix_ms: Some(1),
                ..Default::default()
            },
            pull_requests,
            pull_requests_read: true,
            issues_read: crate::model::PartRead::Read,
            identity_read: crate::model::PartRead::Read,
            repository: None,
        });
    runtime.apply_pull_requests();
    runtime
}

fn event(kind: &str, payload: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"schema_version": 2, "kind": kind, "payload": payload}))
        .unwrap()
}

fn link(runtime: &Runtime) -> crate::model::PrLinkSnapshot {
    runtime.snapshot().pr_work.link.clone().unwrap()
}

/// D-32, D-52: the tab gets every open pull request, a merged one while its
/// worktree is recorded here or for 14 days, and never a closed one.
#[test]
fn the_prs_tab_gets_open_ones_and_merged_ones_with_a_worktree_or_merged_lately() {
    let now = unix_milliseconds();
    let runtime = pr_runtime(vec![
        pull_request(1, "4-task", PullRequestBadge::Merged, Some(now - 40 * DAY)),
        pull_request(2, "open-work", PullRequestBadge::Open, None),
        pull_request(
            3,
            "old-merge",
            PullRequestBadge::Merged,
            Some(now - 20 * DAY),
        ),
        pull_request(
            4,
            "new-merge",
            PullRequestBadge::Merged,
            Some(now - 2 * DAY),
        ),
        pull_request(5, "given-up", PullRequestBadge::Closed, None),
        pull_request(6, "in-review", PullRequestBadge::Review, None),
    ]);
    let mut shown: Vec<u32> = runtime.snapshot().navigator.workspaces[0]
        .pull_requests
        .iter()
        .map(|pull_request| pull_request.number)
        .collect();
    // Which ones reach the tab is the rule; the shell orders them.
    shown.sort_unstable();
    assert_eq!(shown, vec![1, 2, 4, 6]);
}

/// D-13, D-53: a GitHub issue is linked in Hide on the worktree of the pull
/// request's branch at once, and `Closes #N` goes to the body on a worker; a
/// core with no worker says so rather than staying `working`, and the body's
/// answer shows the pull request closing the issue at once.
#[test]
fn a_github_issue_links_the_branch_and_its_body_write_settles_the_request() {
    let mut runtime = pr_runtime(vec![pull_request(
        7,
        "4-task",
        PullRequestBadge::Open,
        None,
    )]);
    assert!(runtime.dispatch_json(&event(
        "pr_link_issue",
        serde_json::json!({"request_id": "r1", "workspace_id": "w", "pr_number": 7, "issue_key": "github:acme/project#3"}),
    )));
    assert_eq!(
        runtime.snapshot().task_operation.as_ref().unwrap().kind,
        "checkout_issue",
        "Hide's link is written on the branch's worktree"
    );
    let failed = link(&runtime);
    assert_eq!(
        (failed.step, failed.phase, failed.issue_id.as_deref()),
        (PrLinkStep::Body, RequestPhase::Failed, Some("#3"))
    );
    assert_eq!(failed.failure.unwrap().code, "pr_link.worker_unavailable");

    // The retry's worker answers: the body now closes #3.
    runtime.snapshot.pr_work.link = Some(crate::model::PrLinkSnapshot {
        phase: RequestPhase::Working,
        failure: None,
        ..link(&runtime)
    });
    assert!(runtime.finish_pr_body("r1", &reference(3), Ok(false)));
    assert_eq!(link(&runtime).phase, RequestPhase::Ready);
    let workspace = &runtime.snapshot().navigator.workspaces[0];
    assert_eq!(
        workspace.pull_requests[0].closing_issues,
        vec![reference(3)]
    );
    assert_eq!(
        workspace.checkouts[0]
            .pull_request
            .as_ref()
            .unwrap()
            .closing_issues,
        vec![reference(3)]
    );
    // A late answer for a request already settled changes nothing.
    assert!(!runtime.finish_pr_body("r1", &reference(3), Err("late".into())));
}

/// D-31: a new GitHub issue made for a pull request stays when the body
/// write fails, and the request names it for `본문 다시 쓰기`.
#[test]
fn a_new_github_issue_stays_when_the_body_write_fails() {
    let mut runtime = pr_runtime(vec![pull_request(
        8,
        "bot/bump",
        PullRequestBadge::Open,
        None,
    )]);
    assert!(runtime.dispatch_json(&event(
        "pr_link_issue",
        serde_json::json!({"request_id": "r2", "workspace_id": "w", "pr_number": 8, "new_issue": {"title": "Bump the parser", "body": "why"}}),
    )));
    assert_eq!(
        (link(&runtime).step, link(&runtime).phase),
        (PrLinkStep::Create, RequestPhase::Failed)
    );
    // The worker's answer: the issue was made, the body write was refused.
    runtime.snapshot.pr_work.link = Some(crate::model::PrLinkSnapshot {
        phase: RequestPhase::Working,
        failure: None,
        ..link(&runtime)
    });
    assert!(runtime.ingest_pr_issue_created(
        "r2",
        Ok(issue(9)),
        Some(Err("HTTP 403: Resource not accessible".into())),
    ));
    let failed = link(&runtime);
    assert_eq!(
        (
            failed.step,
            failed.phase,
            failed.created,
            failed.issue_key.as_deref()
        ),
        (
            PrLinkStep::Body,
            RequestPhase::Failed,
            true,
            Some("github:acme/project#9")
        )
    );
    assert!(
        runtime.snapshot().navigator.workspaces[0]
            .home_issues
            .issues
            .iter()
            .any(|known| known.reference == reference(9)),
        "the made issue is kept"
    );
}

/// D-34: a Local issue is linked in Hide only; nothing is written to GitHub
/// and the link write's own answer settles the request.
#[test]
fn a_local_issue_is_linked_in_hide_only() {
    let mut runtime = pr_runtime(vec![pull_request(
        7,
        "4-task",
        PullRequestBadge::Open,
        None,
    )]);
    assert!(runtime.dispatch_json(&event(
        "issue_source_set",
        serde_json::json!({"project_path": "/repo", "source": "local"}),
    )));
    assert!(runtime.dispatch_json(&event(
        "pr_link_issue",
        serde_json::json!({"request_id": "r3", "workspace_id": "w", "pr_number": 7, "new_issue": {"title": "로컬 이슈"}}),
    )));
    // No live engine here, so the link write fails at once, and no body step ran.
    let failed = link(&runtime);
    assert_eq!(
        (
            failed.step,
            failed.phase,
            failed.issue_id.as_deref(),
            failed.created
        ),
        (PrLinkStep::Link, RequestPhase::Failed, Some("L-1"), true)
    );
    assert_eq!(
        runtime.snapshot().navigator.workspaces[0].tasks.tasks[0]
            .id
            .as_deref(),
        Some("L-1")
    );

    // With the write answered, the request is done.
    assert!(runtime.dispatch_json(&event(
        "pr_link_issue",
        serde_json::json!({"request_id": "r4", "workspace_id": "w", "pr_number": 7, "issue_key": "local:/repo#1"}),
    )));
    runtime.snapshot.pr_work.link = Some(crate::model::PrLinkSnapshot {
        phase: RequestPhase::Working,
        failure: None,
        ..link(&runtime)
    });
    runtime.pr_link_checkout = Some("c".into());
    runtime.issue_write_pending = Some(crate::runtime::issues::IssueWritePending {
        id: 7,
        checkout_id: "c".into(),
        node: None,
    });
    let request = crate::worktree_control::PurposeTaskRequest {
        id: 7,
        checkout_id: "c".into(),
        repository_root: "/repo".into(),
        branch: Some("4-task".into()),
        session_workspace_id: None,
        purpose: "L-1".into(),
    };
    runtime.ingest_issue_operation_result(&request, Ok(None));
    assert_eq!(
        (link(&runtime).request_id.as_str(), link(&runtime).phase),
        ("r4", RequestPhase::Ready)
    );
}

/// A pull request that is not open is refused in the request's own slot,
/// and a second link while one works is refused without replacing it.
#[test]
fn a_settled_pull_request_or_a_second_link_is_refused() {
    let mut runtime = pr_runtime(vec![
        pull_request(1, "4-task", PullRequestBadge::Merged, Some(1)),
        pull_request(2, "open-work", PullRequestBadge::Open, None),
    ]);
    assert!(runtime.dispatch_json(&event(
        "pr_link_issue",
        serde_json::json!({"request_id": "r5", "workspace_id": "w", "pr_number": 1, "issue_key": "github:acme/project#2"}),
    )));
    assert_eq!(link(&runtime).phase, RequestPhase::Failed);
    runtime.snapshot.pr_work.link = Some(crate::model::PrLinkSnapshot {
        phase: RequestPhase::Working,
        ..link(&runtime)
    });
    assert!(runtime.dispatch_json(&event(
        "pr_link_issue",
        serde_json::json!({"request_id": "r6", "workspace_id": "w", "pr_number": 2, "issue_key": "github:acme/project#2"}),
    )));
    assert_eq!(link(&runtime).request_id, "r5");
    assert_eq!(
        runtime.snapshot().status.last_error.as_ref().unwrap().kind,
        "pr_link.busy"
    );
}

/// D-12, D-46: handing a pull request to an agent starts it in the checkout
/// of its branch with the prompt, and with no checkout here goes through a
/// worktree of that branch; a provider Hide cannot start is refused.
#[test]
fn handing_a_pull_request_to_an_agent_starts_in_its_checkout_or_a_worktree_of_its_branch() {
    let mut runtime = pr_runtime(vec![
        pull_request(7, "4-task", PullRequestBadge::Open, None),
        pull_request(8, "bot/bump", PullRequestBadge::Open, None),
    ]);
    assert!(runtime.dispatch_json(&event(
        "pr_delegate",
        serde_json::json!({"workspace_id": "w", "pr_number": 7, "provider": "claude", "prompt": "CI를 고쳐줘", "model": "opus", "effort": "high"}),
    )));
    let operation = runtime.snapshot().task_operation.clone().unwrap();
    assert_eq!(
        (operation.kind.as_str(), operation.agent_kind.as_deref()),
        ("agent_start", Some("claude"))
    );
    let launch = runtime.task_agent_choice(operation.id);
    assert_eq!(
        (launch.model.as_deref(), launch.effort.as_deref()),
        (Some("opus"), Some("high"))
    );
    // No checkout on `bot/bump`: a worktree of that branch, which needs the
    // repository's worktrees read first.
    assert!(runtime.dispatch_json(&event(
        "pr_delegate",
        serde_json::json!({"workspace_id": "w", "pr_number": 8, "provider": "codex", "prompt": ""}),
    )));
    assert_eq!(
        runtime.snapshot().status.last_error.as_ref().unwrap().kind,
        "worktree.create_unread"
    );
    assert!(runtime.dispatch_json(&event(
        "pr_delegate",
        serde_json::json!({"workspace_id": "w", "pr_number": 7, "provider": "terminal"}),
    )));
    assert_eq!(
        runtime.snapshot().status.last_error.as_ref().unwrap().kind,
        "pr_delegate.unknown_provider"
    );
}

/// PRD mobile-companion-ui B44: a hand-over from the phone starts the same
/// agent in the same checkout and says on the slot that it stays behind, so
/// the desktop's screen is not moved; one with no such word does not say it.
/// A refusal said before any start holds the slot answers the phone's request
/// by its id, so the phone is told rather than left to time out.
#[test]
fn a_phone_hand_over_stays_behind_and_its_refusal_answers_its_request() {
    let mut runtime = pr_runtime(vec![pull_request(
        7,
        "4-task",
        PullRequestBadge::Open,
        None,
    )]);
    let hand_over = |extra: serde_json::Value| {
        let mut payload = serde_json::json!({"workspace_id": "w", "pr_number": 7, "provider": "claude", "prompt": "CI를 고쳐줘"});
        payload
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        event("pr_delegate", payload)
    };
    assert!(runtime.dispatch_json(&hand_over(serde_json::json!({}))));
    assert!(
        !runtime
            .snapshot()
            .task_operation
            .as_ref()
            .unwrap()
            .stays_behind
    );
    // The slot is held by the first start; the operator's acknowledgement frees it.
    let id = runtime.snapshot().task_operation.as_ref().unwrap().id;
    assert!(runtime.dispatch_json(&event("task_operation_ack", serde_json::json!({"id": id}))));
    assert!(runtime.dispatch_json(&hand_over(serde_json::json!({"stay_behind": true}))));
    assert!(
        runtime
            .snapshot()
            .task_operation
            .as_ref()
            .unwrap()
            .stays_behind
    );

    let refused = |runtime: &mut Runtime, extra: serde_json::Value| {
        assert!(runtime.dispatch_json(&hand_over(extra)));
        runtime.snapshot().status.last_error.clone().unwrap()
    };
    let error = refused(
        &mut runtime,
        serde_json::json!({"provider": "terminal", "request_id": "phone-1", "stay_behind": true}),
    );
    assert_eq!(
        (error.kind.as_str(), error.request_id.as_deref()),
        ("pr_delegate.unknown_provider", Some("phone-1"))
    );
    // A refusal that already carries its request keeps it, and one with none stays unanswered.
    let error = refused(&mut runtime, serde_json::json!({"provider": "terminal"}));
    assert_eq!(error.request_id, None);
}

/// The phone's pull requests are read from the record the core publishes, so
/// the field names of the board, the card and the list cannot drift from the
/// phone's whitelist without this failing (PRD mobile-companion-ui B37-B40).
#[test]
fn the_phone_reads_the_pull_requests_the_core_published_with_their_card_and_write() {
    use crate::agent_state::phone::{PhonePrs, project};
    let now = unix_milliseconds();
    // Touched just now: the board folds a pull request nothing moved on for a week.
    let mut recent = pull_request(2, "open-work", PullRequestBadge::Open, None);
    recent.updated_at_unix_ms = Some(now);
    let mut runtime = pr_runtime(vec![
        recent,
        pull_request(
            4,
            "new-merge",
            PullRequestBadge::Merged,
            Some(now - 2 * DAY),
        ),
    ]);
    // A merge GitHub refused, as the card of pull request 2 keeps it.
    runtime.dispatch_json(&event(
        "pr_merge",
        serde_json::json!({"workspace_id": "w", "pr_number": 2, "head": HEAD, "method": "squash"}),
    ));
    let rest = serde_json::to_value(runtime.snapshot()).unwrap();
    let phone = PhonePrs::project(
        &rest,
        crate::node::TEST_NODE,
        &project(&rest, crate::node::TEST_NODE),
    );
    assert_eq!(
        phone
            .projects
            .iter()
            .map(|project| project.id.as_str())
            .collect::<Vec<_>>(),
        ["w"]
    );
    // The open pull request first, then the one merged lately; each under its project.
    assert_eq!(
        phone
            .items
            .iter()
            .map(|pr| pr.key.as_str())
            .collect::<Vec<_>>(),
        ["w#2", "w#4"]
    );
    let open = phone.find("w#2").expect("the open pull request is listed");
    assert_eq!(
        (
            open.project.as_str(),
            open.pr.number,
            open.pr.head_branch.as_str()
        ),
        ("w", 2, "open-work")
    );
    let write = open
        .card
        .as_ref()
        .and_then(|card| card.write.as_ref())
        .expect("the card's write");
    assert_eq!(
        (
            write.action.as_str(),
            write.phase.as_str(),
            write.head.as_str()
        ),
        ("merge", "failed", HEAD)
    );
    assert_eq!(
        phone.find("w#4").map(|pr| pr.reason.kind.as_str()),
        Some("merged")
    );
}

/// PRD pr-review-status D-11: a pre-check is a start like any other, and its
/// start is followed so its session is recorded as the pull request's review.
#[test]
fn a_pre_check_starts_like_any_delegation_and_is_followed_to_its_session() {
    let mut runtime = pr_runtime(vec![pull_request(
        7,
        "4-task",
        PullRequestBadge::Open,
        None,
    )]);
    let client = crate::links::worker::LinkClient::full_mailbox_for_test();
    runtime.links_work.client = Some(client.clone());
    assert!(runtime.dispatch_json(&event(
        "pr_delegate",
        serde_json::json!({"workspace_id": "w", "pr_number": 7, "provider": "claude", "prompt": "리뷰만 해줘", "request_id": "r-check", "intent": "review"}),
    )));
    let operation = runtime.snapshot().task_operation.clone().unwrap();
    assert_eq!(operation.kind, "agent_start");
    // A second pre-check while the first start runs is refused, and a
    // refused start is not followed.
    runtime.dispatch_json(&event(
        "pr_delegate",
        serde_json::json!({"workspace_id": "w", "pr_number": 7, "provider": "claude", "prompt": "", "request_id": "r-busy", "intent": "review"}),
    ));
    assert_eq!(runtime.links_work.pre_checks.len(), 1);

    // The start answers with its pane, and the window acknowledges the slot
    // before the agent names its session.
    let slot = runtime.snapshot.task_operation.as_mut().unwrap();
    slot.phase = "done".into();
    slot.agent_phase = Some("started".into());
    slot.pane_id = Some("w1:p1".into());
    let id = slot.id;
    assert!(runtime.dispatch_json(&event("task_operation_ack", serde_json::json!({"id": id}),)));
    assert!(runtime.snapshot().task_operation.is_none());
    assert!(client.review_facts_for_test().is_none());

    // The engine's next session update names the agent's session.
    super::agent_connection::feed(&mut runtime, &[("w1:p1", "claude", false)]);
    let facts = client
        .review_facts_for_test()
        .expect("the review reaches the worker");
    assert_eq!(
        *facts,
        vec![crate::links::ReviewFact {
            device_id: crate::node::TEST_NODE.into(),
            agent: "claude".into(),
            session_id: "session-w1:p1".into(),
            repo_name: "acme/project".into(),
            number: 7,
        }]
    );
}

/// D-46, B18: a feedback read with no worker fails its own slot with why.
#[test]
fn a_feedback_read_that_cannot_run_says_why_in_its_slot() {
    let mut runtime = pr_runtime(vec![pull_request(
        8,
        "bot/bump",
        PullRequestBadge::Open,
        None,
    )]);
    assert!(runtime.dispatch_json(&event(
        "pr_feedback_read",
        serde_json::json!({"request_id": "f1", "workspace_id": "w", "pr_number": 8}),
    )));
    let feedback = runtime.snapshot().pr_work.feedback.clone().unwrap();
    assert_eq!(
        (feedback.request_id.as_str(), feedback.phase),
        ("f1", ReadPhase::Failed)
    );
    assert_eq!(feedback.failure.as_deref(), Some("pr_feedback.read_failed"));
}

fn card(runtime: &Runtime, number: u32) -> crate::model::PrCardSnapshot {
    runtime
        .snapshot()
        .pr_work
        .cards
        .iter()
        .find(|card| card.number == number)
        .cloned()
        .unwrap()
}

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

/// B52: a card read that cannot run names every part it could not get, and
/// a later read that lacks one part keeps what the earlier read found.
#[test]
fn a_card_read_keeps_the_parts_an_earlier_read_found_when_one_part_fails() {
    let mut runtime = pr_runtime(vec![pull_request(
        2,
        "open-work",
        PullRequestBadge::Open,
        None,
    )]);
    assert!(runtime.dispatch_json(&event(
        "pr_card_read",
        serde_json::json!({"workspace_id": "w", "pr_number": 2}),
    )));
    let failed = card(&runtime, 2);
    assert!(!failed.reading, "no worker: the read ends at once");
    assert_eq!(
        failed.failed,
        vec![PrCardPart::Body, PrCardPart::Files, PrCardPart::Threads]
    );

    runtime.ingest_pr_card(
        "w",
        2,
        Ok(crate::code_host::CardRead {
            head: Some(HEAD.into()),
            body: Some("Plan".into()),
            files: Some(Vec::new()),
            threads: Some(Vec::new()),
            ..Default::default()
        }),
    );
    runtime.ingest_pr_card(
        "w",
        2,
        Ok(crate::code_host::CardRead {
            head: Some(HEAD.into()),
            failed: vec![PrCardPart::Body],
            ..Default::default()
        }),
    );
    let kept = card(&runtime, 2);
    assert_eq!(kept.body.as_deref(), Some("Plan"));
    assert_eq!(kept.failed, vec![PrCardPart::Body]);
    assert_eq!(kept.head.as_deref(), Some(HEAD));
}

/// B50: only the newest few cards are kept.
#[test]
fn the_cards_kept_are_capped_and_the_least_recently_asked_goes_first() {
    let pull_requests = (1..=10)
        .map(|n| pull_request(n, &format!("b{n}"), PullRequestBadge::Open, None))
        .collect();
    let mut runtime = pr_runtime(pull_requests);
    for number in 1..=10u32 {
        runtime.dispatch_json(&event(
            "pr_card_read",
            serde_json::json!({"workspace_id": "w", "pr_number": number}),
        ));
    }
    let kept: Vec<u32> = runtime
        .snapshot()
        .pr_work
        .cards
        .iter()
        .map(|c| c.number)
        .collect();
    assert_eq!(kept, (3..=10).collect::<Vec<_>>());
}

/// D-22: a merge asked from a card goes out once; its answer lands on the
/// card, and the same ask while it is working is not sent again.
#[test]
fn a_merge_is_one_write_and_its_failure_is_a_code_on_the_card() {
    let mut runtime = pr_runtime(vec![pull_request(
        2,
        "open-work",
        PullRequestBadge::Open,
        None,
    )]);
    let ask = event(
        "pr_merge",
        serde_json::json!({"workspace_id": "w", "pr_number": 2, "head": HEAD, "method": "squash"}),
    );
    assert!(runtime.dispatch_json(&ask));
    let write = card(&runtime, 2).write.unwrap();
    assert_eq!(
        (write.action, write.phase, write.reason),
        (
            PrWriteAction::Merge,
            WritePhase::Failed,
            Some(PrWriteFailure::Failed)
        )
    );
    assert_eq!(write.head, HEAD);

    // A write in flight is not started twice.
    runtime.pr_card_slot("w", 2).write.as_mut().unwrap().phase = WritePhase::Working;
    assert!(!runtime.dispatch_json(&ask));

    runtime.ingest_pr_write(
        "w",
        2,
        None,
        "/repo",
        Err(crate::code_host::WriteFailure {
            reason: PrWriteFailure::HeadMoved,
            detail: "Head branch was modified".into(),
            read_again: true,
        }),
    );
    let write = card(&runtime, 2).write.unwrap();
    assert_eq!(
        (write.phase, write.reason),
        (WritePhase::Failed, Some(PrWriteFailure::HeadMoved))
    );

    runtime.pr_card_slot("w", 2).write.as_mut().unwrap().phase = WritePhase::Working;
    runtime.ingest_pr_write("w", 2, None, "/repo", Ok(()));
    assert_eq!(card(&runtime, 2).write.unwrap().phase, WritePhase::Done);
}

/// A merge GitHub accepted reads as merged at once, and keeps reading so
/// while GitHub's own list still answers open, until a read says merged.
#[test]
fn a_merge_that_went_through_reads_as_merged_before_the_list_says_so() {
    let mut runtime = pr_runtime(vec![pull_request(
        2,
        "open-work",
        PullRequestBadge::Open,
        None,
    )]);
    let badge = |runtime: &Runtime| runtime.github.project("/repo").unwrap().pull_requests[0].badge;
    let open_list = runtime.github.clone();
    runtime.dispatch_json(&event(
        "pr_merge",
        serde_json::json!({"workspace_id": "w", "pr_number": 2, "head": HEAD, "method": "squash"}),
    ));
    runtime.pr_card_slot("w", 2).write.as_mut().unwrap().phase = WritePhase::Working;
    runtime.ingest_pr_write("w", 2, None, "/repo", Ok(()));
    assert_eq!(badge(&runtime), PullRequestBadge::Merged);

    // The next read still says open: the merge Hide saw wins over it, with
    // the time it was seen, the same on every read.
    let seen = runtime.merged_here[&("/repo".to_owned(), 2)];
    let mut stale = open_list.clone();
    runtime.read_merges_made_here(&mut stale);
    let shown = &stale.project("/repo").unwrap().pull_requests[0];
    assert_eq!(shown.badge, PullRequestBadge::Merged);
    assert_eq!(shown.merged_at_unix_ms, Some(seen));

    // A read that failed carries the previous list, overlay included, and
    // releases nothing: the next good read that still says open is overlaid.
    let mut failed = stale.clone();
    failed.projects[0].status.stale = true;
    runtime.read_merges_made_here(&mut failed);
    assert!(runtime.merged_here.contains_key(&("/repo".to_owned(), 2)));
    let mut open_after = open_list.clone();
    runtime.read_merges_made_here(&mut open_after);
    assert_eq!(
        open_after.project("/repo").unwrap().pull_requests[0].badge,
        PullRequestBadge::Merged
    );

    // A fresh read that says merged is taken as it is, and the mark is let go.
    let mut said = open_list.clone();
    said.projects[0].pull_requests[0].badge = PullRequestBadge::Merged;
    said.projects[0].pull_requests[0].merged_at_unix_ms = Some(7);
    runtime.read_merges_made_here(&mut said);
    assert_eq!(
        said.project("/repo").unwrap().pull_requests[0].merged_at_unix_ms,
        Some(7)
    );
    let mut open_again = open_list.clone();
    runtime.read_merges_made_here(&mut open_again);
    assert_eq!(
        open_again.project("/repo").unwrap().pull_requests[0].badge,
        PullRequestBadge::Open
    );

    // Whatever the reads say, the overlay lapses after its lifetime.
    runtime.merged_here.insert(
        ("/repo".to_owned(), 2),
        unix_milliseconds() - 11 * 60 * 1000,
    );
    let mut late = open_list;
    runtime.read_merges_made_here(&mut late);
    assert_eq!(
        late.project("/repo").unwrap().pull_requests[0].badge,
        PullRequestBadge::Open
    );
    assert!(runtime.merged_here.is_empty());
}

/// D-22, B31: GitHub accepts any head that is its current one, so a write
/// whose head differs from the head the list's state was judged on is
/// refused before a worker starts, and both are read again.
#[test]
fn a_write_on_a_head_other_than_the_lists_is_refused_before_anything_runs() {
    let mut listed = pull_request(2, "open-work", PullRequestBadge::Open, None);
    listed.head_oid = Some("f".repeat(40));
    let mut runtime = pr_runtime(vec![listed]);
    let mut before = runtime.github_generations.get("/repo").copied();
    for (kind, payload) in [
        (
            "pr_merge",
            serde_json::json!({"workspace_id": "w", "pr_number": 2, "head": HEAD, "method": "squash"}),
        ),
        (
            "pr_update_branch",
            serde_json::json!({"workspace_id": "w", "pr_number": 2, "head": HEAD}),
        ),
    ] {
        assert!(runtime.dispatch_json(&event(kind, payload)));
        let write = card(&runtime, 2).write.unwrap();
        assert_eq!(
            (write.phase, write.reason),
            (WritePhase::Failed, Some(PrWriteFailure::HeadMoved)),
            "{kind}"
        );
        let rows = runtime.github_generations.get("/repo").copied();
        assert!(rows > before, "the list is read again after {kind}");
        before = rows;
    }
}

/// B14, B20: a merged pull request's card reads like any other; only a write
/// needs the pull request open.
#[test]
fn a_merged_pull_requests_card_reads_but_cannot_be_written() {
    let mut runtime = pr_runtime(vec![pull_request(
        3,
        "done-work",
        PullRequestBadge::Merged,
        Some(unix_milliseconds() - 2 * DAY),
    )]);
    assert!(
        runtime.read_pr_card(crate::runtime::events::PrCardReadPayload {
            workspace_id: "w".into(),
            pr_number: 3,
            look_again: false,
        })
    );
    let read = card(&runtime, 3);
    assert!(
        read.reading || !read.failed.is_empty(),
        "the card has a read"
    );
    let merge = event(
        "pr_merge",
        serde_json::json!({"workspace_id": "w", "pr_number": 3, "head": HEAD, "method": "merge"}),
    );
    runtime.dispatch_json(&merge);
    assert_eq!(
        card(&runtime, 3).write,
        None,
        "nothing is written to a merged one"
    );
}

/// B44: checks running on a listed pull request nobody's agent works on are
/// read again each minute while the PRs tool or a card is shown.
#[test]
fn pending_checks_on_a_pull_request_without_an_agent_are_read_again_each_minute() {
    let mut pending = pull_request(2, "open-work", PullRequestBadge::Open, None);
    pending.checks = PullRequestChecks::Pending;
    pending.work.mine = Some(true);
    let mut teammates = pull_request(3, "theirs", PullRequestBadge::Open, None);
    teammates.checks = PullRequestChecks::Pending;
    teammates.work.mine = Some(false);
    teammates.work.asked_of_me = crate::model::ReviewAsk::None;
    let mut runtime = pr_runtime(vec![pending, teammates]);
    let start = std::time::Instant::now();
    let generation = |runtime: &Runtime| runtime.github_generations.get("/repo").copied();
    let before = generation(&runtime);
    runtime.observe_request_view(true, start);
    runtime.reread_pending_checks(start + std::time::Duration::from_secs(30));
    assert_eq!(generation(&runtime), before, "not a minute yet");
    runtime.reread_pending_checks(start + std::time::Duration::from_secs(61));
    assert!(generation(&runtime) > before, "a minute later");
}

/// B33: Look again dismisses a failed write's notice and reads the card; the
/// read the core starts itself after a moved head keeps the notice drawn.
#[test]
fn looking_again_dismisses_a_failed_write_and_the_automatic_read_does_not() {
    let mut runtime = pr_runtime(vec![pull_request(
        2,
        "open-work",
        PullRequestBadge::Open,
        None,
    )]);
    runtime.pr_card_slot("w", 2).write = Some(crate::model::PrWriteSnapshot {
        action: PrWriteAction::UpdateBranch,
        head: HEAD.into(),
        method: None,
        phase: WritePhase::Failed,
        reason: Some(PrWriteFailure::HeadMoved),
    });
    runtime.read_pr_card(crate::runtime::events::PrCardReadPayload {
        workspace_id: "w".into(),
        pr_number: 2,
        look_again: false,
    });
    assert_eq!(card(&runtime, 2).write.unwrap().phase, WritePhase::Failed);

    // The web's automatic read (a moved pull request, the card opening) is
    // the plain event and keeps the notice.
    runtime.pr_card_slot("w", 2).reading = false;
    assert!(runtime.dispatch_json(&event(
        "pr_card_read",
        serde_json::json!({"workspace_id": "w", "pr_number": 2}),
    )));
    assert_eq!(card(&runtime, 2).write.unwrap().phase, WritePhase::Failed);

    runtime.pr_card_slot("w", 2).reading = false;
    let look = event(
        "pr_card_read",
        serde_json::json!({"workspace_id": "w", "pr_number": 2, "look_again": true}),
    );
    assert!(runtime.dispatch_json(&look));
    assert_eq!(card(&runtime, 2).write, None);
}

/// A merge needs a head commit name; anything else is refused before it can
/// reach a command line.
#[test]
fn a_merge_with_a_head_that_is_not_a_commit_is_refused_on_the_card() {
    let mut runtime = pr_runtime(vec![pull_request(
        2,
        "open-work",
        PullRequestBadge::Open,
        None,
    )]);
    runtime.dispatch_json(&event(
        "pr_update_branch",
        serde_json::json!({"workspace_id": "w", "pr_number": 2, "head": "--force"}),
    ));
    let write = card(&runtime, 2).write.unwrap();
    assert_eq!(write.phase, WritePhase::Failed);
}

/// The worktree `/repo/task` on `4-task` at `head`, as the worktree reader
/// reports it.
fn catalog_at(head: &str) -> crate::model::WorktreeCatalogSnapshot {
    crate::model::WorktreeCatalogSnapshot {
        projects: vec![crate::model::ProjectWorktreesSnapshot {
            root_path: "/repo".to_owned(),
            worktrees: vec![
                crate::model::WorktreeSnapshot {
                    path: "/repo".to_owned(),
                    branch: Some("main".to_owned()),
                    is_main: true,
                    ..Default::default()
                },
                crate::model::WorktreeSnapshot {
                    path: "/repo/task".to_owned(),
                    branch: Some("4-task".to_owned()),
                    head_sha: Some(head.to_owned()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    }
}

fn pull_request_at(
    number: u32,
    badge: PullRequestBadge,
    head: &str,
    updated: u64,
) -> PullRequestSnapshot {
    PullRequestSnapshot {
        head_oid: Some(head.to_owned()),
        updated_at_unix_ms: Some(updated),
        ..pull_request(number, "4-task", badge, None)
    }
}

/// The number of the pull request the `4-task` worktree shows, in the sidebar
/// row and in the worktree catalog the Overview reads.
fn shown_on_task(runtime: &Runtime) -> (Option<u32>, Option<u32>) {
    let snapshot = runtime.snapshot();
    let checkout = snapshot.navigator.workspaces[0]
        .checkouts
        .iter()
        .find(|checkout| checkout.path == "/repo/task")
        .expect("the task worktree");
    let row = runtime.worktree_catalog().projects[0]
        .worktrees
        .iter()
        .find(|worktree| worktree.path == "/repo/task")
        .and_then(|worktree| worktree.pull_request.as_ref().map(|pr| pr.number));
    (checkout.pull_request.as_ref().map(|pr| pr.number), row)
}

/// #393: a branch name used again for new work must not show the old merge.
#[test]
fn a_merged_pull_request_of_a_reused_branch_name_does_not_attach_to_the_new_worktree() {
    let mut runtime = pr_runtime(vec![
        pull_request_at(1, PullRequestBadge::Merged, "old-work", 10),
        pull_request_at(2, PullRequestBadge::Closed, "older-work", 5),
    ]);
    runtime.ingest_worktrees(catalog_at("new-work"), 0);
    assert_eq!(shown_on_task(&runtime), (None, None));
}

#[test]
fn a_merged_pull_request_attaches_while_the_worktree_is_on_its_head_commit() {
    let mut runtime = pr_runtime(vec![
        pull_request_at(1, PullRequestBadge::Merged, "old-work", 10),
        pull_request_at(2, PullRequestBadge::Closed, "older-work", 5),
    ]);
    runtime.ingest_worktrees(catalog_at("old-work"), 0);
    assert_eq!(shown_on_task(&runtime), (Some(1), Some(1)));
    runtime.ingest_worktrees(catalog_at("older-work"), 0);
    assert_eq!(shown_on_task(&runtime), (Some(2), Some(2)));
}

#[test]
fn an_open_pull_request_beats_a_merged_one_for_the_same_worktree() {
    let mut runtime = pr_runtime(vec![
        pull_request_at(1, PullRequestBadge::Merged, "head", 30),
        pull_request_at(2, PullRequestBadge::Open, "head", 10),
    ]);
    runtime.ingest_worktrees(catalog_at("head"), 0);
    assert_eq!(shown_on_task(&runtime), (Some(2), Some(2)));
}

#[test]
fn a_pull_request_from_a_fork_does_not_attach_to_a_branch_of_the_same_name() {
    let mut from_fork = pull_request_at(1, PullRequestBadge::Open, "head", 10);
    from_fork.cross_repository = true;
    let mut runtime = pr_runtime(vec![from_fork]);
    runtime.ingest_worktrees(catalog_at("head"), 0);
    assert_eq!(shown_on_task(&runtime), (None, None));
}

/// A worktree's HEAD moving is news the worktree reader brings, not GitHub:
/// the connection is decided again when the catalog lands.
#[test]
fn moving_the_worktree_head_decides_the_connection_again() {
    let mut runtime = pr_runtime(vec![pull_request_at(
        1,
        PullRequestBadge::Merged,
        "merged-head",
        10,
    )]);
    runtime.ingest_worktrees(catalog_at("merged-head"), 0);
    assert_eq!(shown_on_task(&runtime), (Some(1), Some(1)));
    runtime.ingest_worktrees(catalog_at("a-new-commit"), 0);
    assert_eq!(shown_on_task(&runtime), (None, None));
    runtime.ingest_worktrees(catalog_at("merged-head"), 0);
    assert_eq!(shown_on_task(&runtime), (Some(1), Some(1)));
}

/// What hangs off the connection moves with it: with no link of its own, a
/// worktree is the task its pull request closes only while it is on that pull
/// request's commit, and the task its branch name says otherwise.
#[test]
fn the_task_a_pull_request_names_follows_the_connection_when_the_head_moves() {
    let mut merged = pull_request_at(1, PullRequestBadge::Merged, "merged-head", 10);
    merged.closing_issues = vec![reference(2)];
    let mut runtime = pr_runtime(vec![merged]);
    let task = |runtime: &Runtime| {
        runtime.snapshot().navigator.workspaces[0]
            .checkouts
            .iter()
            .find(|checkout| checkout.path == "/repo/task")
            .and_then(|checkout| checkout.task_key.clone())
    };
    runtime.ingest_worktrees(catalog_at("merged-head"), 0);
    assert_eq!(task(&runtime).as_deref(), Some("github:acme/project#2"));
    runtime.ingest_worktrees(catalog_at("a-new-commit"), 0);
    assert_eq!(task(&runtime).as_deref(), Some("github:acme/project#4"));
}

/// Before the worktree reader has answered, a merged pull request cannot be
/// told from an older one of the same name, so only an open one shows.
#[test]
fn before_the_worktree_is_read_only_an_open_pull_request_attaches() {
    let runtime = pr_runtime(vec![
        pull_request_at(1, PullRequestBadge::Merged, "head", 30),
        pull_request_at(2, PullRequestBadge::Open, "head", 10),
    ]);
    let snapshot = runtime.snapshot();
    assert_eq!(
        snapshot.navigator.workspaces[0].checkouts[0]
            .pull_request
            .as_ref()
            .map(|pr| pr.number),
        Some(2)
    );
    let runtime = pr_runtime(vec![pull_request_at(
        1,
        PullRequestBadge::Merged,
        "head",
        30,
    )]);
    assert!(
        runtime.snapshot().navigator.workspaces[0].checkouts[0]
            .pull_request
            .is_none()
    );
}

/// The connection of a settled pull request needs its head commit and its
/// repository, which the wire leaves out; the saved file must carry them or a
/// restart draws a merged pull request on no worktree until the first read.
#[test]
fn a_merged_pull_request_attaches_to_its_worktree_after_a_restart_from_the_saved_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("github-snapshot.json");
    let merged = pull_request_at(1, PullRequestBadge::Merged, "merged-head", 10);

    let mut first = pr_runtime(vec![merged]);
    first.github_store = Some(crate::github_store::GithubStore::new(file.clone()));
    let mut answer = first.github.clone();
    answer.projects[0].status.last_success_at_unix_ms = Some(2);
    assert!(first.ingest_github_answer(answer, true));
    drop(first.github_store.take());

    let mut second = pr_runtime(Vec::new());
    second.github = crate::model::GithubSnapshot::default();
    let store = crate::github_store::GithubStore::new(file);
    let restored = store.restore();
    second.install_github_store(store, restored);
    second.ingest_worktrees(catalog_at("merged-head"), 0);
    assert_eq!(shown_on_task(&second), (Some(1), Some(1)));
    second.ingest_worktrees(catalog_at("a-new-commit"), 0);
    assert_eq!(shown_on_task(&second), (None, None));
}

/// B44: a teammate's pull request that nothing of the operator's reaches is
/// not on the list, so its running checks are not read for each minute.
#[test]
fn a_teammates_pending_checks_the_list_does_not_show_are_not_read_for() {
    let mut theirs = pull_request(3, "theirs", PullRequestBadge::Open, None);
    theirs.checks = PullRequestChecks::Pending;
    theirs.work.mine = Some(false);
    theirs.work.asked_of_me = crate::model::ReviewAsk::None;
    let mut runtime = pr_runtime(vec![theirs]);
    let start = std::time::Instant::now();
    let before = runtime.github_generations.get("/repo").copied();
    runtime.observe_request_view(true, start);
    runtime.reread_pending_checks(start + std::time::Duration::from_secs(61));
    assert_eq!(runtime.github_generations.get("/repo").copied(), before);
}

/// The project `/repo` connected, through its repository setting, to a
/// gitlab.com project: the setting takes a gitlab.com repository, and the
/// branch update and the feedback hand-over gitlab.com does not declare are
/// refused at the event, before any host is asked and whatever surface sent
/// it (an old phone bundle, a direct event).
#[test]
fn an_operation_gitlab_com_does_not_offer_is_refused_at_its_event() {
    let mut runtime = pr_runtime(vec![pull_request(
        2,
        "open-work",
        PullRequestBadge::Open,
        None,
    )]);
    assert!(runtime.dispatch_json(&event(
        "project_settings_set",
        serde_json::json!({
            "device_id": crate::node::TEST_NODE, "root": "/repo", "request_id": "connect",
            "patch": {"repository": {"mode": "repository", "repository": "gitlab.com/acme/sub/project"}},
        }),
    )));
    let place = runtime.github_place(None, "/repo").unwrap();
    assert_eq!(place.host().key(), "gitlab");
    // The new repository's read lists the merge request.
    runtime
        .github
        .projects
        .retain(|project| project.root_path != "/repo");
    runtime
        .github
        .projects
        .push(crate::model::GithubProjectSnapshot {
            root_path: "/repo".into(),
            status: crate::model::GithubStatusSnapshot {
                available: true,
                last_success_at_unix_ms: Some(1),
                ..Default::default()
            },
            pull_requests: vec![PullRequestSnapshot {
                url: "https://gitlab.com/acme/sub/project/-/merge_requests/2".into(),
                ..pull_request(2, "open-work", PullRequestBadge::Open, None)
            }],
            pull_requests_read: true,
            issues_read: crate::model::PartRead::Unsupported,
            identity_read: crate::model::PartRead::Read,
            ..Default::default()
        });
    runtime.apply_pull_requests();

    // gitlab.com offers the merge; the method it does not take (an old
    // phone's squash) is refused by its unit with nothing sent
    // (`gitlab::merge_request` tests). The branch update it does not offer
    // is refused here.
    let kind = "pr_update_branch";
    let payload = serde_json::json!({"workspace_id": "w", "pr_number": 2, "head": HEAD});
    runtime.pr_card_slot("w", 2).write = None;
    assert!(runtime.dispatch_json(&event(kind, payload)), "{kind}");
    let write = card(&runtime, 2)
        .write
        .unwrap_or_else(|| panic!("{kind}: {:?}", runtime.snapshot().status.last_error));
    assert_eq!(
        (write.phase, write.reason),
        (WritePhase::Failed, Some(PrWriteFailure::Unsupported)),
        "{kind}"
    );

    assert!(runtime.dispatch_json(&event(
        "pr_feedback_read",
        serde_json::json!({"request_id": "f1", "workspace_id": "w", "pr_number": 2}),
    )));
    let feedback = runtime.snapshot().pr_work.feedback.clone().unwrap();
    assert_eq!(feedback.failure.as_deref(), Some("pr_feedback.unsupported"));

    // gitlab.com keeps no issues Hide reads: the project's issues are
    // Hide's own, so a link never asks the host to edit a body.
    let workspace = runtime.snapshot.navigator.workspaces[0].clone();
    assert_eq!(
        runtime.project_source_kind(&workspace),
        crate::tasks::SourceKind::Local
    );
}

/// GitHub's card writes are not refused by the declaration: the same merge
/// on a GitHub project goes on to its host (and fails there in this test,
/// which has no `gh`).
#[test]
fn githubs_operations_pass_the_declaration() {
    let mut runtime = pr_runtime(vec![pull_request(
        2,
        "open-work",
        PullRequestBadge::Open,
        None,
    )]);
    assert!(runtime.dispatch_json(&event(
        "pr_merge",
        serde_json::json!({"workspace_id": "w", "pr_number": 2, "head": HEAD, "method": "squash"}),
    )));
    assert_ne!(
        card(&runtime, 2).write.unwrap().reason,
        Some(PrWriteFailure::Unsupported)
    );
}

/// A gitlab.com card whose description gitlab.com refused beside the rest
/// keeps the body an earlier read found and names the body unread.
#[test]
fn a_gitlab_com_card_keeps_its_last_body_when_the_description_is_refused() {
    let mut runtime = pr_runtime(vec![pull_request(
        2,
        "open-work",
        PullRequestBadge::Open,
        None,
    )]);
    runtime.pr_card_slot("w", 2).body = Some("The earlier body".into());
    runtime.pr_card_slot("w", 2).reading = true;
    let mut answer: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/gitlab/card.json")).unwrap();
    answer["data"]["project"]["mergeRequest"]["description"] = serde_json::Value::Null;
    answer["errors"] =
        serde_json::json!([{"message": "x", "path": ["project", "mergeRequest", "description"]}]);
    let read = crate::gitlab::parse_card(&answer.to_string());
    runtime.ingest_pr_card("w", 2, read);
    let card = card(&runtime, 2);
    assert_eq!(card.body.as_deref(), Some("The earlier body"));
    assert_eq!(card.failed, [PrCardPart::Body]);
}

/// A node answering each `glab` line from its queue, counting the merge
/// lines it was asked.
struct GlabQueue {
    answers: std::sync::Mutex<std::collections::VecDeque<String>>,
    merges: std::sync::atomic::AtomicUsize,
}

impl crate::node_access::NodeLink for GlabQueue {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        _timeout: std::time::Duration,
    ) -> Result<crate::node_access::LinkAnswer, hide_node_link::LinkError> {
        let hide_node_link::protocol::Call::Glab { args } = call else {
            panic!("only glab is asked: {call:?}");
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        assert!(hide_node_link::glab::allowed(&words), "{words:?}");
        if args[0] == "mr" {
            self.merges
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        let stdout = self.answers.lock().unwrap().pop_front().expect("an answer");
        Ok(
            serde_json::to_value(hide_node_link::glab::GlabAnswer::Output { stdout, cut: false })
                .unwrap()
                .into(),
        )
    }
}

/// The core reads a change request again by one rule, the read-again its
/// host's unit puts on the answer, naming no host and no reason: gitlab.com's
/// merge whose outcome is not known after its write, or that only set
/// auto-merge, reads the list and the card again; a refusal that changed
/// nothing reads nothing. Asked again after the lost answer, the merge is
/// done with no second write.
#[test]
fn a_write_answer_that_asks_to_read_again_reads_the_list_and_the_card() {
    use crate::code_host::{CodeHosts, Place};
    const MERGED: &str =
        include_str!("../../../tests/fixtures/gitlab/merge-request-merged-squash.json");
    let host = CodeHosts::STANDARD.host("gitlab").unwrap();
    let place = Place::Repository {
        host,
        repository: host
            .repository("gitlab.com/example-user/hide-code-host-check")
            .unwrap(),
    };
    let item = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut value: serde_json::Value = serde_json::from_str(MERGED).unwrap();
        edit(&mut value[0]);
        value.to_string()
    };
    let head = item(&|_| {});
    let head = serde_json::from_str::<serde_json::Value>(&head).unwrap()[0]["sha"]
        .as_str()
        .unwrap()
        .to_owned();
    let open = item(&|item| {
        item["state"] = "opened".into();
        item["detailed_merge_status"] = "mergeable".into();
    });
    let auto = item(&|item| {
        item["state"] = "opened".into();
        item["merge_when_pipeline_succeeds"] = true.into();
    });
    let closed = item(&|item| item["state"] = "closed".into());
    let link = GlabQueue {
        answers: std::sync::Mutex::new(
            [
                // Merged, but the read after it named nothing.
                open.clone(),
                "✓ Merged!".to_owned(),
                "[]".to_owned(),
                // Asked again: merged at the head, nothing written.
                MERGED.to_owned(),
                // Only auto-merge set.
                open,
                String::new(),
                auto,
                // Closed before anything was written.
                closed,
            ]
            .into(),
        ),
        merges: Default::default(),
    };
    let merge = || {
        crate::code_host::HeadMerge::merge(
            crate::code_host::CodeHost::merge(host.unit()).unwrap(),
            &link,
            &place,
            21,
            Some(hide_node_link::change_request::PrMergeMethod::Merge),
            &head,
        )
    };
    let mut runtime = pr_runtime(vec![pull_request(
        2,
        "open-work",
        PullRequestBadge::Open,
        None,
    )]);
    let generation = |runtime: &Runtime| runtime.github_generations.get("/repo").copied();
    // Ingests `answer` for a merge in flight and says whether the list and
    // the card were read again.
    let mut ingest = |answer| {
        let slot = runtime.pr_card_slot("w", 2);
        slot.failed = Vec::new();
        slot.write = Some(crate::model::PrWriteSnapshot {
            action: PrWriteAction::Merge,
            head: head.clone(),
            method: Some(hide_node_link::change_request::PrMergeMethod::Merge),
            phase: WritePhase::Working,
            reason: None,
        });
        let before = generation(&runtime);
        runtime.ingest_pr_write("w", 2, None, "/repo", answer);
        let write = card(&runtime, 2).write.unwrap();
        // No worker: a card read that started ends at once, naming its parts.
        let read_again = generation(&runtime) != before || !card(&runtime, 2).failed.is_empty();
        (write.phase, write.reason, read_again)
    };
    assert_eq!(
        ingest(merge()),
        (WritePhase::Failed, Some(PrWriteFailure::Unreachable), true)
    );
    assert_eq!(ingest(merge()), (WritePhase::Done, None, true));
    assert_eq!(
        ingest(merge()),
        (WritePhase::Failed, Some(PrWriteFailure::AutoMerge), true)
    );
    assert_eq!(
        ingest(merge()),
        (
            WritePhase::Failed,
            Some(PrWriteFailure::NotMergeable),
            false
        )
    );
    assert_eq!(
        link.merges.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "one merge line for the lost answer and one for auto-merge"
    );
}

/// A changed file is read of a pull request the list holds, from the
/// repository that pull request names and on the core's own machine.
#[test]
fn a_changed_file_is_read_of_a_listed_pull_request_from_its_own_repository() {
    let runtime = pr_runtime(vec![pull_request(
        8,
        "bot/bump",
        PullRequestBadge::Open,
        None,
    )]);
    let prepared = runtime
        .prepare_pr_file("w", 8, HEAD, "src/a.rs")
        .expect("a listed pull request");
    assert_eq!(prepared.host.key(), "github");
    assert_eq!(prepared.repository.path, "acme/project");
    assert_eq!((prepared.number, prepared.head.as_str()), (8, HEAD));
    assert!(runtime.prepare_pr_file("w", 9, HEAD, "src/a.rs").is_err());
    assert!(runtime.prepare_pr_file("x", 8, HEAD, "src/a.rs").is_err());
}

/// GitHub's node, answering each file of a pull request as `files` holds it.
struct FilesNode(serde_json::Value);

impl crate::node_access::NodeLink for FilesNode {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        _timeout: std::time::Duration,
    ) -> Result<crate::node_access::LinkAnswer, hide_node_link::LinkError> {
        let hide_node_link::protocol::Call::Gh { args, .. } = call else {
            panic!("only gh is asked");
        };
        let (_, file) = self
            .0
            .as_object()
            .unwrap()
            .iter()
            .find(|(path, _)| args[2].contains(&format!("{path:?}")))
            .expect("a file this test answers");
        let stdout = serde_json::json!({"head": HEAD, "full": true, "file": file}).to_string();
        Ok(
            serde_json::to_value(hide_node_link::gh::GhAnswer::Output { stdout })
                .unwrap()
                .into(),
        )
    }
}

/// Past the size of a whole pull request GitHub answers a text file as it
/// answers a binary one, no count and no patch: `types/file.cljc` is its
/// answer for penpot/penpot#14001 on 2026-12-25, whose card counted +201
/// -276. The card's count tells them apart, for a renamed file too.
#[test]
fn a_file_whose_counted_lines_the_host_does_not_send_is_left_out_and_never_a_binary() {
    use crate::code_host::ChangedLines;
    let mut runtime = pr_runtime(vec![pull_request(
        8,
        "bot/bump",
        PullRequestBadge::Open,
        None,
    )]);
    let bare = |status: &str, previous: Option<&str>| {
        serde_json::json!({
            "status": status, "previous_filename": previous, "changes": 0, "patch": null,
            "sha": "eab7228a1826d139d29eccd78ea35fdad47bed17",
        })
    };
    runtime.use_own_node(std::sync::Arc::new(FilesNode(serde_json::json!({
        "types/file.cljc": bare("modified", None),
        "types/moved.cljc": bare("renamed", Some("types/old.cljc")),
        "images/logo.png": bare("modified", None),
    }))));
    assert!(runtime.dispatch_json(&event(
        "pr_card_read",
        serde_json::json!({"workspace_id": "w", "pr_number": 8}),
    )));
    let counted = |path: &str, additions: u32, deletions: u32| crate::model::PrCardFile {
        path: path.into(),
        additions,
        deletions,
        generated: false,
    };
    runtime.ingest_pr_card(
        "w",
        8,
        Ok(crate::code_host::CardRead {
            head: Some(HEAD.into()),
            files: Some(vec![
                counted("types/file.cljc", 201, 276),
                counted("types/moved.cljc", 3, 0),
                counted("images/logo.png", 0, 0),
            ]),
            files_total: 3,
            ..Default::default()
        }),
    );
    let lines = |path: &str| {
        let prepared = runtime.prepare_pr_file("w", 8, HEAD, path).unwrap();
        prepared.read().unwrap().lines
    };
    assert_eq!(lines("types/file.cljc"), ChangedLines::LeftOut);
    assert_eq!(lines("types/moved.cljc"), ChangedLines::LeftOut);
    assert_eq!(lines("images/logo.png"), ChangedLines::Binary);
}
