use super::*;

fn memory_open(workspace: Option<&str>) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "kind": "memory_open",
        "payload": {"workspace_id": workspace},
    }))
    .expect("memory open event")
}

/// The 제안 tab opens and closes with the Memory tab, since the Hide AI
/// tool is one tool (PRD hide-ai-suggestions D-01), and rides its own delta
/// revision: a reader that has it is not sent it again.
#[test]
fn the_suggestions_section_opens_and_closes_with_the_hide_ai_tool() {
    let mut runtime = runtime();
    runtime.ingest_session(Ok(context_payload()));
    let workspace = runtime.snapshot.navigator.workspaces[0].id.clone();
    let before = runtime.snapshot_delta_payload(0);
    assert!(
        before.suggestions.is_none(),
        "absent until the tool opens a Project"
    );

    assert!(runtime.dispatch_json(&memory_open(Some(&workspace))));
    let opened = runtime.snapshot_delta_payload(before.revision);
    let project = opened
        .suggestions
        .as_ref()
        .and_then(|section| section.project.as_ref())
        .expect("the opened Project's tab");
    assert_eq!(project.workspace_id, workspace);
    assert!(project.loading, "nothing read yet");

    let again = runtime.snapshot_delta_payload(opened.revision);
    assert!(
        again.suggestions.is_none(),
        "an unchanged section is not sent again"
    );

    assert!(runtime.dispatch_json(&memory_open(None)));
    let closed = runtime.snapshot_delta_payload(opened.revision);
    let section = closed.suggestions.expect("the closed section is sent");
    assert!(section.project.is_none());
}

fn event(kind: &str, payload: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "kind": kind,
        "payload": payload,
    }))
    .expect("event")
}

fn opened_project(runtime: &mut Runtime) -> (String, String) {
    runtime.ingest_session(Ok(context_payload()));
    let workspace = &runtime.snapshot.navigator.workspaces[0];
    let opened = (workspace.id.clone(), workspace.path.clone());
    runtime.dispatch_json(&memory_open(Some(&opened.0)));
    opened
}

fn tab(runtime: &mut Runtime) -> crate::model::ProjectSuggestionsSnapshot {
    let delta = runtime.snapshot_delta_payload(0);
    delta
        .suggestions
        .and_then(|section| section.project.clone())
        .expect("the opened Project's tab")
}

/// What the worker reads is shown with what only the lock knows laid on
/// it: Hide AI's readiness, GitHub's answer, the switches that cannot
/// record here and the `GitHub 연결 필요` hold (B5, B18, B19).
#[test]
fn the_tab_shows_the_workers_read_with_hide_ai_and_github_laid_on_it() {
    use crate::model::{
        SignalUnavailable, SuggestionGroup, SuggestionHold, SuggestionRowSnapshot,
        SuggestionSettingsSnapshot, SuggestionSignalSnapshot, SuggestionSource, SuggestionState,
        SuggestionsAi, SuggestionsGithub,
    };
    use crate::suggestions::ledger::Signal;
    use crate::suggestions::notebook::Outcome;
    let mut runtime = runtime();
    let (workspace, root) = opened_project(&mut runtime);
    // A document fix is offered only in a git repository (B16).
    runtime.snapshot.navigator.workspaces[0].is_git = true;
    let row = |id: &str, outcome| SuggestionRowSnapshot {
        id: id.into(),
        source: SuggestionSource::Notebook,
        group: SuggestionGroup::Choose,
        state: SuggestionState::New,
        discomfort: None,
        cause: None,
        fix: None,
        plan: None,
        outcome,
        basis: None,
        auto: false,
        hold: None,
        returned_after_skip: false,
        escalated: None,
        evidence: Vec::new(),
        sessions: 0,
        attempt: None,
        watch: None,
        local: None,
        evidence_unconfirmed: false,
        cards: Vec::new(),
    };
    runtime.ingest_suggestions_read(
        workspace.clone(),
        crate::model::ProjectSuggestionsSnapshot {
            workspace_id: workspace.clone(),
            enabled: true,
            settings: SuggestionSettingsSnapshot {
                signals: Signal::ALL
                    .into_iter()
                    .map(|signal| SuggestionSignalSnapshot {
                        signal,
                        enabled: true,
                        unavailable: None,
                    })
                    .collect(),
                ..Default::default()
            },
            rows: vec![row("s1", Outcome::Pr), row("s2", Outcome::Issue)],
            ..Default::default()
        },
    );
    let read = tab(&mut runtime);
    assert_eq!(
        read.ai,
        SuggestionsAi::NotReady,
        "no Hide AI choice read yet"
    );
    assert_eq!(read.github, SuggestionsGithub::Connected);
    assert_eq!(read.counts.suggestions, 2);
    assert!(read.rows.iter().all(|row| row.hold.is_none()));

    runtime.ai_settings = Some(hide_ai::AiSettings {
        runs_on: hide_ai::ProviderId::CODEX.into(),
        chosen: true,
        enabled: true,
        ..hide_ai::AiSettings::default()
    });
    runtime
        .github
        .projects
        .push(crate::model::GithubProjectSnapshot {
            root_path: root,
            status: crate::model::GithubStatusSnapshot {
                failure_category: Some(hide_node_link::gh::GithubFailureCategory::NoGithubRemote),
                ..Default::default()
            },
            ..Default::default()
        });
    let read = tab(&mut runtime);
    assert_eq!(read.ai, SuggestionsAi::Ready);
    assert_eq!(read.github, SuggestionsGithub::Missing);
    let holds = read
        .rows
        .iter()
        .map(|row| (row.id.as_str(), row.hold))
        .collect::<Vec<_>>();
    assert_eq!(
        holds,
        [("s1", None), ("s2", Some(SuggestionHold::GithubNeeded)),],
        "a document fix lands on a local branch, so only an issue needs GitHub"
    );
    let unavailable = read
        .settings
        .signals
        .iter()
        .map(|signal| (signal.signal, signal.unavailable))
        .collect::<Vec<_>>();
    assert_eq!(
        unavailable,
        [
            (Signal::FailedTool, None),
            (Signal::AgentWait, None),
            (Signal::Correction, Some(SignalUnavailable::MemoryOff)),
            (Signal::LabelMissed, None),
            (Signal::Improvement, None),
            (Signal::CheckFailed, Some(SignalUnavailable::NoGithub)),
            (Signal::ChangeRequest, Some(SignalUnavailable::NoGithub)),
            (Signal::RepeatedRequest, Some(SignalUnavailable::MemoryOff)),
            (Signal::MemoryIgnored, Some(SignalUnavailable::MemoryOff)),
        ]
    );

    // B27: with the turn-end analysis off, 개선할 점 says why it records
    // nothing, and so it does with Hide AI off.
    let changes: [fn(&mut hide_ai::AiSettings); 2] = [
        |settings| settings.agent_summary = false,
        |settings| {
            settings.agent_summary = true;
            settings.enabled = false;
        },
    ];
    for change in changes {
        let mut settings = runtime.ai_settings.clone().unwrap();
        change(&mut settings);
        runtime.ai_settings = Some(settings);
        let read = tab(&mut runtime);
        let improvement = read
            .settings
            .signals
            .iter()
            .find(|signal| signal.signal == Signal::Improvement)
            .unwrap();
        assert_eq!(
            improvement.unavailable,
            Some(SignalUnavailable::AnalysisOff)
        );
    }
}

