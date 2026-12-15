use super::*;
use hide_session::usage::Tokens;

struct Call {
    agent: String,
    day: String,
    event: Event,
}

fn prepare(
    calls: &[Call],
    limited: bool,
    projects: &[ProjectRoots],
    table: Option<&Table>,
    today: Date,
    now: u64,
) -> Result<Vec<ProjectCost>, &'static str> {
    let mut preparation = Preparation::new(projects, today)?;
    for call in calls {
        preparation.add(&call.agent, &call.day, &call.event)?;
    }
    preparation
        .finish(limited, table, now)
        .map(|prepared| prepared.projects)
}

fn call(
    agent: &str,
    day: &str,
    session: &str,
    cwd: Option<&str>,
    model: &str,
    micro_usd: Option<u64>,
) -> Call {
    Call {
        agent: agent.into(),
        day: day.into(),
        event: Event {
            key: format!("{session}-{day}-{model}"),
            at_ms: 0,
            model: model.into(),
            tokens: Tokens {
                input: 1000,
                output: 100,
                ..Tokens::default()
            },
            recorded_cost_micro_usd: micro_usd,
            session: session.into(),
            cwd: cwd.map(str::to_owned),
            provider: None,
            incomplete: false,
        },
    }
}

fn projects() -> Vec<ProjectRoots> {
    vec![
        ProjectRoots {
            workspace_id: "hide".into(),
            roots: vec!["/work/hide".into(), "/work/hide.worktrees/a".into()],
        },
        ProjectRoots {
            workspace_id: "nested".into(),
            roots: vec!["/work/hide/site".into()],
        },
    ]
}

fn today() -> Date {
    "2026-10-23".parse().unwrap()
}

/// PRD lane-two-columns B31, D-19: the seven days end today, each day and
/// model is priced from the recorded calls of sessions inside the project's
/// checkouts, the deepest checkout decides, and a call outside every
/// checkout, older than the seven days or of an agent with no price counts
/// for no amount.
#[test]
fn a_project_s_cost_sums_its_checkouts_calls_of_the_last_seven_days() {
    let calls = vec![
        call(
            "claude",
            "2026-10-23",
            "s1",
            Some("/work/hide"),
            "opus",
            Some(3_000_000),
        ),
        call(
            "claude",
            "2026-10-22",
            "s1",
            Some("/work/hide/src"),
            "opus",
            Some(1_000_000),
        ),
        call(
            "codex",
            "2026-10-17",
            "s2",
            Some("/work/hide.worktrees/a"),
            "gpt",
            Some(2_000_000),
        ),
        call(
            "codex",
            "2026-10-16",
            "s2",
            Some("/work/hide.worktrees/a"),
            "gpt",
            Some(9_000_000),
        ),
        call(
            "claude",
            "2026-10-23",
            "s3",
            Some("/work/hide/site"),
            "opus",
            Some(500_000),
        ),
        call(
            "claude",
            "2026-10-23",
            "s4",
            Some("/elsewhere"),
            "opus",
            Some(7_000_000),
        ),
        call("claude", "2026-10-23", "s5", None, "opus", Some(7_000_000)),
        call("pi", "2026-10-21", "s6", Some("/work/hide"), "glm", None),
    ];
    let costs = prepare(&calls, false, &projects(), None, today(), 0).unwrap();
    let hide = costs.iter().find(|c| c.workspace_id == "hide").unwrap();
    assert_eq!(hide.micro_usd, 6_000_000);
    assert_eq!(
        hide.days
            .iter()
            .map(|d| (d.date.as_str(), d.micro_usd))
            .collect::<Vec<_>>(),
        [
            ("2026-10-17", 2_000_000),
            ("2026-10-18", 0),
            ("2026-10-19", 0),
            ("2026-10-20", 0),
            ("2026-10-21", 0),
            ("2026-10-22", 1_000_000),
            ("2026-10-23", 3_000_000),
        ]
    );
    let mut spends: Vec<_> = hide
        .spends
        .iter()
        .filter(|s| s.micro_usd > 0)
        .map(|s| (s.session_id.as_str(), s.micro_usd))
        .collect();
    spends.sort_by_key(|s| std::cmp::Reverse(s.1));
    assert_eq!(spends, [("s1", 4_000_000), ("s2", 2_000_000)]);
    assert_eq!(
        hide.agents
            .iter()
            .map(|a| (a.agent.as_str(), a.micro_usd))
            .collect::<Vec<_>>(),
        [("claude", 4_000_000), ("codex", 2_000_000)]
    );
    assert_eq!(hide.models[0].model.as_deref(), Some("opus"));
    assert_eq!(
        hide.unpriced_agents,
        ["pi"],
        "an agent with no price is named apart"
    );
    let nested = costs.iter().find(|c| c.workspace_id == "nested").unwrap();
    assert_eq!(nested.micro_usd, 500_000, "the deepest checkout decides");
}

