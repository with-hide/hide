//! A mission's and a node's title a person gives (with-hide/hide#3465) and
//! the issues a node names (with-hide/hide#3466): what `hide mission rename`
//! and the map's 이름 바꾸기 keep against a replan, and how a plan's issues
//! are placed, refused and drawn.

use super::missions::{command, conducting, read_as};
use super::*;
use crate::mission_issues::NodeIssue;
use serde_json::{Value, json};

fn plan(fix: &str) -> Value {
    json!({"op": "plan", "plan": {"title": "Billing", "nodes": [
        {"key": "cause", "title": "Find the cause", "kind": "research", "criteria": ["it works"]},
        {"key": "fix", "title": fix, "kind": "change", "criteria": ["it works"], "delivery": "pr", "depends_on": ["cause"]},
    ]}})
}

fn titles(runtime: &Runtime, key: &str) -> (String, Option<String>) {
    let view = runtime.mission_view_of("mission-1").unwrap();
    let node = view.nodes.iter().find(|node| node.key == key).unwrap();
    (node.title.clone(), node.planned_title.clone())
}

fn rename(runtime: &mut Runtime, pane: &str, rename: Value) -> Result<bool, String> {
    let mut op = json!({"op": "rename"});
    op.as_object_mut()
        .unwrap()
        .extend(rename.as_object().unwrap().clone());
    command(runtime, pane, op).map(|(_, changed)| changed)
}

#[test]
fn a_persons_title_stands_until_a_plan_gives_another_and_clear_goes_back() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan("Fix it")).unwrap();

    // The Conductor names the mission it conducts, or the one it names.
    assert!(
        rename(
            &mut runtime,
            "sender",
            json!({"node": "fix", "title": "  Retry the payment  "})
        )
        .unwrap()
    );
    assert_eq!(
        titles(&runtime, "fix"),
        ("Retry the payment".into(), Some("Fix it".into()))
    );
    assert!(
        rename(
            &mut runtime,
            "sender",
            json!({"mission": "mission-1", "title": "Payments"})
        )
        .unwrap()
    );
    let view = runtime.mission_view_of("mission-1").unwrap();
    assert_eq!(
        (view.title.as_str(), view.planned_title.as_deref()),
        ("Payments", Some("Billing"))
    );
    // The same name again changes nothing.
    assert!(
        !rename(
            &mut runtime,
            "sender",
            json!({"node": "fix", "title": "Retry the payment"})
        )
        .unwrap()
    );

    // A replan that repeats the plan's titles keeps both names.
    command(&mut runtime, "sender", plan("Fix it")).unwrap();
    assert_eq!(titles(&runtime, "fix").0, "Retry the payment");
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().title,
        "Payments"
    );
    // The record keeps them across a restart.
    let read = crate::missions::decode(
        &crate::missions::encode_mission(runtime.missions.book.get("mission-1").unwrap()).unwrap(),
    )
    .unwrap()
    .book
    .missions
    .remove(0);
    assert_eq!(read.title(), "Payments");
    assert_eq!(
        read.nodes().find(|node| node.key == "fix").unwrap().title(),
        "Retry the payment"
    );

    // A plan that gives the node another title is the later name and wins;
    // the mission's, which it repeats, stands.
    command(&mut runtime, "sender", plan("Fix the retry")).unwrap();
    assert_eq!(titles(&runtime, "fix"), ("Fix the retry".into(), None));
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().title,
        "Payments"
    );

    // `--clear`, and the plan's own title given, go back to the plan's.
    assert!(rename(&mut runtime, "sender", json!({"title": null})).unwrap());
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().planned_title,
        None
    );
    assert!(
        rename(
            &mut runtime,
            "sender",
            json!({"node": "cause", "title": "Look"})
        )
        .unwrap()
    );
    assert!(
        rename(
            &mut runtime,
            "sender",
            json!({"node": "cause", "title": "Find the cause"})
        )
        .unwrap()
    );
    assert_eq!(titles(&runtime, "cause"), ("Find the cause".into(), None));
}

#[test]
fn a_title_that_is_not_one_line_of_200_characters_a_node_not_planned_or_another_pane_is_refused() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan("Fix it")).unwrap();
    let long = "가".repeat(201);
    for (rename_, code) in [
        (
            json!({"node": "fix", "title": "   "}),
            "mission_title_invalid",
        ),
        (
            json!({"node": "fix", "title": "two\nlines"}),
            "mission_title_invalid",
        ),
        (
            json!({"node": "fix", "title": long}),
            "mission_title_invalid",
        ),
        (
            json!({"node": "gone", "title": "A"}),
            "mission_node_unknown",
        ),
        (
            json!({"mission": "mission-9", "title": "A"}),
            "mission_unknown",
        ),
    ] {
        assert_eq!(
            rename(&mut runtime, "sender", rename_.clone()).unwrap_err(),
            code,
            "{rename_}"
        );
    }
    // Only its Conductor names it from the command line; the operator's own
    // rename is the map's.
    assert_eq!(
        rename(
            &mut runtime,
            "recipient",
            json!({"mission": "mission-1", "title": "A"})
        )
        .unwrap_err(),
        "mission_not_conductor"
    );
    // 200 characters of any script is one title.
    assert!(
        rename(
            &mut runtime,
            "sender",
            json!({"node": "fix", "title": "가".repeat(200)})
        )
        .unwrap()
    );
    assert_eq!(titles(&runtime, "fix").0.chars().count(), 200);
}