/// Each screen event becomes one command to the worker, and a settings
/// event naming two settings is refused whole.
#[test]
fn each_suggestion_event_hands_the_worker_one_command() {
    use crate::suggestions::ledger::SignalGroup;
    use crate::suggestions::notebook::LineId;
    use crate::suggestions::policy::Quantity;
    use crate::suggestions::worker::{Command, LineAction, SettingsChange, SuggestionClient};
    let mut runtime = runtime();
    let (client, commands) = SuggestionClient::for_test();
    runtime.suggestions_work.client = Some(client);
    let (workspace, root) = opened_project(&mut runtime);
    match commands.try_recv() {
        Ok(Command::Open {
            workspace_id,
            project,
        }) => {
            assert_eq!(workspace_id, workspace);
            assert_eq!(project.path, root);
        }
        _ => panic!("the tool's Project is opened on the worker"),
    }

    runtime.dispatch_json(&event(
        "suggestion_action",
        serde_json::json!({"workspace_id": workspace, "id": "s3", "action": "dismiss"}),
    ));
    assert!(matches!(
        commands.try_recv(),
        Ok(Command::Action {
            line: LineId(3),
            action: LineAction::Dismiss,
            ..
        })
    ));
    for (name, expected) in [("apply", LineAction::Apply), ("retry", LineAction::Retry)] {
        runtime.dispatch_json(&event(
            "suggestion_action",
            serde_json::json!({"workspace_id": workspace, "id": "s3", "action": name}),
        ));
        match commands.try_recv() {
            Ok(Command::Action {
                line: LineId(3),
                action,
                ..
            }) => assert_eq!(action, expected),
            _ => panic!("{name} reaches the worker"),
        }
    }

    runtime.dispatch_json(&event(
        "suggestion_settings",
        serde_json::json!({"workspace_id": workspace, "quantity": "many"}),
    ));
    assert!(matches!(
        commands.try_recv(),
        Ok(Command::Settings {
            change: SettingsChange::Quantity(Quantity::Many),
            ..
        })
    ));
    runtime.dispatch_json(&event(
        "suggestion_settings",
        serde_json::json!({"workspace_id": workspace, "quantity": "few", "suggestions_enabled": false}),
    ));
    assert!(commands.try_recv().is_err(), "two settings in one event");
    runtime.dispatch_json(&event(
        "suggestion_settings",
        serde_json::json!({"workspace_id": workspace, "signal_group": {"group": "github", "enabled": false}}),
    ));
    assert!(matches!(
        commands.try_recv(),
        Ok(Command::Settings {
            change: SettingsChange::SignalGroup(SignalGroup::Github, false),
            ..
        })
    ));
    runtime.dispatch_json(&event(
        "suggestion_settings",
        serde_json::json!({"workspace_id": workspace, "signal": {"signal": "agent_wait", "enabled": false}}),
    ));
    assert!(
        commands.try_recv().is_err(),
        "one signal alone is not a setting; its place is"
    );

    runtime.dispatch_json(&event(
        "hide_ai_switch",
        serde_json::json!({"workspace_id": workspace, "on": false}),
    ));
    assert!(matches!(
        commands.try_recv(),
        Ok(Command::Settings {
            change: SettingsChange::HideAiOff,
            ..
        })
    ));

    runtime.dispatch_json(&event("suggestions_intro_seen", serde_json::json!({})));
    assert!(matches!(commands.try_recv(), Ok(Command::IntroSeen)));
    runtime.dispatch_json(&event(
        "hide_ai_wake",
        serde_json::json!({"cause": "unlock"}),
    ));
    assert!(matches!(commands.try_recv(), Ok(Command::Wake)));

    runtime.dispatch_json(&memory_open(None));
    assert!(matches!(commands.try_recv(), Ok(Command::Close)));
}

/// What GitHub's reads say went wrong in a Project's pull requests reaches
/// the worker once (B4, D-19): each check an open pull request failed, on
/// the head it failed on, and one that merged after a review asked for
/// changes.
#[test]
fn a_failed_check_and_a_merge_after_changes_are_handed_on_once() {
    use crate::model::{GithubProjectSnapshot, PrFailedCheck, PullRequestSnapshot, ReviewDecision};
    use crate::suggestions::ledger::Signal;
    use crate::suggestions::worker::{Command, SuggestionClient};
    let mut runtime = runtime();
    let (client, commands) = SuggestionClient::for_test();
    runtime.suggestions_work.client = Some(client);
    let pr = |number: u32| {
        let mut pr = PullRequestSnapshot {
            reference: None,
            closing_issues: Vec::new(),
            title: format!("Pull request {number}"),
            checks: crate::model::PullRequestChecks::Failed,
            number,
            head_branch: format!("work-{number}"),
            base_branch: "main".into(),
            url: format!("https://github.com/acme/app/pull/{number}"),
            badge: crate::model::PullRequestBadge::Open,
            review: None,
            is_draft: false,
            merged_at_unix_ms: None,
            updated_at_unix_ms: None,
            created_at_unix_ms: None,
            closed_at_unix_ms: None,
            head_oid: Some(format!("{number:040x}")),
            cross_repository: false,
            work: Default::default(),
        };
        pr.work.failed_checks = vec![PrFailedCheck {
            name: Some("verify".into()),
            url: None,
        }];
        pr
    };
    let mut reviewed = pr(8);
    reviewed.work.failed_checks.clear();
    reviewed.review = Some(ReviewDecision::ChangesRequested);
    runtime.github.projects = vec![GithubProjectSnapshot {
        root_path: "/repo".into(),
        pull_requests: vec![pr(7), reviewed.clone()],
        ..Default::default()
    }];
    let sent = |commands: &std::sync::mpsc::Receiver<Command>| match commands.try_recv() {
        Ok(Command::Observe { project, facts }) => {
            assert_eq!(project.path, "/repo");
            facts
                .into_iter()
                .map(|fact| {
                    (
                        fact.signal,
                        fact.tag,
                        fact.pr.map(|pr| pr.number),
                        fact.head,
                    )
                })
                .collect::<Vec<_>>()
        }
        _ => Vec::new(),
    };
    runtime.feed_suggestion_prs();
    assert_eq!(
        sent(&commands),
        [(
            Signal::CheckFailed,
            "verify".to_owned(),
            Some(7),
            Some(format!("{:040x}", 7))
        )]
    );
    runtime.feed_suggestion_prs();
    assert!(
        sent(&commands).is_empty(),
        "the same read sends nothing again"
    );
    runtime.github.projects[0].pull_requests[0].head_oid = Some(format!("{:040x}", 70));
    runtime.feed_suggestion_prs();
    assert_eq!(
        sent(&commands),
        [(
            Signal::CheckFailed,
            "verify".to_owned(),
            Some(7),
            Some(format!("{:040x}", 70))
        )],
        "the same check failing on a new head is sent again"
    );

    reviewed.merged_at_unix_ms = Some(1_000);
    reviewed.review = None;
    runtime.github.projects[0].pull_requests[1] = reviewed;
    runtime.feed_suggestion_prs();
    assert_eq!(
        sent(&commands),
        [(
            Signal::ChangeRequest,
            "changes_requested".to_owned(),
            Some(8),
            Some(format!("{:040x}", 8))
        )]
    );
}

/// A press on a Memory row (`m3`) is Memory's own action on that card
/// (D-02): apply promotes it, and nothing reaches the notebook's worker.
#[test]
fn a_press_on_a_memory_row_is_memorys_own_action() {
    use crate::suggestions::worker::SuggestionClient;
    let mut runtime = runtime();
    let (client, commands) = SuggestionClient::for_test();
    runtime.suggestions_work.client = Some(client);
    let (workspace, _) = opened_project(&mut runtime);
    while commands.try_recv().is_ok() {}
    runtime.dispatch_json(&event(
        "suggestion_action",
        serde_json::json!({"workspace_id": workspace, "id": "m3", "action": "apply"}),
    ));
    assert!(commands.try_recv().is_err(), "not a notebook line");
    let memory = runtime
        .snapshot
        .memory
        .as_ref()
        .and_then(|memory| memory.project.as_ref())
        .expect("the opened Project's Memory");
    assert_eq!(
        memory.action_failure.or(memory.pending_action),
        Some(crate::model::MemoryAction::Promote),
        "Memory took the promotion, here refused for want of its writer"
    );
}

