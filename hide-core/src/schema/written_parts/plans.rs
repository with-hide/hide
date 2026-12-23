//! Each pane's own plan.

use super::pulls::session_identity;
use super::{Written, assert_described, text, value};
use crate::plans::{
    DelegationState, DelegationView, Evidence, Output, PlanView, Progress, Review, StepStatus,
    StepView,
};
use crate::runtime::plans::PlansSnapshot;

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("PlansSnapshot", value(plans_snapshot())),
        ("PlansSnapshot", value(PlansSnapshot::default())),
        (
            "PlanEvidence",
            value(Evidence::Pr {
                repo: text("repo"),
                number: 1,
            }),
        ),
        ("PlanEvidence", value(Evidence::File { path: text("path") })),
    ]
}

fn delegation_view() -> DelegationView {
    DelegationView {
        state: DelegationState::Working,
        attempt: 1,
        agent_id: Some(text("agent_id")),
        name: text("name"),
        agent: text("agent"),
        pane_id: Some(text("pane_id")),
        session: Some(session_identity()),
    }
}

fn step_view() -> StepView {
    StepView {
        key: text("key"),
        title: text("title"),
        depends_on: vec![text("depends_on")],
        status: StepStatus::Planned,
        line: Some(text("line")),
        output: Some(Output::Pr),
        changed: true,
        change: Some(text("change")),
        waiting: true,
        delegate: true,
        evidence: Some(Evidence::Pr {
            repo: text("repo"),
            number: 1,
        }),
        delegation: Some(delegation_view()),
    }
}

fn progress() -> Progress {
    Progress {
        current: Some(text("current")),
        next: Some(text("next")),
        done: 1,
        total: 1,
        finished: true,
    }
}

pub(super) fn plan_view() -> PlanView {
    PlanView {
        pane_id: text("pane_id"),
        session: session_identity(),
        steps: vec![step_view()],
        review: Review::Approved,
        ask: Some(text("ask")),
        progress: progress(),
        created_at_unix_ms: 1,
        updated_at_unix_ms: 1,
    }
}

fn plans_snapshot() -> PlansSnapshot {
    PlansSnapshot {
        items: vec![plan_view()],
    }
}
