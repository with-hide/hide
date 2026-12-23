//! The Overview map's letters and its remembered choices.

use super::{Written, assert_described, text, value};
use crate::model::overview_graph::{GraphLetter, GraphParty, GraphSession, OverviewGraphSnapshot};
use crate::model::overview_graph_choices::{
    GraphPlace, GraphProjectKey, GraphScope, GraphSessionKey, GraphTeamFold, OverviewGraphChoices,
    OverviewGraphFocus,
};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("OverviewGraphMetadata", value(overview_graph_snapshot())),
        ("OverviewGraphChoices", value(overview_graph_choices())),
        (
            "OverviewGraphChoices",
            value(OverviewGraphChoices::default()),
        ),
        (
            "GraphScope",
            value(GraphScope::All {
                device_id: text("device_id"),
            }),
        ),
        (
            "GraphScope",
            value(GraphScope::Project {
                device_id: text("device_id"),
                workspace_id: text("workspace_id"),
            }),
        ),
    ]
}

fn graph_party() -> GraphParty {
    GraphParty {
        device_id: text("device_id"),
        pane_id: text("pane_id"),
        session: text("session"),
    }
}

fn graph_letter() -> GraphLetter {
    GraphLetter {
        id: text("id"),
        sender: graph_party(),
        recipient: graph_party(),
        kind: text("kind"),
        at_unix_ms: 1,
    }
}

fn graph_session() -> GraphSession {
    GraphSession {
        device_id: text("device_id"),
        pane_id: text("pane_id"),
        session_digest: text("session_digest"),
        launch_model: Some(text("launch_model")),
        launch_effort: Some(text("launch_effort")),
    }
}

fn overview_graph_snapshot() -> OverviewGraphSnapshot {
    OverviewGraphSnapshot {
        available: true,
        limit: 1,
        retained_count: 1,
        truncated: true,
        retention_ms: 1,
        letters: vec![graph_letter()],
        sessions: vec![graph_session()],
    }
}

fn graph_project_key() -> GraphProjectKey {
    GraphProjectKey {
        device_id: text("device_id"),
        workspace_id: text("workspace_id"),
    }
}

fn graph_session_key() -> GraphSessionKey {
    GraphSessionKey {
        device_id: text("device_id"),
        pane_id: text("pane_id"),
        session: Some(text("session")),
    }
}

fn graph_team_fold() -> GraphTeamFold {
    GraphTeamFold {
        session: graph_session_key(),
        folded: true,
    }
}

pub(super) fn overview_graph_choices() -> OverviewGraphChoices {
    OverviewGraphChoices {
        focus: OverviewGraphFocus::All,
        include_resting: true,
        hidden_projects: vec![graph_project_key()],
        folded_projects: vec![graph_project_key()],
        team_folds: vec![graph_team_fold()],
        project_places: vec![GraphPlace {
            scope: GraphScope::All {
                device_id: text("device_id"),
            },
            key: graph_project_key(),
            x: 1.0,
            y: 1.0,
        }],
        session_places: vec![GraphPlace {
            scope: GraphScope::All {
                device_id: text("device_id"),
            },
            key: graph_session_key(),
            x: 1.0,
            y: 1.0,
        }],
    }
}