/// B11: an attempt whose branch has a pull request in the PR catalog is
/// handed to the worker as open, once, with its home's facts kept for the
/// Needs You turn.
#[test]
fn a_followed_attempt_follows_its_branchs_pull_request() {
    use crate::model::{
        GithubProjectSnapshot, PullRequestBadge, PullRequestChecks, PullRequestSnapshot,
    };
    use crate::suggestions::apply::FollowedAttempt;
    use crate::suggestions::lifecycle::{AttemptMove, AttemptPhase};
    use crate::suggestions::notebook::{LineId, Outcome};
    use crate::suggestions::store::ProjectLocation;
    use crate::suggestions::worker::{Command, SuggestionClient};
    let mut runtime = runtime();
    let (client, commands) = SuggestionClient::for_test();
    runtime.suggestions_work.client = Some(client);
    let started = crate::runtime::unix_milliseconds();
    runtime.github.projects = vec![GithubProjectSnapshot {
        root_path: "/repo".into(),
        pull_requests: vec![PullRequestSnapshot {
            reference: None,
            closing_issues: Vec::new(),
            title: "Fix the check".into(),
            checks: PullRequestChecks::Passing,
            number: 31,
            head_branch: "hide-suggestion-s2-x".into(),
            base_branch: "main".into(),
            url: "https://github.com/acme/app/pull/31".into(),
            badge: PullRequestBadge::Open,
            review: None,
            is_draft: false,
            merged_at_unix_ms: None,
            updated_at_unix_ms: None,
            created_at_unix_ms: Some(started),
            closed_at_unix_ms: None,
            head_oid: None,
            cross_repository: false,
            work: Default::default(),
        }],
        ..Default::default()
    }];
    let attempt = FollowedAttempt {
        project_id: "p".into(),
        location: ProjectLocation {
            node: runtime.node.as_str().to_owned(),
            path: "/repo".into(),
        },
        line: LineId(2),
        started_at_unix_ms: started,
        outcome: Outcome::Pr,
        phase: AttemptPhase::Working,
        branch: "hide-suggestion-s2-x".into(),
        agent_id: Some("agent-2".into()),
        repository: Some("acme/app".into()),
        pr: None,
        issue_url: None,
        issue_title: None,
        issue_since: None,
        reviewed: false,
        purpose: crate::suggestions::lifecycle::AttemptPurpose::Pr,
        branch_facts: None,
        failure: None,
    };
    runtime.follow_suggestion_attempts(vec![attempt], Vec::new(), 0);
    match commands.try_recv() {
        Ok(Command::Attempted {
            line,
            started_at_unix_ms,
            change: AttemptMove::PrOpen(pr),
            ..
        }) => {
            assert_eq!((line, started_at_unix_ms), (LineId(2), started));
            assert_eq!(pr.number, 31);
        }
        _ => panic!("the open pull request is handed on"),
    }
    let home = runtime
        .suggestions_work
        .apply
        .home_attempt("agent-2")
        .expect("the home's facts");
    assert_eq!(home.pull.map(|pull| pull.number), Some(31));
    runtime.track_suggestion_attempts();
    assert!(
        commands.try_recv().is_err(),
        "the same answer moves nothing again"
    );
}

/// B14: an issue attempt Hide never heard back from (it quit while `gh`
/// created) is looked for, never made again: found, it opens; not found, it
/// fails and `다시 시도` is offered. A retry looks again since the first try
/// before it creates, so a create whose answer was lost makes no second
/// issue.
#[test]
fn an_issue_whose_create_went_unanswered_is_found_before_another_is_made() {
    use super::backlog::FakeGh;
    use crate::suggestions::apply::{ApplyBrief, ApplyOrder, FollowedAttempt};
    use crate::suggestions::ledger::Signal;
    use crate::suggestions::lifecycle::{AttemptMove, AttemptPhase};
    use crate::suggestions::notebook::{LineId, Outcome};
    use crate::suggestions::store::ProjectLocation;
    use crate::suggestions::worker::{Command, SuggestionClient};
    let gh = FakeGh::new();
    let mut runtime = runtime();
    runtime.own_node = gh.clone();
    let (client, commands) = SuggestionClient::for_test();
    runtime.suggestions_work.client = Some(client);
    let location = ProjectLocation {
        node: runtime.node.as_str().to_owned(),
        path: "/repo".into(),
    };
    let shared = SharedRuntime::new(runtime);
    shared
        .lock()
        .unwrap()
        .install_worker_context(shared.weak(), ChangeNotifier::noop());
    let title = "CI check `verify` keeps failing";
    let started = crate::runtime::unix_milliseconds() - 5 * 60_000;
    let unanswered = |line: u64| FollowedAttempt {
        project_id: "p".into(),
        location: location.clone(),
        line: LineId(line),
        started_at_unix_ms: started,
        outcome: Outcome::Issue,
        phase: AttemptPhase::Starting,
        branch: format!("hide-suggestion-s{line}-x"),
        agent_id: None,
        repository: None,
        pr: None,
        issue_url: None,
        issue_title: Some(title.into()),
        issue_since: None,
        reviewed: false,
        purpose: crate::suggestions::lifecycle::AttemptPurpose::Pr,
        branch_facts: None,
        failure: None,
    };
    let retry = |line: u64| ApplyOrder {
        project_id: "p".into(),
        location: location.clone(),
        line: LineId(line),
        started_at_unix_ms: started + 1,
        auto: false,
        outcome: Outcome::Issue,
        branch: format!("hide-suggestion-s{line}-x"),
        agent_name: format!("suggestion-apply-s{line}-x"),
        brief: ApplyBrief {
            basis: Some((Signal::CheckFailed, "verify".into())),
            records: 3,
            ..Default::default()
        },
        issue_title: Some(title.into()),
        issue_since: Some(started),
        purpose: crate::suggestions::lifecycle::AttemptPurpose::Pr,
        previous_agent: None,
    };
    let moved = |line: u64| loop {
        match commands.recv_timeout(Duration::from_secs(10)) {
            Ok(Command::Attempted {
                line: moved,
                change,
                ..
            }) if moved == LineId(line) => return change,
            Ok(_) => {}
            Err(_) => panic!("line {line}'s attempt moved"),
        }
    };
    let issue = |number: u32| AttemptMove::IssueOpen {
        url: format!("https://github.com/acme/project/issues/{number}"),
    };

    gh.reconcile.lock().unwrap().push((7, title.into(), true));
    shared
        .lock()
        .unwrap()
        .follow_suggestion_attempts(vec![unanswered(1)], Vec::new(), 0);
    assert_eq!(moved(1), issue(7), "the issue the lost create made");
    gh.reconcile.lock().unwrap().clear();
    shared
        .lock()
        .unwrap()
        .follow_suggestion_attempts(vec![unanswered(2)], Vec::new(), 0);
    assert_eq!(moved(2), AttemptMove::Failed("issue_failed".into()));

    gh.reconcile.lock().unwrap().push((7, title.into(), true));
    shared.lock().unwrap().start_suggestion_apply(retry(3));
    assert_eq!(moved(3), issue(7), "a retry adopts the earlier issue");
    assert!(
        gh.calls("issue create").is_empty(),
        "nothing was made again"
    );

    gh.reconcile.lock().unwrap().clear();
    shared.lock().unwrap().start_suggestion_apply(retry(4));
    assert_eq!(moved(4), issue(41), "none was found, so one is made");
    assert_eq!(
        *gh.create_repositories.lock().unwrap(),
        [Some("acme/project".to_owned())],
        "in the repository it looked in"
    );
}