/// A project with no call in the seven days has no cost to show.
#[test]
fn a_project_without_calls_has_no_cost() {
    let calls = vec![call(
        "claude",
        "2026-10-01",
        "s1",
        Some("/work/hide"),
        "opus",
        Some(1),
    )];
    assert!(
        prepare(&calls, false, &projects(), None, today(), 0)
            .unwrap()
            .is_empty()
    );
}

/// PRD lane-two-columns B31, D-19: an agent with a priced model and one Hide
/// has no price for keeps its priced amount, is still named apart for the
/// rest, and the total says it is a lower bound.
#[test]
fn an_agent_with_priced_and_unpriced_models_stays_named_apart() {
    let calls = vec![
        call(
            "pi",
            "2026-10-23",
            "s1",
            Some("/work/hide"),
            "sonnet",
            Some(2_000_000),
        ),
        call("pi", "2026-10-23", "s1", Some("/work/hide"), "glm", None),
    ];
    let costs = prepare(&calls, false, &projects(), None, today(), 0).unwrap();
    let hide = costs.iter().find(|c| c.workspace_id == "hide").unwrap();
    assert_eq!(hide.micro_usd, 2_000_000);
    assert_eq!(hide.unpriced_agents, ["pi"]);
    assert!(hide.partial, "the unpriced calls leave the total short");
}

/// mission-134: every session's seven days are priced wherever it ran, in a
/// project, outside every checkout or with no folder, by day, model and
/// project; a call older than the seven days is in none.
#[test]
fn a_session_s_week_counts_its_calls_in_and_outside_every_project() {
    let calls = vec![
        call(
            "claude",
            "2026-10-23",
            "bot",
            Some("/work/hide"),
            "opus",
            Some(100),
        ),
        call("claude", "2026-10-22", "bot", None, "opus", Some(200)),
        call(
            "claude",
            "2026-10-23",
            "bot",
            Some("/elsewhere"),
            "sonnet",
            Some(300),
        ),
        call("claude", "2026-10-16", "bot", None, "opus", Some(9_000)),
    ];
    let projects = projects();
    let mut preparation = Preparation::new(&projects, today()).unwrap();
    for call in &calls {
        preparation
            .add(&call.agent, &call.day, &call.event)
            .unwrap();
    }
    let sessions = preparation.finish(false, None, 0).unwrap().sessions;
    assert_eq!(
        sessions.days,
        [
            "2026-10-17",
            "2026-10-18",
            "2026-10-19",
            "2026-10-20",
            "2026-10-21",
            "2026-10-22",
            "2026-10-23"
        ]
    );
    let [week] = sessions.weeks.as_slice() else {
        panic!("one session: {:?}", sessions.weeks);
    };
    assert_eq!(
        (week.agent.as_str(), week.session_id.as_str()),
        ("claude", "bot")
    );
    assert_eq!(week.micro_usd, 600);
    assert_eq!(week.days, [0, 0, 0, 0, 0, 200, 400]);
    assert_eq!(
        week.models,
        [("opus".to_owned(), 300), ("sonnet".to_owned(), 300)]
    );
    assert_eq!(
        week.projects,
        [(None, 500), (Some("hide".to_owned()), 100)],
        "the calls outside every checkout are the week's too"
    );
    // Three calls of 1000 input and 100 output tokens each.
    assert_eq!(week.tokens, 3_300);
    assert!(!week.unpriced && !week.partial);
}
