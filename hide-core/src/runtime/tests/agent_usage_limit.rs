//! 사용 한도 무시 (Settings › Agents) as the core keeps it and as `hide agent
//! catalog` answers it to a Conductor.

use super::agent_profiles::{listed, weekly_reading};
use super::agent_sleep::restarted_on;
use super::appearance::ui_state_update;
use super::remote_views::event;
use super::*;
use serde_json::{Value, json};

fn set(runtime: &mut Runtime, agent: &str, ignored: bool) -> bool {
    runtime.dispatch_json(&event(
        "agent_usage_limit_set",
        json!({"agent": agent, "ignored": ignored}),
    ))
}

/// Each row of `agent` in this machine's catalog: its profile, its weekly
/// figure, whether it reads past the limit and whether the limit is ignored.
fn rows(runtime: &mut Runtime, agent: &str) -> Vec<(String, Value, bool, bool)> {
    let node = runtime.node.to_string();
    let catalog = runtime.agent_catalog(&node, None, true).unwrap();
    catalog["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["id"] == agent)
        .map(|item| {
            assert_eq!(
                item["weekly_resets_at_ms"].is_u64(),
                item["weekly_used_percent"].is_number(),
                "{item}"
            );
            (
                item["profile"].as_str().unwrap().to_owned(),
                item["weekly_used_percent"].clone(),
                item["past_usage_limit"].as_bool().unwrap(),
                item["usage_limit_ignored"].as_bool().unwrap(),
            )
        })
        .collect()
}

/// An agent past its weekly limit reads past it, on its default item and on
/// a profile of another account, until the operator ignores the limit: every
/// row of that agent then says so and none reads past it, while the figures
/// stay the true ones and another agent's rows do not move.
#[test]
fn an_agent_whose_limit_is_ignored_never_reads_past_it_and_keeps_its_true_figures() {
    use crate::usage::model::{AgentUsage, Cell, ProfileUsage};

    let mut runtime = listed();
    runtime.ingest_ai_settings(hide_ai::AiSettings::default(), None);
    runtime.ingest_background_ai(super::agents_settings_remote::ready_read(&[
        "claude", "codex",
    ]));
    let usage = |agent: &str, profile: &str| AgentUsage {
        agent: agent.to_owned(),
        limits: weekly_reading(97.0),
        consumption: Cell::Unsupported,
        profiles: vec![ProfileUsage {
            id: profile.to_owned(),
            shared: false,
            limits: Some(weekly_reading(100.0)),
        }],
    };
    runtime.ingest_usage(vec![usage("claude", "p-work"), usage("codex", "p-team")]);

    let row = |profile: &str, used: Value, past: bool, ignored: bool| {
        (profile.to_owned(), used, past, ignored)
    };
    let claude_held = [
        row("default", json!(97.0), true, false),
        row("work", json!(100.0), true, false),
        row("side", Value::Null, false, false),
    ];
    let codex_held = [
        row("default", json!(97.0), true, false),
        row("team", json!(100.0), true, false),
    ];
    assert_eq!(rows(&mut runtime, "claude-code"), claude_held);
    assert_eq!(rows(&mut runtime, "codex"), codex_held);

    assert!(set(&mut runtime, "claude-code", true));
    assert_eq!(
        rows(&mut runtime, "claude-code"),
        [
            row("default", json!(97.0), false, true),
            row("work", json!(100.0), false, true),
            row("side", Value::Null, false, true),
        ]
    );
    assert_eq!(rows(&mut runtime, "codex"), codex_held);
    assert!(
        runtime
            .snapshot
            .status
            .background_ai
            .providers
            .iter()
            .any(|provider| provider.id == "claude" && provider.past_limit),
        "Hide AI's own limit still holds it"
    );

    assert!(set(&mut runtime, "claude-code", false));
    assert_eq!(rows(&mut runtime, "claude-code"), claude_held);
}

/// The choice is off until made, one per agent, kept through a shared
/// UI-state save and a restart, and refused for an agent whose weekly usage
/// Hide does not read.
#[test]
fn an_ignored_limit_is_kept_per_agent_across_a_restart_and_refused_where_no_usage_is_read() {
    let mut runtime = runtime();
    let path = runtime.state_path.clone();
    // The test keeps the state folder: it restarts on that file after the
    // runtime is gone.
    let _state = hold_dirs(&mut runtime);
    let kept = |runtime: &Runtime| {
        serde_json::to_value(runtime.snapshot()).unwrap()["ui_state"]["agent_usage_limit_ignored"]
            .clone()
    };
    assert_eq!(kept(&runtime), json!([]));
    // A window's save made before the choice, which knows nothing of it.
    let stale = ui_state_update(&runtime, json!({"left_sidebar_visible": false}));
    assert!(runtime.snapshot().ui_state.left_sidebar_visible);

    assert!(set(&mut runtime, "codex", true));
    // An agent is found by any of its spellings, and the same choice again
    // changes nothing.
    assert!(set(&mut runtime, "claude", true));
    assert!(!set(&mut runtime, "claude-code", true));
    assert!(set(&mut runtime, "codex", false));
    assert_eq!(kept(&runtime), json!(["claude-code"]));

    for unread in ["omp", "terminal"] {
        set(&mut runtime, unread, true);
        assert_eq!(
            runtime
                .snapshot()
                .status
                .last_error
                .as_ref()
                .map(|error| error.kind.as_str()),
            Some("agent_usage_limit.unknown_agent"),
            "{unread}"
        );
    }
    assert!(runtime.dispatch_json(&stale));
    assert!(
        !runtime.snapshot().ui_state.left_sidebar_visible,
        "the shared save was taken"
    );
    assert_eq!(kept(&runtime), json!(["claude-code"]));
    drop(runtime);

    let restarted = restarted_on(&path);
    assert!(!restarted.snapshot().ui_state.left_sidebar_visible);
    assert_eq!(kept(&restarted), json!(["claude-code"]));
}