/// B15: a watched line's pull request heads are asked about off the lock,
/// the merge commit once and then each head through GitHub's compare, and
/// the answers reach the worker. A pair already answered is not asked
/// again, and after a read fails the line waits before it is asked again.
#[test]
fn a_watched_line_asks_github_whether_each_head_has_the_merge() {
    use super::backlog::FakeGh;
    use crate::suggestions::ledger::PrRef;
    use crate::suggestions::notebook::LineId;
    use crate::suggestions::store::ProjectLocation;
    use crate::suggestions::watch::WatchedLine;
    use crate::suggestions::worker::{Command, SuggestionClient};
    use std::collections::{BTreeMap, BTreeSet};
    const MERGE: &str = "0123456789abcdef0123456789abcdef01234567";
    const WITH_FIX: &str = "1111111111111111111111111111111111111111";
    const WITHOUT_FIX: &str = "2222222222222222222222222222222222222222";
    const UNREAD: &str = "3333333333333333333333333333333333333333";
    let gh = FakeGh::new();
    gh.api.lock().unwrap().extend([
        ("repos/acme/app/pulls/12".to_owned(), format!("{MERGE}\n")),
        (
            format!("repos/acme/app/compare/{MERGE}...{WITH_FIX}"),
            "ahead\n".to_owned(),
        ),
        (
            format!("repos/acme/app/compare/{MERGE}...{WITHOUT_FIX}"),
            "diverged\n".to_owned(),
        ),
    ]);
    let mut runtime = runtime();
    runtime.own_node = gh.clone();
    let (client, commands) = SuggestionClient::for_test();
    runtime.suggestions_work.client = Some(client);
    let watched = |line: u64, merge_commit: Option<&str>, heads: &[&str]| WatchedLine {
        project_id: "p".into(),
        location: ProjectLocation {
            node: "local".into(),
            path: "/repo".into(),
        },
        line: LineId(line),
        merged_at_unix_ms: 1,
        base: Some("main".into()),
        holding: BTreeSet::new(),
        pr: Some(PrRef {
            number: 12,
            url: "https://github.com/acme/app/pull/12".into(),
        }),
        merge_commit: merge_commit.map(str::to_owned),
        heads: heads.iter().map(|head| (*head).to_owned()).collect(),
    };
    let shared = SharedRuntime::new(runtime);
    shared
        .lock()
        .unwrap()
        .install_worker_context(shared.weak(), ChangeNotifier::noop());
    let judged = |line: u64| loop {
        match commands.recv_timeout(Duration::from_secs(10)) {
            Ok(Command::HeadsJudged {
                line: judged,
                merge_commit,
                heads,
                ..
            }) if judged == LineId(line) => return (merge_commit, heads),
            Ok(_) => {}
            Err(_) => panic!("line {line}'s heads were judged"),
        }
    };
    let compares = || gh.calls("api --jq .status").len();

    shared.lock().unwrap().follow_suggestion_attempts(
        Vec::new(),
        vec![watched(3, None, &[WITH_FIX, WITHOUT_FIX, UNREAD])],
        0,
    );
    assert_eq!(
        judged(3),
        (
            MERGE.to_owned(),
            BTreeMap::from([(WITH_FIX.to_owned(), true), (WITHOUT_FIX.to_owned(), false)])
        ),
        "the heads read before the unread one are answered"
    );
    assert_eq!(gh.calls("api --jq .merge_commit_sha").len(), 1);
    assert_eq!(compares(), 3);

    shared.lock().unwrap().follow_suggestion_attempts(
        Vec::new(),
        vec![watched(3, Some(MERGE), &[UNREAD])],
        0,
    );
    assert_eq!(compares(), 3, "a line whose read failed waits");

    shared.lock().unwrap().follow_suggestion_attempts(
        Vec::new(),
        vec![watched(4, Some(MERGE), &[WITH_FIX])],
        0,
    );
    assert_eq!(
        judged(4),
        (
            MERGE.to_owned(),
            BTreeMap::from([(WITH_FIX.to_owned(), true)])
        ),
    );
    assert_eq!(compares(), 3, "an answered pair is not asked again");
    assert_eq!(gh.calls("api --jq .merge_commit_sha").len(), 1);
}

/// A day's run investigates only while Hide AI can (B19, D-49): with no
/// agent chosen or with the worker's gate shut, it groups by tag.
#[test]
fn a_run_investigates_only_while_hide_ai_can() {
    use crate::suggestions::analysis::StopFlag;
    use crate::suggestions::worker::{RunGate, RunPlan};
    let mut runtime = runtime();
    runtime.ingest_session(Ok(context_payload()));
    let runtime = Arc::new(Mutex::new(runtime));
    let factory = super::super::suggestions::analysis_factory(Arc::downgrade(&runtime));
    let stop = StopFlag::default();
    let chosen = |ai_ready| {
        factory(&RunPlan {
            project_id: "project",
            gate: RunGate {
                ai_ready,
                usage_ok: true,
                language: hide_ai::OutputLanguage::English,
            },
            stop: &stop,
        })
        .name()
    };
    assert_eq!(chosen(true), "tag_grouping", "no agent chosen");
    let settings = |provider: hide_ai::ProviderId| hide_ai::AiSettings {
        runs_on: provider.into(),
        chosen: true,
        enabled: true,
        ..hide_ai::AiSettings::default()
    };
    runtime.lock().unwrap().ai_settings = Some(settings(hide_ai::ProviderId::CLAUDE));
    assert_eq!(chosen(true), "investigation");
    assert_eq!(chosen(false), "tag_grouping", "the gate shut");
}

