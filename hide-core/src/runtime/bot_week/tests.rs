use super::*;
use crate::usage_ledger::project_cost::SessionWeek;

const NOW: u64 = 1_000 * 86_400_000;
const HOUR: u64 = 3_600_000;

fn days() -> Vec<String> {
    (17..=23).map(|day| format!("2026-10-{day}")).collect()
}

/// A session's week: `amount` on day `day` (0 oldest) in `model` and
/// `project`, with `tokens`; its working time is set where a test reads it.
fn week(
    agent: &str,
    session: &str,
    amount: u64,
    day: usize,
    model: &str,
    project: Option<&str>,
    tokens: u64,
) -> SessionWeek {
    let mut days = vec![0; 7];
    days[day] = amount;
    SessionWeek {
        agent: agent.into(),
        session_id: session.into(),
        micro_usd: amount,
        tokens,
        days,
        models: if amount > 0 {
            vec![(model.into(), amount)]
        } else {
            Vec::new()
        },
        projects: if amount > 0 {
            vec![(project.map(str::to_owned), amount)]
        } else {
            Vec::new()
        },
        ..SessionWeek::default()
    }
}

fn thread(bot: &str, number: u64, last_at_ms: u64, replies: u32, sessions: &[&str]) -> BotThread {
    BotThread {
        conversation: false,
        bot: bot.into(),
        number,
        title: format!("thread {number}"),
        last_at_ms,
        replies,
        sessions: sessions.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn parents(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(child, parent)| ((*child).to_owned(), (*parent).to_owned()))
        .collect()
}

/// mission-134 decision 15: a bot's week adds up every session its threads
/// started, the thread's own agent's, the ones its line keeps (a mission's
/// Conductor) and every session under them by the recorded parents (the
/// mission's worker and checker), each once though a Conductor is both kept
/// by its thread and a child of the thread's agent; another bot's session
/// and one under no bot's thread are in neither. The expected figures are
/// added up by hand from the sessions below.
#[test]
fn a_bot_s_week_adds_each_session_its_threads_started_once() {
    let mut checker = week("codex", "checker", 0, 6, "gpt-5", None, 10);
    checker.unpriced = true;
    let weeks = SessionWeeks {
        days: days(),
        weeks: vec![
            SessionWeek {
                worked_ms: 60_000,
                ..week("claude", "acp-1", 1_000_000, 0, "opus", Some("hide"), 100)
            },
            SessionWeek {
                worked_ms: 120_000,
                ..week("claude", "conductor", 2_000_000, 6, "opus", None, 200)
            },
            SessionWeek {
                worked_ms: 30_000,
                ..week("codex", "worker", 500_000, 6, "gpt-5", Some("hide"), 50)
            },
            checker,
            week("claude", "acp-2", 250_000, 3, "sonnet", Some("creator"), 25),
            week(
                "claude",
                "grandchild",
                250_000,
                3,
                "sonnet",
                Some("creator"),
                25,
            ),
            week("claude", "acp-3", 9_000_000, 6, "opus", None, 900),
            week("claude", "stray", 5_000_000, 6, "opus", None, 500),
        ],
        limited: false,
    };
    let threads = [
        thread("a", 1, NOW - HOUR, 4, &["acp-1", "conductor"]),
        thread("a", 2, NOW - 8 * 24 * HOUR, 9, &["acp-2"]),
        thread("b", 3, NOW - HOUR, 2, &["acp-3"]),
    ];
    let parents = parents(&[
        ("conductor", "acp-1"),
        ("worker", "conductor"),
        ("checker", "worker"),
        ("child", "acp-2"),
        ("grandchild", "child"),
    ]);
    let missions = [
        MissionFact {
            conductor: "conductor".into(),
            ended: false,
        },
        MissionFact {
            conductor: "stray".into(),
            ended: true,
        },
    ];
    let built = build(&weeks, &threads, &parents, &missions, NOW);
    let [a, b] = built.as_slice() else {
        panic!("two bots: {built:?}");
    };
    assert_eq!(a.bot, "a");
    // 1.00 + 2.00 + 0.50 + 0 + 0.25 + 0.25.
    assert_eq!(a.micro_usd, 4_000_000);
    assert_eq!(a.tokens, 100 + 200 + 50 + 10 + 25 + 25);
    assert_eq!(a.sessions, 6, "the Conductor counts once");
    assert_eq!(a.worked_ms, 210_000);
    assert_eq!(
        a.days
            .iter()
            .map(|d| (d.date.as_str(), d.micro_usd))
            .collect::<Vec<_>>(),
        [
            ("2026-10-17", 1_000_000),
            ("2026-10-18", 0),
            ("2026-10-19", 0),
            ("2026-10-20", 500_000),
            ("2026-10-21", 0),
            ("2026-10-22", 0),
            ("2026-10-23", 2_500_000),
        ]
    );
    assert_eq!(
        a.models
            .iter()
            .map(|m| (m.agent.as_str(), m.model.as_deref(), m.micro_usd))
            .collect::<Vec<_>>(),
        [
            ("claude", Some("opus"), 3_000_000),
            ("claude", Some("sonnet"), 500_000),
            ("codex", Some("gpt-5"), 500_000)
        ]
    );
    assert_eq!(
        a.projects
            .iter()
            .map(|p| (p.workspace_id.as_deref(), p.micro_usd))
            .collect::<Vec<_>>(),
        [
            (None, 2_000_000),
            (Some("hide"), 1_500_000),
            (Some("creator"), 500_000)
        ]
    );
    assert_eq!(
        a.costly
            .iter()
            .map(|t| (t.number, t.title.as_str(), t.micro_usd, t.unpriced))
            .collect::<Vec<_>>(),
        [
            (1, "thread 1", 3_500_000, true),
            (2, "thread 2", 500_000, false)
        ],
        "a session counts in the thread of the root above it"
    );
    assert_eq!(
        (a.threads, a.replies),
        (1, 4),
        "a thread quiet past the seven days is not counted"
    );
    assert_eq!((a.missions, a.missions_ended), (1, 0));
    assert_eq!(a.unpriced_agents, ["codex"]);
    assert!(a.partial, "codex has a priced session and an unpriced one");

    assert_eq!(b.bot, "b");
    assert_eq!(b.micro_usd, 9_000_000, "another bot's session is its own");
    assert_eq!((b.sessions, b.threads, b.replies, b.missions), (1, 1, 2, 0));
    assert!(b.unpriced_agents.is_empty() && !b.partial);
}

/// A bot whose threads spent nothing in the seven days is listed with its
/// counts and no amount, so the screen tells a quiet week from one not
/// read; the store's cut says `limited` on every bot.
#[test]
fn a_bot_whose_threads_spent_nothing_has_a_week_of_zeros() {
    let weeks = SessionWeeks {
        days: days(),
        weeks: Vec::new(),
        limited: true,
    };
    let built = build(
        &weeks,
        &[thread("quiet", 5, NOW - HOUR, 1, &["acp"])],
        &HashMap::new(),
        &[],
        NOW,
    );
    let [quiet] = built.as_slice() else {
        panic!("one bot: {built:?}");
    };
    assert_eq!(
        (
            quiet.bot.as_str(),
            quiet.micro_usd,
            quiet.sessions,
            quiet.threads
        ),
        ("quiet", 0, 0, 1)
    );
    assert_eq!(quiet.days.len(), 7);
    assert!(quiet.days.iter().all(|day| day.micro_usd == 0));
    assert!(quiet.costly.is_empty() && quiet.models.is_empty());
    assert!(quiet.limited);
}

/// A parent chain that loops or runs past the depth limit reaches no bot
/// rather than spinning.
#[test]
fn a_looping_parent_chain_reaches_no_bot() {
    let weeks = SessionWeeks {
        days: days(),
        weeks: vec![week("claude", "x", 100, 6, "opus", None, 1)],
        limited: false,
    };
    let built = build(
        &weeks,
        &[thread("a", 1, NOW, 0, &["root"])],
        &parents(&[("x", "y"), ("y", "x")]),
        &[],
        NOW,
    );
    assert_eq!(built[0].micro_usd, 0);
}

/// A week names the sixteen costliest models and counts the ones past them,
/// so the screen says more exist.
#[test]
fn a_week_names_sixteen_models_and_counts_the_rest() {
    let names: Vec<String> = (0..18).map(|index| format!("s{index}")).collect();
    let weeks = SessionWeeks {
        days: days(),
        weeks: names
            .iter()
            .enumerate()
            .map(|(index, session)| {
                week(
                    "claude",
                    session,
                    100 + index as u64,
                    6,
                    &format!("m{index}"),
                    None,
                    1,
                )
            })
            .collect(),
        limited: false,
    };
    let sessions: Vec<&str> = names.iter().map(String::as_str).collect();
    let threads = [thread("a", 1, NOW - HOUR, 0, &sessions)];
    let [a] = build(&weeks, &threads, &HashMap::new(), &[], NOW)
        .try_into()
        .expect("one bot");
    assert_eq!((a.models.len(), a.models_more), (16, 2));
    assert_eq!(a.models[0].model.as_deref(), Some("m17"), "costliest first");
    assert_eq!((a.projects.len(), a.projects_more), (1, 0));
}

#[test]
fn a_rooms_cost_belongs_to_the_week_but_its_thread_does_not_count() {
    let mut room = thread("hide", 7, NOW, 1, &["room"]);
    room.conversation = true;
    room.title = "Hide".into();
    let weeks = SessionWeeks {
        days: days(),
        weeks: vec![week("pi", "room", 750, 2, "model", None, 8)],
        limited: false,
    };
    let all = build(&weeks, &[room], &HashMap::new(), &[], NOW);
    assert_eq!(all[0].threads, 0);
    assert_eq!(all[0].micro_usd, 750);
    assert_eq!(all[0].costly[0].title, "Hide");
}
