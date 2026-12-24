//! A bot's week on the usage frame (mission-134): the runtime joins the
//! ledger's session weeks to Desk's threads (each thread's own agent's
//! session and the sessions its line keeps on this machine) and to the
//! record's parents, so a session started under one of them is the same
//! bot's. Expected amounts are added up by hand from the sessions below.

use super::desk_own_desk::desk_runtime_with_other;
use super::*;
use crate::links::ledger::{SessionIdentity, SessionWorkSummary};
use crate::links::{LinkSummariesSnapshot, ProjectLinkSummary};
use crate::usage_ledger::project_cost::{ProjectCosts, SessionWeek, SessionWeeks};

const DAY: u64 = 86_400_000;

fn identity(session: &str) -> SessionIdentity {
    SessionIdentity {
        device_id: crate::node::TEST_NODE.into(),
        agent: "claude".into(),
        session_id: session.into(),
    }
}

/// The record's line that `child` was started under `parent`.
fn work(child: &str, parent: &str) -> SessionWorkSummary {
    SessionWorkSummary {
        session: identity(child),
        title: child.into(),
        fallback_title: "Claude".into(),
        native_title: None,
        manual_title: None,
        cwd: None,
        ended_at_unix_ms: None,
        open_missed: 0,
        subtree_open_missed: 0,
        thread: None,
        missed: Vec::new(),
        asks: Vec::new(),
        ask_put_away_at_unix_ms: None,
        last_line: None,
        committed_at_unix_ms: None,
        parent: Some(identity(parent)),
    }
}

/// A session's week: `micro_usd` today with `tokens`.
fn week(session: &str, micro_usd: u64, tokens: u64) -> SessionWeek {
    let mut days = vec![0; 7];
    days[6] = micro_usd;
    SessionWeek {
        agent: "claude".into(),
        session_id: session.into(),
        micro_usd,
        tokens,
        days,
        models: vec![("opus".into(), micro_usd)],
        projects: vec![(None, micro_usd)],
        ..SessionWeek::default()
    }
}

fn report(weeks: Vec<SessionWeek>) -> crate::usage::consumption::Publication {
    crate::usage::consumption::Publication {
        own: Default::default(),
        projects: ProjectCosts {
            sessions: Some(Arc::new(SessionWeeks {
                days: (1..=7).map(|day| format!("2026-12-0{day}")).collect(),
                weeks,
                limited: false,
            })),
            ..Default::default()
        },
        history: None,
        agents: Vec::new(),
    }
}

/// What the frame says of each bot: its amount, tokens, sessions, threads
/// and replies.
fn bots(runtime: &Runtime) -> Vec<(String, u64, u64, u32, u32, u32)> {
    runtime.snapshot.usage.nodes[0]
        .bots
        .as_deref()
        .expect("the bots' weeks are published")
        .iter()
        .map(|week| {
            (
                week.bot.clone(),
                week.micro_usd,
                week.tokens,
                week.sessions,
                week.threads,
                week.replies,
            )
        })
        .collect()
}

#[test]
fn a_bot_s_week_is_the_sessions_its_threads_started_here_and_those_under_them() {
    let (mut runtime, _, _) = desk_runtime_with_other("bot-week-join");
    runtime.test_make_bot("b-notes", "Notes");
    runtime.test_make_bot("b-gone", "Gone");
    let now = crate::links::now_ms();
    // Notes' thread: its own agent's session, one it kept on this machine
    // and one it kept on another device, which this machine's ledger does
    // not hold and the line's read leaves out.
    runtime.test_bot_thread(
        Some("b-notes"),
        "notes-own",
        &[
            (crate::node::TEST_NODE, "notes-spawned"),
            ("other-device", "notes-away"),
        ],
        now - DAY,
        3,
    );
    // Hide's own thread, and a deleted bot's thread, which leaves with it.
    runtime.test_bot_thread(None, "hide-own", &[], now - DAY, 1);
    runtime.test_bot_thread(Some("b-gone"), "gone-own", &[], now - DAY, 5);
    runtime.test_bot_leaving("b-gone");
    // A worker the kept session started, as the record says.
    runtime.snapshot.link_summaries = Some(LinkSummariesSnapshot {
        projects: [(
            "w1".to_owned(),
            ProjectLinkSummary {
                work: vec![work("notes-worker", "notes-spawned")],
                ..Default::default()
            },
        )]
        .into(),
        filling: false,
    });

    runtime.ingest_ledger(report(vec![
        week("notes-own", 1_000_000, 100),
        week("notes-spawned", 2_000_000, 200),
        week("notes-worker", 400_000, 40),
        week("notes-away", 9_000_000, 900),
        week("hide-own", 300_000, 30),
        week("gone-own", 7_000_000, 700),
        week("stray", 5_000_000, 500),
    ]));

    assert_eq!(
        bots(&runtime),
        [
            // notes-own + notes-spawned + notes-worker; notes-away is
            // another device's, gone-own a leaving bot's, stray no thread's.
            ("b-notes".to_owned(), 3_400_000, 340, 3, 1, 3),
            ("hide".to_owned(), 300_000, 30, 1, 1, 1),
        ]
    );
}

#[test]
fn a_new_reply_is_counted_without_waiting_for_the_ledger() {
    let (mut runtime, _, _) = desk_runtime_with_other("bot-week-reply");
    let now = crate::links::now_ms();
    let thread = runtime.test_bot_thread(None, "hide-own", &[], now - DAY, 1);
    runtime.ingest_ledger(report(vec![week("hide-own", 300_000, 30)]));
    runtime.compose_desk_threads();
    let _ = runtime.snapshot_delta_payload(0);
    assert_eq!(bots(&runtime)[0].5, 1);

    runtime.test_bot_thread_replies(thread, 2);
    let _ = runtime.snapshot_delta_payload(0);
    assert_eq!(bots(&runtime)[0].5, 2, "the reply moved Desk's section");
}