/// Runs git in `repo` and answers its trimmed stdout.
fn git_in(repo: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A Project whose agent left one commit on `hide-suggestion-s2-x`, read as
/// a ready line 2 by a runtime with a worker; with `remote`, its main follows
/// `origin/main` in a bare repository beside it.
struct ReadyBranch {
    _folder: tempfile::TempDir,
    repo: std::path::PathBuf,
    remote: std::path::PathBuf,
    tip: String,
    shared: SharedRuntime,
    commands: std::sync::mpsc::Receiver<crate::suggestions::worker::Command>,
    project: crate::suggestions::worker::ProjectRef,
    /// The ready attempt the worker follows, as it last said.
    attempt: crate::suggestions::apply::FollowedAttempt,
}

impl ReadyBranch {
    fn new(remote: bool) -> Self {
        use crate::suggestions::apply::FollowedAttempt;
        use crate::suggestions::lifecycle::{
            AttemptMove, AttemptPhase, AttemptPurpose, BranchSummary,
        };
        use crate::suggestions::notebook::{LineId, Outcome};
        use crate::suggestions::store::ProjectLocation;
        use crate::suggestions::worker::{ProjectRef, SuggestionClient};
        let folder = scratch_dir("hide-core-branch-merge-");
        let repo = folder.path().join("repo");
        let origin = folder.path().join("origin.git");
        std::fs::create_dir_all(&repo).unwrap();
        git_in(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("AGENTS.md"), "one\n").unwrap();
        git_in(&repo, &["add", "."]);
        git_in(&repo, &["commit", "-q", "-m", "first"]);
        if remote {
            git_in(
                folder.path(),
                &[
                    "init",
                    "-q",
                    "--bare",
                    "-b",
                    "main",
                    origin.to_str().unwrap(),
                ],
            );
            git_in(
                &repo,
                &["remote", "add", "origin", origin.to_str().unwrap()],
            );
            git_in(&repo, &["push", "-q", "-u", "origin", "main"]);
        }
        git_in(&repo, &["checkout", "-q", "-b", "hide-suggestion-s2-x"]);
        std::fs::write(repo.join("AGENTS.md"), "one\ntwo\n").unwrap();
        git_in(&repo, &["commit", "-q", "-am", "fix the docs"]);
        let tip = git_in(&repo, &["rev-parse", "HEAD"]);
        git_in(&repo, &["checkout", "-q", "main"]);
        let root = repo.to_string_lossy().into_owned();

        let mut runtime = runtime();
        let (client, commands) = SuggestionClient::for_test();
        runtime.suggestions_work.client = Some(client);
        let node = runtime.node.clone();
        let shared = SharedRuntime::new(runtime);
        shared
            .lock()
            .unwrap()
            .install_worker_context(shared.weak(), ChangeNotifier::noop());
        let mut attempt = FollowedAttempt {
            project_id: "p".into(),
            location: ProjectLocation {
                node: node.as_str().to_owned(),
                path: root.clone(),
            },
            line: LineId(2),
            started_at_unix_ms: 1,
            outcome: Outcome::Pr,
            phase: AttemptPhase::Ready,
            branch: "hide-suggestion-s2-x".into(),
            agent_id: None,
            repository: None,
            pr: None,
            issue_url: None,
            issue_title: None,
            issue_since: None,
            reviewed: false,
            purpose: AttemptPurpose::Branch,
            branch_facts: Some(BranchSummary {
                base: "main".into(),
                tip: "0".repeat(40),
                ahead: 0,
                files: Vec::new(),
                files_total: 0,
                added: 0,
                removed: 0,
            }),
            failure: None,
        };
        let mut fixture = Self {
            _folder: folder,
            repo,
            remote: origin,
            tip,
            shared,
            commands,
            project: ProjectRef { node, path: root },
            attempt: attempt.clone(),
        };
        fixture.shared.lock().unwrap().follow_suggestion_attempts(
            vec![attempt.clone()],
            Vec::new(),
            0,
        );
        let AttemptMove::Ready(facts) = fixture.moved() else {
            panic!("the branch read as ready");
        };
        assert_eq!((facts.tip.as_str(), facts.ahead), (fixture.tip.as_str(), 1));
        assert_eq!((facts.added, facts.removed, facts.files_total), (1, 0, 1));
        assert_eq!(facts.files[0].path, "AGENTS.md");
        attempt.branch_facts = Some(facts);
        fixture.follow(attempt);
        fixture
    }

    /// The worker's list of attempts, now holding `attempt`.
    fn follow(&mut self, attempt: crate::suggestions::apply::FollowedAttempt) {
        self.attempt = attempt.clone();
        self.shared
            .lock()
            .unwrap()
            .follow_suggestion_attempts(vec![attempt], Vec::new(), 0);
    }

    /// The remake's agent as the worker reports it: begun, then ready on the
    /// branch as it is now.
    fn remade(&mut self, started_at_unix_ms: u64) {
        use crate::suggestions::lifecycle::{AttemptPhase, AttemptPurpose};
        let mut attempt = self.attempt.clone();
        attempt.started_at_unix_ms = started_at_unix_ms;
        attempt.purpose = AttemptPurpose::Rebase;
        attempt.phase = AttemptPhase::Working;
        attempt.failure = None;
        self.follow(attempt.clone());
        let facts = attempt.branch_facts.as_mut().unwrap();
        facts.tip = self.git(&["rev-parse", "hide-suggestion-s2-x"]);
        attempt.phase = AttemptPhase::Ready;
        self.follow(attempt);
    }

    /// The actions the runtime handed the worker, until it is quiet.
    fn actions(
        &self,
    ) -> Vec<(
        crate::suggestions::notebook::LineId,
        crate::suggestions::worker::LineAction,
    )> {
        let mut actions = Vec::new();
        while let Ok(command) = self.commands.recv_timeout(Duration::from_millis(200)) {
            if let crate::suggestions::worker::Command::Action { line, action, .. } = command {
                actions.push((line, action));
            }
        }
        actions
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.repo, args)
    }

    /// The next move the runtime hands the worker for an attempt.
    fn moved(&self) -> crate::suggestions::lifecycle::AttemptMove {
        loop {
            match self.commands.recv_timeout(Duration::from_secs(30)) {
                Ok(crate::suggestions::worker::Command::Attempted { change, .. }) => {
                    return change;
                }
                Ok(_) => {}
                Err(_) => panic!("the attempt moved"),
            }
        }
    }

    /// Nothing reaches the worker for a while: a refused press.
    fn moves_nothing(&self) {
        assert!(
            !matches!(
                self.commands.recv_timeout(Duration::from_millis(200)),
                Ok(crate::suggestions::worker::Command::Attempted { .. })
            ),
            "a refused press hands the worker nothing"
        );
    }

    fn press(&self, decision: crate::runtime::suggestion_apply::BranchDecision) -> bool {
        self.shared
            .lock()
            .unwrap()
            .decide_suggestion_branch(&self.project, 2, decision)
    }

    /// Records what GitHub answers for the Project: `None` for no GitHub
    /// remote, or the base's push rule.
    fn github(&self, push: Option<crate::model::SuggestionBranchPush>) {
        let mut runtime = self.shared.lock().unwrap();
        match push {
            None => runtime
                .github
                .projects
                .push(crate::model::GithubProjectSnapshot {
                    root_path: self.project.path.clone(),
                    status: crate::model::GithubStatusSnapshot {
                        failure_category: Some(
                            hide_node_link::gh::GithubFailureCategory::NoGithubRemote,
                        ),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            Some(push) => {
                let (node, root) = (self.project.node.clone(), self.project.path.clone());
                runtime.answer_base_push_for_test(&node, &root, "main", push);
            }
        }
    }

    fn merged_commit(&self) -> String {
        match self.moved() {
            crate::suggestions::lifecycle::AttemptMove::Merged {
                pr: None,
                base: Some(base),
                merge_commit: Some(commit),
                ..
            } => {
                assert_eq!(base, "main");
                commit
            }
            other => panic!("merged, not {other:?}"),
        }
    }
}

/// PRD hide-ai-branch-first-apply B3, B6, B13: a ready branch is read from
/// the repository itself on the Project's node, and `main에 합치기` merges it
/// into its base there: the base holds the branch's commit, the branch is
/// kept, and nothing is pushed. A Project whose GitHub is connected, or not
/// known to be missing, is refused the local merge and keeps both.
#[test]
fn a_ready_branch_is_read_from_git_and_merged_into_its_base_only_without_github() {
    use crate::runtime::suggestion_apply::BranchDecision;
    let fixture = ReadyBranch::new(false);
    let main = fixture.git(&["rev-parse", "main"]);
    assert!(
        !fixture.press(BranchDecision::Merge),
        "GitHub not known to be missing"
    );
    fixture.moves_nothing();
    assert!(
        !fixture.press(BranchDecision::MergePush),
        "a push needs GitHub to say the base takes one"
    );
    fixture.moves_nothing();
    assert_eq!(
        fixture.git(&["rev-parse", "main"]),
        main,
        "main is left as it was"
    );

    fixture.github(None);
    assert!(
        !fixture.press(BranchDecision::MergePush),
        "nothing to push to without GitHub"
    );
    fixture.moves_nothing();
    assert!(
        fixture.press(BranchDecision::Merge),
        "the local main is the real one"
    );
    assert_eq!(fixture.merged_commit(), fixture.tip, "a fast-forward");
    assert_eq!(
        fixture.git(&["rev-parse", "main"]),
        fixture.tip,
        "main holds the fix"
    );
    assert_eq!(
        std::fs::read_to_string(fixture.repo.join("AGENTS.md")).unwrap(),
        "one\ntwo\n",
        "and so does its folder"
    );
    assert_eq!(
        fixture.git(&["rev-parse", "hide-suggestion-s2-x"]),
        fixture.tip,
        "the branch stays"
    );
}

/// A GitHub Project's ready branch goes up by `{base}에 바로 올리기` only
/// while GitHub said its base takes a direct push; then the local main and
/// GitHub's are the same commit, and nothing is merged locally alone.
#[test]
fn a_github_projects_branch_is_pushed_only_while_its_base_takes_a_push() {
    use crate::model::SuggestionBranchPush;
    use crate::runtime::suggestion_apply::BranchDecision;
    let fixture = ReadyBranch::new(true);
    let main = fixture.git(&["rev-parse", "main"]);
    for (push, said) in [
        (SuggestionBranchPush::Unknown, "an unread rule"),
        (
            SuggestionBranchPush::PrOnly,
            "a base that takes pull requests only",
        ),
    ] {
        fixture.github(Some(push));
        assert!(!fixture.press(BranchDecision::MergePush), "{said}");
        fixture.moves_nothing();
    }
    fixture.github(Some(SuggestionBranchPush::Allowed));
    assert!(
        !fixture.press(BranchDecision::Merge),
        "never a local merge alone"
    );
    fixture.moves_nothing();
    assert_eq!(fixture.git(&["rev-parse", "main"]), main);

    assert!(fixture.press(BranchDecision::MergePush));
    assert_eq!(fixture.merged_commit(), fixture.tip);
    assert_eq!(fixture.git(&["rev-parse", "main"]), fixture.tip);
    assert_eq!(git_in(&fixture.remote, &["rev-parse", "main"]), fixture.tip);
    assert_eq!(
        fixture.git(&["rev-parse", "hide-suggestion-s2-x"]),
        fixture.tip,
        "the branch stays"
    );
}

/// A merge git could not finish answers the step it stopped at, not
/// `merge_failed`: here the operator's signing setting names a signing
/// program that is not there, and the merge commit cannot be signed. Nothing
/// moves, and the row reads why.
#[test]
fn a_merge_whose_signing_fails_is_refused_as_the_signing() {
    use crate::runtime::suggestion_apply::BranchDecision;
    use crate::suggestions::lifecycle::AttemptMove;
    if !hide_host::git_run::version().is_some_and(|version| version >= (2, 38)) {
        return;
    }
    let fixture = ReadyBranch::new(false);
    // The base moved on, so the merge needs a commit of its own.
    std::fs::write(fixture.repo.join("README.md"), "base\n").unwrap();
    fixture.git(&["add", "README.md"]);
    fixture.git(&["commit", "-q", "-m", "base moves"]);
    let main = fixture.git(&["rev-parse", "main"]);
    let missing = fixture.repo.join("no-such-signer");
    for (key, value) in [
        ("commit.gpgsign", "true"),
        ("gpg.format", "ssh"),
        ("gpg.ssh.program", missing.to_str().unwrap()),
        (
            "user.signingkey",
            "key::ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFixtureKeyThatSignsNothing",
        ),
    ] {
        git_in(&fixture.repo, &["config", key, value]);
    }
    fixture.github(None);
    assert!(fixture.press(BranchDecision::Merge));
    assert_eq!(
        fixture.moved(),
        AttemptMove::DecisionRefused("merge_sign_failed".into())
    );
    assert_eq!(fixture.git(&["rev-parse", "main"]), main);
}

/// A merge refused because the base moved under the branch and conflicts
/// with it is not left for the operator: Hide asks the worker to make the
/// branch again on the base (`다시 맞추기`) once, right after the refusal,
/// and main is left as it was (operator decision 2026-10-31).
#[test]
fn a_merge_that_conflicts_with_the_base_starts_the_remake_itself() {
    use crate::runtime::suggestion_apply::BranchDecision;
    use crate::suggestions::lifecycle::AttemptMove;
    use crate::suggestions::notebook::LineId;
    use crate::suggestions::worker::LineAction;
    let mut fixture = ReadyBranch::new(false);
    std::fs::write(fixture.repo.join("AGENTS.md"), "one\nthree\n").unwrap();
    fixture.git(&["commit", "-q", "-am", "base moves the same line"]);
    let main = fixture.git(&["rev-parse", "main"]);
    fixture.github(None);
    assert!(fixture.press(BranchDecision::Merge));
    assert_eq!(
        fixture.moved(),
        AttemptMove::DecisionRefused("merge_conflict".into())
    );
    assert_eq!(fixture.actions(), [(LineId(2), LineAction::Rebase)]);
    assert_eq!(fixture.git(&["rev-parse", "main"]), main);

    // The remake makes the branch again on main, and the merge the operator
    // pressed is done once it is ready, with no second press.
    fixture.git(&["checkout", "-q", "hide-suggestion-s2-x"]);
    fixture.git(&["reset", "-q", "--hard", "main"]);
    std::fs::write(fixture.repo.join("AGENTS.md"), "one\nthree\ntwo\n").unwrap();
    fixture.git(&["commit", "-q", "-am", "fix the docs again"]);
    fixture.git(&["checkout", "-q", "main"]);
    fixture.remade(2);
    let remade = fixture.git(&["rev-parse", "hide-suggestion-s2-x"]);
    assert_eq!(
        fixture.merged_commit(),
        remade,
        "a fast-forward to the remake"
    );
    assert_eq!(fixture.git(&["rev-parse", "main"]), remade);
}

/// The merge done again after a remake is done once: when main moved under
/// the remade branch too, the refusal stays for the operator and no second
/// remake starts by itself.
#[test]
fn a_remade_branch_that_conflicts_again_waits_for_the_operator() {
    use crate::runtime::suggestion_apply::BranchDecision;
    use crate::suggestions::lifecycle::AttemptMove;
    let mut fixture = ReadyBranch::new(false);
    std::fs::write(fixture.repo.join("AGENTS.md"), "one\nthree\n").unwrap();
    fixture.git(&["commit", "-q", "-am", "base moves the same line"]);
    fixture.github(None);
    assert!(fixture.press(BranchDecision::Merge));
    assert_eq!(
        fixture.moved(),
        AttemptMove::DecisionRefused("merge_conflict".into())
    );
    assert_eq!(fixture.actions().len(), 1, "one remake");
    // The remake left the branch as it was, and main still conflicts.
    fixture.remade(2);
    assert_eq!(
        fixture.moved(),
        AttemptMove::DecisionRefused("merge_conflict".into())
    );
    assert!(fixture.actions().is_empty(), "no second remake");
    fixture.remade(3);
    fixture.moves_nothing();
}

/// `{base}에 바로 올리기` on a main with a commit GitHub does not have is
/// refused and counts it; `내 커밋을 브랜치로 옮기고 main 맞추기` then keeps
/// that commit on `local-main-<day>` and puts main on GitHub's, and the rows
/// on main read where it went.
#[test]
fn a_main_apart_from_github_is_synced_with_its_own_commit_kept_on_a_branch() {
    use crate::model::SuggestionBranchPush;
    use crate::runtime::suggestion_apply::BranchDecision;
    use crate::suggestions::lifecycle::AttemptMove;
    let fixture = ReadyBranch::new(true);
    std::fs::write(fixture.repo.join("LOCAL.md"), "mine\n").unwrap();
    fixture.git(&["add", "LOCAL.md"]);
    fixture.git(&["commit", "-q", "-m", "only here"]);
    let mine = fixture.git(&["rev-parse", "main"]);
    let github_main = git_in(&fixture.remote, &["rev-parse", "main"]);
    fixture.github(Some(SuggestionBranchPush::Allowed));
    assert!(fixture.press(BranchDecision::MergePush));
    assert_eq!(
        fixture.moved(),
        AttemptMove::DecisionRefused("push_base_ahead".into())
    );
    let note = |runtime: &Runtime| {
        runtime
            .base_notes(&fixture.project.node, &fixture.project.path)
            .remove("main")
            .unwrap_or_default()
    };
    assert_eq!(note(&fixture.shared.lock().unwrap()).unpushed, Some(1));
    assert_eq!(fixture.git(&["rev-parse", "main"]), mine, "nothing merged");

    // The press answers whether the tab changed; the move says it ran.
    fixture.press(BranchDecision::SyncBase);
    assert_eq!(fixture.moved(), AttemptMove::BaseSynced);
    assert_eq!(fixture.git(&["rev-parse", "main"]), github_main);
    let kept = format!(
        "local-main-{}",
        crate::runtime::branch_decision::sync_day(crate::runtime::unix_milliseconds())
    );
    assert_eq!(fixture.git(&["rev-parse", &kept]), mine);
    let note = note(&fixture.shared.lock().unwrap());
    assert_eq!(note.unpushed, None);
    assert_eq!(note.moved_to.as_deref(), Some(kept.as_str()));
    assert!(!fixture.repo.join("LOCAL.md").exists());
}

/// A Project whose folder is real, with one rule card the operator said in
/// two sessions and the check let through, so Memory offers it (`m1`), and
/// the 제안 tab opened on it: the runtime shared with its workers.
struct OfferedCard {
    runtime: Arc<Mutex<Runtime>>,
    workspace: String,
    database: std::path::PathBuf,
    project_id: String,
    _folder: tempfile::TempDir,
}

fn offered_card() -> OfferedCard {
    use hide_memory::{AnalysisBatch, Candidate, CandidateKind, CandidateRelation, MemoryStore};
    let folder = scratch_dir("hide-core-offered-card-");
    let root = hide_platform::fs::identity::canonical(folder.path())
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut runtime = runtime();
    runtime.ingest_session(Ok(crate::sidebar::owned_label_fixture(serde_json::json!({
        "agents": [{"pane_id":"w1:p1", "agent":"codex", "agent_status":"working",
                    "state_change_seq":10, "cwd":root}],
        "workspaces":[{"workspace_id":"w1","label":"Alpha"}],
        "tabs":[{"workspace_id":"w1","tab_id":"w1:t1","label":"1"}],
        "panes":[{"pane_id":"w1:p1","cwd":root}],
        "layouts":[{"workspace_id":"w1","tab_id":"w1:t1","zoomed":false,
                    "area":{"x":0,"y":0,"width":80,"height":24},"focused_pane_id":"w1:p1",
                    "panes":[{"pane_id":"w1:p1","rect":{"x":0,"y":0,"width":80,"height":24}}],
                    "splits":[]}]
    }))
    .unwrap()));
    // A document fix is offered only in a git repository (B16).
    runtime.snapshot.navigator.workspaces[0].is_git = true;
    let workspace = runtime.snapshot.navigator.workspaces[0].id.clone();
    let identity = crate::runtime::memory::project_identity(
        &hide_node::Local::of_process(),
        &crate::node::test_node(),
        &root,
    )
    .unwrap();
    let database = runtime.memory_database_path();
    let mut store = MemoryStore::open(&database).unwrap();
    store
        .ensure_project(&identity.id, &identity.root, crate::node::TEST_NODE)
        .unwrap();
    store.set_enabled(&identity.id, true, true).unwrap();
    let card = || Candidate {
        text: "Lint runs before tests".to_owned(),
        title: "Lint runs before tests".to_owned(),
        aliases: Vec::new(),
        kind: CandidateKind::Rule,
        confidence: 0.9,
        salience: 0.9,
        source_offsets: vec![1],
        human_offsets: vec![1],
        source_times: Default::default(),
        source_words: Default::default(),
        cited_paths: Vec::new(),
        relation: CandidateRelation::New,
    };
    let batch = |session: &str| AnalysisBatch {
        id: session.to_owned(),
        project_id: identity.id.clone(),
        provider: "codex".to_owned(),
        analysis_provider: "codex".to_owned(),
        session_id: session.to_owned(),
        content_hash: session.to_owned(),
        created_at_unix_ms: 1,
    };
    store.apply_candidates(&batch("s-1"), &[card()]).unwrap();
    let first = store.item_by_number(&identity.id, 1).unwrap().unwrap();
    store
        .apply_candidates(
            &batch("s-2"),
            &[Candidate {
                relation: CandidateRelation::Same {
                    target_id: first.id,
                },
                ..card()
            }],
        )
        .unwrap();
    store.mark_promotion_checked(&identity.id, 1, 1).unwrap();
    drop(store);
    let runtime = Arc::new(Mutex::new(runtime));
    runtime.lock().unwrap().install_worker_context(
        Arc::downgrade(&runtime),
        crate::handle::ChangeNotifier::noop(),
    );
    {
        let mut runtime = runtime.lock().unwrap();
        runtime.dispatch_json(&memory_open(Some(&workspace)));
        runtime.ingest_suggestions_read(
            workspace.clone(),
            crate::model::ProjectSuggestionsSnapshot {
                workspace_id: workspace.clone(),
                enabled: true,
                settings: crate::model::SuggestionSettingsSnapshot {
                    suggestions_enabled: true,
                    // Only a Project that asks first offers a card.
                    apply_mode: crate::suggestions::settings::ApplyMode::Confirm,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
    }
    let offered = OfferedCard {
        runtime,
        workspace,
        database,
        project_id: identity.id,
        _folder: folder,
    };
    wait_for("Memory to offer m1 in the 제안 tab", || {
        offered.rows().contains(&"m1".to_owned())
    });
    offered
}

impl OfferedCard {
    /// The rows the 제안 tab shows on the next delta.
    fn rows(&self) -> Vec<String> {
        tab(&mut self.runtime.lock().unwrap())
            .rows
            .into_iter()
            .map(|row| row.id)
            .collect()
    }

    fn skip(&self, id: &str) {
        self.runtime.lock().unwrap().dispatch_json(&event(
            "suggestion_action",
            serde_json::json!({"workspace_id": self.workspace, "id": id, "action": "dismiss"}),
        ));
    }

    fn dismissed(&self) -> bool {
        let store = hide_memory::MemoryStore::open_read_only(&self.database).unwrap();
        store
            .promotions(&self.project_id)
            .unwrap()
            .iter()
            .any(|(number, promotion)| {
                *number == 1 && promotion.state == hide_memory::PromotionState::Dismissed
            })
    }
}

/// The head switch turns Memory off by what Memory's store says of it, never
/// by what the screen had read: a Project on comes back with the switch, and
/// one the operator turned off by hand stays off after it.
#[test]
fn hide_ai_off_gives_memory_back_only_where_its_own_switch_was_on() {
    use crate::suggestions::worker::{Command, SettingsChange, SuggestionClient};
    for was_on in [true, false] {
        let offered = offered_card();
        hide_memory::MemoryStore::open(&offered.database)
            .unwrap()
            .set_enabled(&offered.project_id, was_on, was_on)
            .unwrap();
        let (client, commands) = SuggestionClient::for_test();
        {
            let mut runtime = offered.runtime.lock().unwrap();
            runtime.suggestions_work.client = Some(client);
            runtime.project_memory.row_on = !was_on;
            runtime.dispatch_json(&event(
                "hide_ai_switch",
                serde_json::json!({"workspace_id": offered.workspace, "on": false}),
            ));
        }
        wait_for("Memory's switch to be written", || {
            offered
                .runtime
                .lock()
                .unwrap()
                .project_memory
                .action
                .is_none()
        });
        let store = hide_memory::MemoryStore::open_read_only(&offered.database).unwrap();
        assert!(!store.project_enabled(&offered.project_id).unwrap());
        let changes: Vec<_> = commands
            .try_iter()
            .filter_map(|command| match command {
                Command::Settings { change, .. } => Some(change),
                _ => None,
            })
            .collect();
        let mut expected = vec![SettingsChange::HideAiOff];
        if was_on {
            expected.push(SettingsChange::MemoryWasOn {
                workspace_id: offered.workspace.clone(),
            });
        }
        assert_eq!(changes, expected);
    }
}

/// `넘어가기` on a Memory row takes it out of the tab once Memory wrote the
/// dismissal (PRD hide-ai-suggestions B29).
#[test]
fn skipping_a_memory_row_takes_it_out_of_the_tab() {
    let offered = offered_card();
    offered.skip("m1");
    wait_for("the dismissal to be written", || offered.dismissed());
    wait_for("m1 to leave the 제안 tab", || {
        !offered.rows().contains(&"m1".to_owned())
    });
}

/// The read after the dismissal finds the store held by another writer and
/// answers `database is locked`: the row leaves all the same.
#[test]
fn a_skip_takes_the_row_out_while_the_store_is_too_busy_to_read() {
    let offered = offered_card();
    let mut guard = offered.runtime.lock().unwrap();
    guard.dispatch_json(&event(
        "suggestion_action",
        serde_json::json!({"workspace_id": offered.workspace, "id": "m1", "action": "dismiss"}),
    ));
    // The writer wrote and waits for the lock this test holds to report.
    wait_for("the dismissal to be written", || offered.dismissed());
    let holder = rusqlite::Connection::open(&offered.database).unwrap();
    holder
        .execute_batch("PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT;")
        .unwrap();
    assert!(
        hide_memory::MemoryStore::open_read_only(&offered.database)
            .err()
            .is_some_and(|error| error.to_string().contains("database is locked")),
        "the store refuses a reader"
    );
    drop(guard);
    wait_for("m1 to leave the 제안 tab", || {
        !offered.rows().contains(&"m1".to_owned())
    });
    drop(holder);
}

impl OfferedCard {
    /// m1 as the 제안 tab draws it on the next delta.
    fn row(runtime: &mut Runtime) -> crate::model::SuggestionRowSnapshot {
        tab(runtime)
            .rows
            .into_iter()
            .find(|row| row.id == "m1")
            .expect("m1 stays in the 제안 tab")
    }

    fn press(&self, runtime: &mut Runtime) -> bool {
        runtime.dispatch_json(&event(
            "suggestion_action",
            serde_json::json!({"workspace_id": self.workspace, "id": "m1", "action": "apply"}),
        ))
    }
}

/// `문서 고치기` stayed on pressed rows for the tens of seconds a
/// promotion's agent took to start, so the operator pressed again
/// (2026-10-30). The row reads working from the press, before its write
/// has run; a start that ends without an agent is drawn failed on the row,
/// and the row never goes back to its button on the way.
#[test]
fn a_pressed_memory_row_reads_working_before_its_write_runs() {
    use crate::model::{SuggestionAttemptPhase, SuggestionGroup, SuggestionState};
    // This promotion uses the process-wide spawn lock, like the spawn fixtures.
    // Hold their turn until its worker has reported the failed start.
    let _turn = crate::coordination::SPAWN_TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let offered = offered_card();
    let ledger = scratch_dir("hide-core-press-ledger-");
    let (_worker, client) = crate::delivery::worker::Worker::spawn(
        Arc::downgrade(&offered.runtime),
        crate::handle::ChangeNotifier::noop(),
        ledger.path().join("ledger.sqlite3"),
    )
    .unwrap();
    let mut guard = offered.runtime.lock().unwrap();
    guard.install_delivery_client(client);
    assert!(offered.press(&mut guard));
    // The write waits for the lock this test holds: the store has nothing
    // of the press yet.
    let row = OfferedCard::row(&mut guard);
    assert_eq!(
        (row.group, row.state),
        (SuggestionGroup::Applying, SuggestionState::HideAiWorking)
    );
    assert_eq!(
        row.attempt.map(|attempt| attempt.phase),
        Some(SuggestionAttemptPhase::Working)
    );
    assert!(!offered.press(&mut guard), "a second press is the same one");
    drop(guard);
    // No engine serves this test, so the agent cannot start.
    wait_for("m1 to end failed on its row", || {
        let row = OfferedCard::row(&mut offered.runtime.lock().unwrap());
        assert_ne!(row.state, SuggestionState::New, "back at its button");
        row.attempt
            .is_some_and(|attempt| attempt.phase == SuggestionAttemptPhase::Failed)
    });
}

/// Memory runs one action at a time: a press behind another waits on its
/// row rather than being refused where the tab does not show it, and a
/// start Memory then refuses is drawn on the row with why.
#[test]
fn a_press_behind_another_memory_change_waits_and_a_refusal_shows_on_its_row() {
    use crate::model::{MemoryAction, SuggestionGroup, SuggestionState};
    let offered = offered_card();
    let mut guard = offered.runtime.lock().unwrap();
    guard.project_memory.action = Some((offered.workspace.clone(), MemoryAction::Recheck));
    assert!(offered.press(&mut guard));
    let row = OfferedCard::row(&mut guard);
    assert_eq!(
        row.state,
        SuggestionState::HideAiWorking,
        "waiting its turn"
    );
    // The change ahead ends; this test installed no delivery client, so
    // Hide cannot start the agent and Memory refuses the promotion.
    guard.project_memory.action = None;
    guard.run_row_presses();
    let row = OfferedCard::row(&mut guard);
    assert_eq!(
        (row.group, row.state),
        (SuggestionGroup::Choose, SuggestionState::MyTurn)
    );
    assert_eq!(
        row.attempt.and_then(|attempt| attempt.failure).as_deref(),
        Some("promotion_unavailable"),
        "a code the tab words"
    );
    assert_eq!(row.cause, None, "never the core's own sentence");
    // The refusal stays on the row; pressing it again asks again.
    assert!(offered.press(&mut guard));
}

/// A Project gitlab.com answered for is not read as GitHub connected: its
/// host keeps no issues and says nothing of how its base moves, so the tab
/// stays as it was before gitlab.com was read (no remote GitHub reads).
#[test]
fn a_project_gitlab_com_answered_for_is_not_github_connected() {
    use crate::model::SuggestionsGithub;
    let mut runtime = runtime();
    let (_, root) = opened_project(&mut runtime);
    let answered = |host: &dyn crate::code_host::CodeHost| crate::model::GithubProjectSnapshot {
        root_path: root.clone(),
        status: crate::model::GithubStatusSnapshot {
            available: true,
            last_success_at_unix_ms: Some(1),
            host: Some(crate::code_host::declaration(host)),
            ..Default::default()
        },
        ..Default::default()
    };
    runtime.github.projects = vec![answered(&crate::gitlab::host::GITLAB)];
    assert_eq!(
        runtime.suggestions_github(&runtime.node.clone(), &root),
        SuggestionsGithub::Missing
    );
    runtime.github.projects = vec![answered(&crate::github::host::GITHUB)];
    assert_eq!(
        runtime.suggestions_github(&runtime.node.clone(), &root),
        SuggestionsGithub::Connected
    );
}
