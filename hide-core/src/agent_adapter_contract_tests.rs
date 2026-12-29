//! Consumer checks against the frozen support matrix, including aliases.

use hide_agent_adapter::{ADAPTERS, Feature};

/// What Hide does for `agent`, from the matrix kept beside the declarations
/// and written apart from them, in the order a row lists it.
pub(crate) fn supported_features(agent: &str) -> Vec<Feature> {
    #[derive(serde::Deserialize)]
    struct Sample {
        id: String,
        features: Vec<Feature>,
    }
    let samples: Vec<Sample> = serde_json::from_str(include_str!(
        "../../hide-agent-adapter/tests/fixtures/support.json"
    ))
    .unwrap();
    samples
        .into_iter()
        .find(|sample| sample.id == agent)
        .unwrap_or_else(|| panic!("{agent} has no support sample"))
        .features
}

#[test]
fn an_unknown_start_kind_keeps_its_arguments_byte_exact() {
    let args = crate::codex_launch::start_arguments(
        " Future-Agent ",
        crate::codex_launch::CodexDaemon::Unknown,
        vec!["--option".into(), "value".into()],
    )
    .unwrap();
    assert_eq!(args, ["--option", "value"]);
    assert!(hide_agent_adapter::adapter(" Future-Agent ").is_none());
}

#[test]
fn all_core_gates_accept_the_same_aliases_without_enabling_other_agents() {
    for row in ADAPTERS {
        for spelling in std::iter::once(row.id).chain(row.aliases.iter().copied()) {
            let spelling = format!(" {} ", spelling.to_ascii_uppercase());
            assert_eq!(
                crate::delivery::mailbox::prompt_hook(&spelling),
                row.supports(Feature::Letters),
                "{}: letters",
                row.id
            );
            assert_eq!(
                crate::delivery::doorbell::bell_target(&spelling),
                row.supports(Feature::Bell),
                "{}: bell",
                row.id
            );
            assert_eq!(
                crate::delivery::mailbox::tool_letters(&spelling),
                row.tool_letters.is_some(),
                "{}: letters at a tool event",
                row.id
            );
            assert_eq!(
                crate::agent_sleep::sleeps_kind(&spelling),
                row.supports(Feature::Sleep),
                "{}: sleep",
                row.id
            );
            assert_eq!(
                crate::fork::forkable(&spelling).is_some(),
                row.supports(Feature::Fork),
                "{}: fork",
                row.id
            );
            assert_eq!(
                crate::agent_find::agent_find(&spelling).is_some(),
                row.definition.find.is_some(),
                "{}: find",
                row.id
            );
            assert_eq!(
                hide_agent_adapter::start_kind(&spelling).is_some(),
                row.supports(Feature::Start),
                "{}: start",
                row.id
            );
            assert_eq!(
                hide_session::Agent::from_kind(&spelling),
                row.session,
                "{}: session reader",
                row.id
            );
            assert_eq!(
                crate::sidebar::provider_name(Some(&spelling)),
                row.sidebar_label.unwrap_or(row.engine_kind),
                "{}: sidebar fallback",
                row.id
            );
            let closed = crate::recent_closed::ClosedAgent {
                kind: spelling,
                session_id: Some("session".into()),
                ..Default::default()
            };
            assert_eq!(
                crate::recent_closed::resume_arguments(&closed).is_some(),
                row.start.is_some(),
                "{}: resume",
                row.id
            );
        }
    }
    assert_eq!(
        crate::model::AGENT_KINDS,
        [
            "claude", "codex", "grok", "pi", "omp", "agy", "hermes", "opencode", "gjc"
        ]
    );
    assert_eq!(
        crate::agent_find::agent_find("CLAUDE_CODE").unwrap().open,
        ["ctrl+o", "/"]
    );
    assert_eq!(crate::agent_find::agent_find("CODEX").unwrap().open, ["f3"]);
}

#[test]
fn a_newer_helpers_unknown_row_is_omitted_while_known_rows_keep_their_features() {
    let row = |id: &str| hide_kit::AgentReport {
        id: id.into(),
        label: id.into(),
        availability: hide_kit::Availability::Available,
        enabled: true,
        chosen: true,
        skill: hide_kit::PieceReport {
            state: hide_kit::ComponentState::Installed,
            reason: None,
            why: None,
            location: None,
            settings: None,
        },
        hook: None,
        update: None,
        doc_url: String::new(),
    };
    let report = hide_kit::KitReport {
        agents: vec![
            row("CLAUDE_CODE"),
            row("future-agent"),
            row("grok"),
            row("omp"),
        ],
        ..Default::default()
    };
    let snapshot = crate::model::KitSnapshot::from_report(&report);
    assert_eq!(
        snapshot
            .agents
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        ["claude-code", "grok", "omp"]
    );
    for row in &snapshot.agents {
        assert_eq!(
            row.features
                .iter()
                .filter(|feature| feature.supported)
                .map(|feature| feature.id)
                .collect::<Vec<_>>(),
            supported_features(&row.id),
            "{}",
            row.id
        );
    }
}
