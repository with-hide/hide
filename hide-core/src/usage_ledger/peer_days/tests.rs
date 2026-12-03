use super::*;
use crate::usage_ledger::store::{Received, Store};
use hide_session::usage::Tokens;

fn day(device: &str, agent: &str, date: &str, input: u64) -> Daily {
    Daily {
        device: device.into(),
        agent: agent.into(),
        day: date.into(),
        model: "model-a".into(),
        totals: Totals {
            calls: 1,
            tokens: Tokens {
                input,
                ..Tokens::default()
            },
            missing_cost_calls: 1,
            ..Totals::default()
        },
    }
}

fn hide(date: &str) -> AiRow {
    AiRow {
        day: date.into(),
        provider: "claude".into(),
        model: "claude-fixture".into(),
        feature: "labels".into(),
        totals: Totals::default(),
        attempts: 2,
        unknown: 1,
    }
}

// Only the answering machine's own days cross, whole days from `since`, and
// what crosses reads back as the rows it was made from.
#[test]
fn an_answer_holds_only_own_whole_days_from_since_and_reads_back() {
    let rows = [
        day("own", "pi", "2026-10-01", 1),
        day("own", "pi", "2026-10-02", 2),
        day("own", "claude", "2026-10-02", 3),
        // A device this machine read, and days another machine handed it.
        day("ssh-box", "pi", "2026-10-02", 900),
        day("mini", "pi", "2026-10-02", 900),
    ];
    let answer = answer(&rows, &[hide("2026-10-02")], "own", Some("2026-10-02")).unwrap();
    assert_eq!(answer.since.as_deref(), Some("2026-10-02"));
    assert_eq!(answer.until, None);
    let crossed = read(serde_json::to_value(&answer).unwrap()).unwrap();
    let (days, ai) = crossed.rows("mac-mini");
    assert_eq!(
        days.iter()
            .map(|row| (
                row.device.as_str(),
                row.agent.as_str(),
                row.totals.tokens.input
            ))
            .collect::<Vec<_>>(),
        [("mac-mini", "pi", 2), ("mac-mini", "claude", 3)]
    );
    assert_eq!(ai, [hide("2026-10-02")]);
}

// An answer larger than a frame is cut between days, never inside one, and
// the next ask from `until` carries the rest.
#[test]
fn a_long_history_is_handed_in_pages_of_whole_days() {
    let mut rows = Vec::new();
    for n in 0..400 {
        let date = jiff::civil::date(2025, 1, 1)
            .checked_add(jiff::Span::new().days(n))
            .unwrap()
            .to_string();
        for agent in ["pi", "claude", "codex", "omp", "grok", "agy"] {
            for model in 0..6 {
                let mut row = day("own", agent, &date, 1);
                row.model = format!("model-{model}");
                rows.push(row);
            }
        }
    }
    let mut since = None;
    let mut seen = 0;
    let mut pages = 0;
    loop {
        let page = answer(&rows, &[], "own", since.as_deref()).unwrap();
        assert!(serde_json::to_vec(&page).unwrap().len() <= ANSWER_BYTES + 64 * 1024);
        let page = read(serde_json::to_value(&page).unwrap()).unwrap();
        if let Some(until) = &page.until {
            assert!(page.days.iter().all(|row| &row.day < until));
        }
        seen += page.days.len();
        pages += 1;
        match page.until {
            Some(until) => since = Some(until),
            None => break,
        }
    }
    assert!(
        pages > 1,
        "the history fit one frame; the test proves nothing"
    );
    assert_eq!(seen, rows.len());
}

// A row this build would not have written refuses the whole answer.
#[test]
fn an_answer_with_a_row_out_of_its_days_or_an_unknown_agent_is_refused() {
    let good = answer(
        &[day("own", "pi", "2026-10-02", 1)],
        &[],
        "own",
        Some("2026-10-02"),
    )
    .unwrap();
    for broken in [
        {
            let mut answer = good.clone();
            answer.days[0].day = "2026-10-01".into();
            answer
        },
        {
            let mut answer = good.clone();
            answer.days[0].agent = "cursor".into();
            answer
        },
        {
            let mut answer = good.clone();
            answer.days[0].model = "a\u{7}".into();
            answer
        },
        {
            let mut answer = good.clone();
            answer.until = Some("2026-10-02".into());
            answer
        },
    ] {
        assert_eq!(
            read(serde_json::to_value(&broken).unwrap()),
            Err("usage_answer_invalid")
        );
    }
}

// Every answer replaces the days it covers whole: asking again converges,
// a day the other machine no longer has goes, and days outside the answer
// stay.
#[test]
fn a_received_answer_replaces_its_days_and_leaves_the_rest() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = Store::open(&folder.path().join("usage.sqlite3")).unwrap();
    let first = [
        day("ignored", "pi", "2026-10-01", 1),
        day("ignored", "pi", "2026-10-02", 2),
    ];
    let receive = |store: &mut Store, since: Option<&str>, days: &[Daily], at: u64| {
        store
            .receive(&Received {
                device: "mini",
                since,
                until: None,
                days,
                ai: &[hide("2026-10-02")],
                at,
            })
            .unwrap();
    };
    receive(&mut store, None, &first, 10);
    receive(&mut store, None, &first, 11);
    let kept = |store: &Store| {
        store
            .daily()
            .unwrap()
            .into_iter()
            .map(|row| (row.device, row.day, row.totals.tokens.input))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kept(&store),
        [
            ("mini".to_owned(), "2026-10-01".to_owned(), 1),
            ("mini".to_owned(), "2026-10-02".to_owned(), 2)
        ]
    );
    assert_eq!(store.peer_ai_rows().unwrap().len(), 1);
    // The last two days asked again: the 2nd moved, the 3rd is new, the
    // 1st stays as it was.
    receive(
        &mut store,
        Some("2026-10-02"),
        &[
            day("x", "pi", "2026-10-02", 5),
            day("x", "pi", "2026-10-03", 6),
        ],
        12,
    );
    assert_eq!(
        kept(&store),
        [
            ("mini".to_owned(), "2026-10-01".to_owned(), 1),
            ("mini".to_owned(), "2026-10-02".to_owned(), 5),
            ("mini".to_owned(), "2026-10-03".to_owned(), 6)
        ]
    );
    assert_eq!(
        store.updated().unwrap(),
        [crate::usage_ledger::store::Updated {
            device: "mini".to_owned(),
            read: false,
            at: 12
        }]
    );
}