#[test]
fn the_maps_rename_answers_on_its_status_and_counts_once_a_day() {
    use crate::model::RenamePhase;
    use crate::product_analytics::{Event, Feature};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let statistics = Arc::new(RecordedStatistics::default());
    runtime.install_product_analytics(statistics.clone());
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan("Fix it")).unwrap();
    statistics.take();
    let event = |runtime: &mut Runtime, request: &str, node: Option<&str>, title: Option<&str>| {
        runtime.mission_rename_event(
            serde_json::from_value(json!({
                "request_id": request, "mission": "mission-1", "node": node, "title": title,
            }))
            .unwrap(),
        );
        let status = runtime.snapshot.status.mission_rename.clone().unwrap();
        (status.request_id, status.phase, status.reason)
    };
    assert_eq!(
        event(&mut runtime, "r1", Some("fix"), Some("Retry")),
        ("r1".into(), RenamePhase::Succeeded, None)
    );
    assert_eq!(titles(&runtime, "fix").0, "Retry");
    assert_eq!(
        event(&mut runtime, "r2", Some("fix"), Some("")),
        (
            "r2".into(),
            RenamePhase::Failed,
            Some("mission_title_invalid".into())
        )
    );
    assert_eq!(
        titles(&runtime, "fix").0,
        "Retry",
        "a refused title keeps the one before"
    );
    event(&mut runtime, "r3", None, Some("Payments"));
    assert_eq!(
        statistics.take(),
        [Event::FeatureUsed {
            feature: Feature::MissionRename
        }]
    );
}

fn issues(runtime: &Runtime) -> Vec<NodeIssue> {
    let view = runtime.mission_view_of("mission-1").unwrap();
    view.nodes
        .into_iter()
        .find(|node| node.key == "fix")
        .unwrap()
        .issues
}

fn plan_with(issues: Value) -> Value {
    json!({"op": "plan", "plan": {"nodes": [
        {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr", "issues": issues},
    ]}})
}

fn issue(label: &str, repository: Option<&str>, url: Option<&str>) -> NodeIssue {
    NodeIssue {
        label: label.into(),
        repository: repository.map(str::to_owned),
        url: url.map(str::to_owned),
    }
}

#[test]
fn a_nodes_issues_are_placed_by_the_projects_host_and_drawn_by_each_issues_host() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    runtime.github = read_as("acme/app");
    command(
        &mut runtime,
        "sender",
        plan_with(json!([
            12,
            "#13",
            "acme/app#12",
            "with-hide/ui#4",
            "https://gitlab.com/acme/billing/-/issues/7#note_1"
        ])),
    )
    .unwrap();
    assert_eq!(
        issues(&runtime),
        [
            issue("#12", None, Some("https://github.com/acme/app/issues/12")),
            issue("#13", None, Some("https://github.com/acme/app/issues/13")),
            issue(
                "#4",
                Some("with-hide/ui"),
                Some("https://github.com/with-hide/ui/issues/4")
            ),
            issue(
                "#7",
                Some("acme/billing"),
                Some("https://gitlab.com/acme/billing/-/issues/7")
            ),
        ]
    );
    // The project's own issues stay the numbers every build reads.
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(mission.blueprint.nodes[0].issues, [12, 13]);

    // While Hide has not read the project's repository, its own numbers
    // are labelled without a page, and an issue placed before keeps its own.
    runtime.github = crate::model::GithubSnapshot::default();
    assert_eq!(issues(&runtime)[0], issue("#12", None, None));
    assert_eq!(
        issues(&runtime)[2].url.as_deref(),
        Some("https://github.com/with-hide/ui/issues/4")
    );
}

#[test]
fn an_issue_no_host_places_is_refused_by_its_node_and_the_plan_before_stands() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan_with(json!([3]))).unwrap();
    for written in [
        json!("with-hide/ui#4"),
        json!("https://git.acme.dev/acme/app/-/issues/3"),
        json!("https://github.com/acme/app/pull/3"),
        json!("ticket 3"),
        json!(0),
    ] {
        let refused =
            command(&mut runtime, "sender", plan_with(json!([written.clone()]))).unwrap_err();
        assert_eq!(
            crate::coordination::split_refusal(&refused),
            ("mission_issue_invalid", Some("fix")),
            "{written}"
        );
        assert!(
            !refused.contains("acme"),
            "the refusal never repeats what was written"
        );
    }
    assert_eq!(issues(&runtime), [issue("#3", None, None)]);
    // Read, the project names the host `group/repo#12` is on.
    runtime.github = read_as("gitlab.com/acme/billing");
    command(
        &mut runtime,
        "sender",
        plan_with(json!(["acme/platform/api#9"])),
    )
    .unwrap();
    assert_eq!(
        issues(&runtime),
        [issue(
            "#9",
            Some("acme/platform/api"),
            Some("https://gitlab.com/acme/platform/api/-/issues/9")
        )]
    );
}
