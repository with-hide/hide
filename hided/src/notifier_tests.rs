//! The one notifier's five rules and its batching, for every kind of line
//! of 내 차례 (mission-126 c2), read from the lists the core projects.
use super::*;
use hide_core::agent_state::phone::{
    PhoneBot, PhoneBotAsk, PhoneBotAskKind, PhoneBots, Projection, project,
};
use hide_core::agent_state::push::{OWN_LIST, OwnAsks};
use serde_json::{Value, json};

/// One root agent row; `waits` puts it in 내 차례 on an ask stamped `at`.
fn agent(pane: &str, waits: bool, at: u64) -> Value {
    json!({
        "pane_id": pane, "group": if waits { "needs_you" } else { "working" },
        "mark": "going", "identity_label": format!("Task {pane}"), "agent_kind": "claude",
        "demand": if waits { "question" } else { "none" },
        "status_code": if waits { "question" } else { "working" }, "unread": true,
        "changed_at_unix_ms": at,
    })
}

fn agents(rows: &[Value]) -> Projection {
    project(
        &json!({"navigator": {"agents": rows, "workspaces": [],
            "devices": [{"id": "node", "label": null}]}}),
        "node",
    )
}

/// A bot whose questions `asks` wait on the operator.
fn bots(asks: &[&str]) -> PhoneBots {
    PhoneBots {
        bots: vec![PhoneBot {
            checks: vec![],
            checks_more: 0,
            id: "b1".into(),
            name: "배포 점검".into(),
            default: false,
            rows_rev: 0,
            look: None,
            agent: None,
            model: None,
            effort: None,
            selection: Default::default(),
            unread: true,
            turn: true,
            counts: Default::default(),
            more: false,
            sources: Vec::new(),
            conversation: None,
            listed: 0,
            outside: Vec::new(),
            outside_more: 0,
            role: None,
        }],
        asks: asks
            .iter()
            .map(|id| PhoneBotAsk {
                id: (*id).into(),
                thread: 12,
                bot: "b1".into(),
                title: "1.3.1 서명 확인해 줘".into(),
                since_unix_ms: 1,
                ask: PhoneBotAskKind::Question {
                    line: "서명 키를 새로 만들까요?".into(),
                },
                asker: None,
                in_thread: None,
                device_bot: None,
                lost: None,
                more: false,
            })
            .collect(),
        ..PhoneBots::default()
    }
}

/// A mission that asks the operator to decide, since `since`, as the core
/// lists it.
fn missions(since: Option<u64>) -> OwnAsks {
    missions_of(1, since)
}

/// `count` running missions, the newest first as the phone's frame keeps
/// them; the oldest, `mission-1`, asks the operator to decide since `since`.
fn missions_of(count: u64, since: Option<u64>) -> OwnAsks {
    let items: Vec<Value> = (1..=count)
        .map(|index| {
            let mut mission = json!({
                "id": format!("mission-{index}"), "title": "Ship it", "device_id": "node",
                "status": "running", "decision": "Merge now?",
                "question": {"key": 4, "options": ["merge", "wait"], "recommend": 1, "asked_at_unix_ms": 1},
                "conductor": {"pane_id": "w1:p1", "name": "Conductor", "agent_kind": "claude", "present": true, "takes_answers": true},
                "nodes": [], "created_at_unix_ms": index,
            });
            if let Some(since) = since.filter(|_| index == 1) {
                mission["asks"] = json!([{"kind": "decision", "since_unix_ms": since}]);
            }
            mission
        })
        .collect();
    let rest = json!({
        "navigator": {"agents": [], "agent_scope": {
            "mission_asks": if since.is_some() { json!(["mission-1"]) } else { json!([]) },
        }},
        "missions": {"items": items},
    });
    OwnAsks::read(&rest, None)
}

/// `count` automations, of which the one `asking` (an index) stopped for
/// the operator since `paused`, as the core's section and scope say.
fn automations_of(count: usize, asking: usize, paused: Option<u64>) -> OwnAsks {
    use hide_core::automations::{
        AgentChoice, AutomationSnapshot, AutomationsSnapshot, Folder, Pause, PauseReason,
    };
    let schedule = || serde_json::from_value(json!({"kind": "daily", "time": "09:00"})).unwrap();
    let items = (0..count)
        .map(|index| AutomationSnapshot {
            id: format!("auto-{index}"),
            name: format!("Morning issues {index}"),
            task: "Read the new issues".into(),
            schedule: schedule(),
            reads_as: schedule(),
            next_run_at_unix_ms: Some(1),
            agent: AgentChoice {
                kind: "claude".into(),
                profile: None,
                model: None,
                effort: None,
            },
            folder: Some(Folder {
                path: "/tmp/automation".into(),
                default: true,
                worktree: false,
            }),
            bot: None,
            paused: paused.filter(|_| index == asking).map(|at| Pause {
                reason: PauseReason::LoginExpired,
                at_unix_ms: at,
            }),
            running: false,
            done: false,
            look_run: None,
            unseen: 0,
            recent_spend: None,
            records: Vec::new(),
            thread: None,
            origin: None,
            notify: Default::default(),
            until: None,
            method: None,
            outcomes: Default::default(),
            ended_at_unix_ms: None,
            again_at_unix_ms: None,
            woke: None,
        })
        .collect();
    let section = AutomationsSnapshot {
        items,
        ..AutomationsSnapshot::default()
    };
    let asks = paused
        .map(|_| format!("auto-{asking}"))
        .into_iter()
        .collect::<Vec<_>>();
    let rest = json!({"navigator": {"agent_scope": {"automation_asks": asks}}});
    OwnAsks::read(&rest, Some(&section))
}

/// An automation stopped for the operator since `paused`.
fn automations(paused: Option<u64>) -> OwnAsks {
    automations_of(1, 0, paused)
}

fn list(agent_rows: &[Value]) -> TurnList {
    TurnList::of(
        &agents(agent_rows),
        &PhoneBots::default(),
        &OwnAsks::default(),
    )
}

/// One kind of line, on and off the list, with a second ask of its own.
struct Kind {
    name: &'static str,
    kind: LineKind,
    /// The list with the line waiting on ask `ask` (0: not waiting).
    list: fn(u64) -> TurnList,
}

fn kinds() -> [Kind; 4] {
    [
        Kind {
            name: "agent",
            kind: LineKind::Agent,
            list: |ask| list(&[agent("w1:p1", ask > 0, ask.max(1))]),
        },
        Kind {
            name: "bot",
            kind: LineKind::Bot,
            list: |ask| {
                let ids = [format!("desk:12:{ask}")];
                let asks: Vec<&str> = ids
                    .iter()
                    .map(String::as_str)
                    .take(usize::from(ask > 0))
                    .collect();
                TurnList::of(&Projection::default(), &bots(&asks), &OwnAsks::default())
            },
        },
        Kind {
            name: "mission",
            kind: LineKind::Mission,
            list: |ask| {
                TurnList::of(
                    &Projection::default(),
                    &PhoneBots::default(),
                    &missions((ask > 0).then_some(ask)),
                )
            },
        },
        Kind {
            name: "automation",
            kind: LineKind::Automation,
            list: |ask| {
                TurnList::of(
                    &Projection::default(),
                    &PhoneBots::default(),
                    &automations((ask > 0).then_some(ask)),
                )
            },
        },
    ]
}

fn notifier() -> Notifier {
    Notifier::new(Rung::in_memory())
}

const MS: u64 = 1_790_000_000_000;

/// Rules 1, 3 and 5 for every kind: the first pass seeds; a line that
/// enters rings once, in its own words and under its own key, after the
/// settle window and not before; its leaving withdraws that notice where
/// it went; and the records of both name no text of the line.
#[test]
fn every_kind_of_line_rings_once_and_is_withdrawn_when_it_leaves() {
    for kind in kinds() {
        let name = kind.name;
        let mut notices = notifier();
        let at = Instant::now();
        assert_eq!(notices.observe(&(kind.list)(0), at, MS), Pass::default());
        let waiting = (kind.list)(5);
        assert_eq!(waiting.len(), 1, "{name}: the line is listed");
        let pass = notices.observe(&waiting, at, MS);
        assert!(pass.rings.is_empty(), "{name}: not before its moment");
        assert_eq!(notices.next_due(), Some(at + SETTLE));
        let pass = notices.observe(&waiting, at + SETTLE, MS);
        assert_eq!(pass.rings.len(), 1, "{name}");
        let ring = &pass.rings[0];
        let row = waiting.rows().next().unwrap();
        assert_eq!(ring.notice, row.notice, "{name}: its own words");
        assert_eq!(ring.notice.kind, kind.kind);
        assert_eq!(ring.rows, [row.key().clone()]);
        let sent = sent_record("phone", ring);
        assert_eq!(
            (&sent["kind"], &sent["line"], &sent["batch"]),
            (&json!("notice.sent"), &json!(name), &json!(1)),
            "{name}"
        );
        for text in [&ring.notice.title, &ring.notice.key.pane_id] {
            assert!(!sent.to_string().contains(text.as_str()), "{name}: {sent}");
        }
        // The log keeps every field: none is a name the sink masks, so the
        // opaque id still ties a send to its withdrawal.
        for field in sent.as_object().unwrap().keys() {
            assert!(
                !hide_memory::is_secret_field(field),
                "{name}: {field} is masked"
            );
        }
        assert_eq!(sent["line_id"], json!(opaque(&ring.notice.key)));
        notices.went(
            &ring.notice.key,
            Went {
                computer: false,
                phone: true,
            },
        );
        for later in [at + SETTLE, at + SETTLE * 5] {
            assert_eq!(
                notices.observe(&waiting, later, MS),
                Pass::default(),
                "{name}: once"
            );
        }

        let pass = notices.observe(&(kind.list)(0), at + SETTLE * 6, MS);
        assert_eq!(
            pass.withdrawn,
            [Withdrawn {
                key: row.key().clone(),
                kind: kind.kind,
                went: Went {
                    computer: false,
                    phone: true,
                },
                legacy: Default::default(),
            }],
            "{name}: withdrawn where it went"
        );
        let withdrawn = withdrawn_record(&pass.withdrawn[0]);
        assert!(!withdrawn.to_string().contains(&row.notice.title));
        assert_eq!(withdrawn["phone"], true);

        // A new ask is a new ring; the one rung never rings again.
        notices.observe(&(kind.list)(7), at + SETTLE * 7, MS);
        let pass = notices.observe(&(kind.list)(7), at + SETTLE * 8, MS);
        assert_eq!(pass.rings.len(), 1, "{name}: a new ask");
        notices.observe(&(kind.list)(0), at + SETTLE * 9, MS);
        notices.observe(&(kind.list)(7), at + SETTLE * 9, MS);
        assert_eq!(
            notices.observe(&(kind.list)(7), at + SETTLE * 10, MS),
            Pass::default(),
            "{name}: an ask rung rings no more"
        );
    }
}

/// Rule 2: a line is read again right before it rings; one that left the
/// list within its window, or came back on an ask rung meanwhile, rings
/// nothing.
#[test]
fn a_line_that_left_before_its_moment_rings_nothing() {
    for kind in kinds() {
        let name = kind.name;
        let mut notices = notifier();
        let at = Instant::now();
        notices.observe(&(kind.list)(0), at, MS);
        notices.observe(&(kind.list)(5), at, MS);
        let pass = notices.observe(&(kind.list)(0), at + SETTLE / 2, MS);
        assert_eq!(pass, Pass::default(), "{name}: nothing to withdraw");
        assert_eq!(notices.next_due(), None, "{name}: nothing pending");
        assert_eq!(
            notices.observe(&(kind.list)(0), at + SETTLE, MS),
            Pass::default(),
            "{name}"
        );
    }
}

/// Lines that enter within one settle window ring as one notice for 내
/// 차례, worded by its first line, which a phone of an older app is sent
/// in its place; it stands while any of its lines does and is withdrawn
/// when none does. A single line keeps its own words.
#[test]
fn lines_within_one_window_ring_as_one_notice_withdrawn_when_none_stands() {
    let mut notices = notifier();
    let at = Instant::now();
    let rows = |waiting: [bool; 3]| {
        let agents: Vec<Value> = waiting
            .iter()
            .enumerate()
            .map(|(index, waits)| agent(&format!("w1:p{index}"), *waits, 9))
            .collect();
        TurnList::of(
            &self::agents(&agents),
            &bots(&["desk:12:40"]),
            &OwnAsks::default(),
        )
    };
    notices.observe(
        &TurnList::of(
            &agents(&[
                agent("w1:p0", false, 1),
                agent("w1:p1", false, 1),
                agent("w1:p2", false, 1),
            ]),
            &PhoneBots::default(),
            &OwnAsks::default(),
        ),
        at,
        MS,
    );
    notices.observe(&rows([true, false, false]), at, MS);
    notices.observe(&rows([true, true, false]), at + SETTLE / 2, MS);
    let pass = notices.observe(&rows([true, true, false]), at + SETTLE, MS);
    assert_eq!(pass.rings.len(), 1, "one notice for the window");
    let ring = &pass.rings[0];
    assert_eq!(ring.notice.kind, LineKind::List);
    assert_eq!(ring.notice.count, 3, "two agents and the bot's question");
    assert_eq!(ring.notice.key.device_id, OWN_LIST);
    assert_eq!(ring.rows.len(), 3);
    assert_eq!(
        ring.notice.title, ring.lead.title,
        "worded by its first line"
    );
    assert_eq!(sent_record("desktop", ring)["batch"], 3);
    let batch = ring.notice.key.clone();
    notices.went(
        &batch,
        Went {
            computer: true,
            phone: false,
        },
    );

    let pass = notices.observe(&rows([false, true, false]), at + SETTLE * 2, MS);
    assert!(pass.withdrawn.is_empty(), "two of its lines still stand");
    let pass = notices.observe(
        &TurnList::of(
            &agents(&[
                agent("w1:p0", false, 1),
                agent("w1:p1", false, 1),
                agent("w1:p2", false, 1),
            ]),
            &PhoneBots::default(),
            &OwnAsks::default(),
        ),
        at + SETTLE * 3,
        MS,
    );
    assert_eq!(
        pass.withdrawn,
        [Withdrawn {
            key: batch,
            kind: LineKind::List,
            went: Went {
                computer: true,
                phone: false,
            },
            legacy: Default::default(),
        }]
    );

    // One line alone keeps its own words and key; the bot's question, back
    // on the ask the batch rang, rings no more.
    notices.observe(&rows([false, false, true]), at + SETTLE * 4, MS);
    let pass = notices.observe(&rows([false, false, true]), at + SETTLE * 5, MS);
    assert_eq!(pass.rings.len(), 1);
    assert_eq!(pass.rings[0].notice.kind, LineKind::Agent);
    assert_eq!(pass.rings[0].notice.key.pane_id, "w1:p2");
}

/// The first pass after a reset seeds: what stands then never rings and
/// every ask it stands for is kept rung, and its leaving still withdraws a
/// notice wherever one could stand from before.
#[test]
fn a_seeding_pass_rings_nothing_and_its_lines_still_close() {
    let mut notices = notifier();
    let at = Instant::now();
    let waiting = list(&[agent("w1:p1", true, 5)]);
    assert_eq!(notices.observe(&waiting, at, MS), Pass::default());
    assert_eq!(notices.observe(&waiting, at + SETTLE, MS), Pass::default());
    let pass = notices.observe(&list(&[agent("w1:p1", false, 6)]), at + SETTLE, MS);
    assert_eq!(pass.withdrawn.len(), 1);
    assert_eq!(
        pass.withdrawn[0].went,
        Went {
            computer: true,
            phone: true,
        }
    );
    notices.reset();
    assert!(!notices.seeded());
    assert_eq!(notices.observe(&waiting, at, MS), Pass::default());
    assert_eq!(
        notices.observe(&waiting, at + SETTLE, MS),
        Pass::default(),
        "an ask rung before the reset stays rung"
    );
}

/// An agent line whose root left the projection (a device that dropped)
/// keeps its notice through the grace, is the same line when it comes
/// back, and is withdrawn once the grace is over.
#[test]
fn an_agent_line_whose_root_vanished_keeps_its_notice_through_the_grace() {
    let mut notices = notifier();
    let at = Instant::now();
    notices.observe(&list(&[]), at, MS);
    let waiting = list(&[agent("w1:p1", true, 5)]);
    notices.observe(&waiting, at, MS);
    assert_eq!(notices.observe(&waiting, at + SETTLE, MS).rings.len(), 1);
    assert_eq!(
        notices.observe(&list(&[]), at + SETTLE, MS),
        Pass::default()
    );
    assert_eq!(
        notices.observe(&waiting, at + SETTLE * 2, MS),
        Pass::default(),
        "back: the same line, rung already"
    );
    notices.observe(&list(&[]), at + SETTLE * 3, MS);
    assert_eq!(
        notices.observe(&list(&[]), at + SETTLE * 3 + VANISHED_TTL - SETTLE, MS),
        Pass::default()
    );
    let pass = notices.observe(&list(&[]), at + SETTLE * 3 + VANISHED_TTL, MS);
    assert_eq!(pass.withdrawn.len(), 1, "the grace is over");
}

/// A second person's turn laid on a waiting root is a new ask: it rings the
/// line once more, in place of its notice, which still stands where the
/// first went.
#[test]
fn a_new_ask_on_a_rung_line_rings_it_once_more_in_place() {
    let declared = |turns: &[&str]| {
        let mut row = agent("w1:p1", true, 5);
        row["human_turn"] = json!({"id": turns[0], "own": false});
        row["raised"] = json!(
            turns
                .iter()
                .map(|id| json!({"subject": {
                    "cause": "human_turn", "id": id, "kind": "auth", "place": "login", "device": "mini",
                }}))
                .collect::<Vec<_>>()
        );
        list(&[row])
    };
    let mut notices = notifier();
    let at = Instant::now();
    notices.observe(&list(&[agent("w1:p1", false, 1)]), at, MS);
    notices.observe(&declared(&["A"]), at, MS);
    let first = notices.observe(&declared(&["A"]), at + SETTLE, MS);
    assert_eq!(first.rings.len(), 1);
    let key = first.rings[0].notice.key.clone();
    notices.went(
        &key,
        Went {
            computer: true,
            phone: false,
        },
    );
    notices.observe(&declared(&["A", "B"]), at + SETTLE * 2, MS);
    let again = notices.observe(&declared(&["A", "B"]), at + SETTLE * 3, MS);
    assert_eq!(again.rings.len(), 1);
    assert_eq!(again.rings[0].notice.key, key, "the same line's notice");
    assert_eq!(
        notices.observe(&declared(&["A", "B"]), at + SETTLE * 4, MS),
        Pass::default()
    );
    let pass = notices.observe(&list(&[agent("w1:p1", false, 9)]), at + SETTLE * 5, MS);
    assert_eq!(
        pass.withdrawn[0].went,
        Went {
            computer: true,
            phone: false,
        },
        "it still closes where the first went"
    );
}

/// A to-do's agent rests and Hide AI reads a question in that end: one ask
/// under two names, which rings once whichever came first and whether the
/// to-do comes to its agent or leaves it meanwhile, and never once it was
/// read. An agent that had no to-do rings for its question.
#[test]
fn a_rest_rings_under_one_of_its_names() {
    let of = |asks: &[&str], rest: &[&str], quiet: bool| {
        let mut row = agent("w1:p1", true, 5);
        row["state"] = json!({"ask_keys": asks, "rest_keys": rest, "quiet": quiet});
        list(&[row])
    };
    let both = ["rest", "question"];
    let rests = of(&["rest"], &["rest"], false);
    let read = of(&[], &["rest"], true);
    let held = of(&["rest"], &both, false);
    let alone = of(&["question"], &both, false);
    for (case, passes, rings) in [
        ("read in its end, then let go", [&rests, &held, &alone], 1),
        ("let go before it is read in", [&rests, &alone, &alone], 1),
        ("rung, then brought back", [&alone, &held, &alone], 1),
        ("read by the operator first", [&read, &held, &alone], 0),
    ] {
        let mut notices = notifier();
        let mut at = Instant::now();
        notices.observe(&list(&[agent("w1:p1", false, 1)]), at, MS);
        let mut rung = 0;
        for stands in passes {
            for _ in 0..2 {
                rung += notices.observe(stands, at, MS).rings.len();
                at += SETTLE;
            }
        }
        assert_eq!(rung, rings, "{case}");
    }
}

/// Rule 4 across a restart, through a real save and load: a line rung
/// before the daemon stopped is not rung again by the next daemon, even
/// when the list it seeds from did not have it yet; a new ask still rings.
#[test]
fn a_line_rung_before_a_restart_never_rings_again() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path();
    let at = Instant::now();
    let waiting = list(&[agent("w1:p1", true, 5)]);
    {
        let mut notices = Notifier::new(Rung::load(state));
        notices.observe(&list(&[]), at, MS);
        notices.observe(&waiting, at, MS);
        assert_eq!(notices.observe(&waiting, at + SETTLE, MS).rings.len(), 1);
        notices.save().expect("a write owed").run();
        assert!(notices.save().is_none(), "nothing new to write");
    }
    assert!(hide_kit::layout::notices_rung(state).is_file());

    let mut restarted = Notifier::new(Rung::load(state));
    assert_eq!(restarted.observe(&list(&[]), at, MS), Pass::default());
    restarted.observe(&waiting, at, MS);
    assert_eq!(
        restarted.observe(&waiting, at + SETTLE, MS),
        Pass::default(),
        "rung before the restart"
    );
    let next = list(&[agent("w1:p1", true, 8)]);
    restarted.observe(&next, at + SETTLE, MS);
    assert_eq!(
        restarted.observe(&next, at + SETTLE * 2, MS).rings.len(),
        1,
        "a new ask still rings"
    );
}

/// What a start lists that no Hide before it rang rings once, whether its
/// first list holds it or a later one: a line that waited for a place as the
/// last one ended, and one that began to wait since. One answered while Hide
/// was down does not, no line rings after another start, and where no one
/// could be told everything is seeded.
#[test]
fn a_start_rings_only_what_no_hide_before_it_could() {
    let at = Instant::now();
    let now = crate::mobile::now_ms();
    let (waited, stood, since_start) = (now - 60_000, now - 90_000, now + 60_000);
    let before = list(&[
        agent("w1:p1", true, waited),
        agent("w1:p2", true, stood),
        agent("w1:p3", true, waited),
    ]);
    let after = list(&[
        agent("w1:p1", true, waited),
        agent("w1:p2", true, stood),
        agent("w1:p3", false, waited),
        agent("w1:p4", true, since_start),
    ]);
    let rang = |notices: &mut Notifier| {
        let rings = notices.observe(&after, at, now).rings;
        assert!(rings.is_empty(), "after its moment");
        let rings = notices.observe(&after, at + SETTLE, now).rings;
        let rows = rings.into_iter().flat_map(|ring| ring.rows);
        let mut rows: Vec<String> = rows.map(|row| row.pane_id).collect();
        rows.sort();
        rows
    };
    for (told, listed_late) in [(true, false), (true, true), (false, false)] {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path();
        let mut last = Notifier::new(Rung::load(state));
        last.observe(&list(&[agent("w1:p2", true, stood)]), at, now);
        last.reach(false, at);
        last.observe(&before, at, now);
        if !told {
            last.reset();
        }
        last.save().expect("a write owed").run();

        let mut notices = Notifier::new(Rung::load(state));
        assert_eq!(notices.told(), told);
        if listed_late {
            notices.observe(&list(&[]), at, now);
        }
        let expected: &[&str] = if told { &["w1:p1", "w1:p4"] } else { &[] };
        assert_eq!(rang(&mut notices), expected, "listed late: {listed_late}");
        notices.save().expect("a write owed").run();
        let mut again = Notifier::new(Rung::load(state));
        assert_eq!(rang(&mut again), Vec::<String>::new(), "never twice");
    }
}

/// The time a line waits for a place is one time, whatever starts come in
/// between: past it no place rings it, listed by the first pass or later.
#[test]
fn a_wait_for_a_place_goes_on_through_starts_and_does_not_begin_again() {
    let at = Instant::now();
    let now = crate::mobile::now_ms();
    let ttl = VANISHED_TTL.as_millis() as u64;
    let waiting = list(&[agent("w1:p1", true, now)]);
    for (place_after, listed_late, rings) in [
        (ttl - 60_000, false, 1),
        (ttl - 60_000, true, 1),
        (ttl + 60_000, false, 0),
        (ttl + 60_000, true, 0),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path();
        let mut notices = Notifier::new(Rung::load(state));
        notices.observe(&list(&[]), at, now);
        notices.reach(false, at);
        notices.observe(&waiting, at, now);
        // A start each three minutes, and none has a place.
        for minutes in [3, 6, 9] {
            notices.save().expect("a write owed").run();
            notices = Notifier::new(Rung::load(state));
            notices.reach(false, at);
            notices.observe(&waiting, at, now + minutes * 60_000);
        }
        notices.save().expect("a write owed").run();

        let mut last = Notifier::new(Rung::load(state));
        let came = now + place_after;
        if listed_late {
            last.observe(&list(&[]), at, came);
        }
        last.observe(&waiting, at, came);
        let pass = last.observe(&waiting, at + SETTLE, came);
        assert_eq!(pass.rings.len(), rings, "{place_after}, late {listed_late}");
        let pass = last.observe(&waiting, at + SETTLE * 3, came);
        assert!(pass.rings.is_empty());
    }
}

/// The time a line waits is the wall clock's, which a computer asleep does
/// not stop: one that slept through it wakes to old news. A line that has a
/// place has no such time, and rings however long the computer slept.
#[test]
fn a_wait_for_a_place_goes_on_while_the_computer_sleeps() {
    let at = Instant::now();
    let slept = MS + 8 * 60 * 60 * 1000;
    let waiting = list(&[agent("w1:p1", true, 5)]);
    for (had_place, rings) in [(false, 0), (true, 1)] {
        let mut notices = notifier();
        notices.observe(&list(&[]), at, MS);
        notices.reach(had_place, at);
        notices.observe(&waiting, at, MS);
        notices.reach(true, at);
        let pass = notices.observe(&waiting, at + SETTLE, slept);
        assert_eq!(pass.rings.len(), rings, "had a place: {had_place}");
        assert_eq!(notices.next_due(), None);
    }
    // Its place went while the computer slept: its time runs from when it
    // entered. A clock set back in between gives it no more.
    for (woke, later, rings) in [(slept, slept, 0), (MS - 9_000_000, MS - 8_000_000, 0)] {
        let mut notices = notifier();
        notices.observe(&list(&[]), at, MS);
        notices.observe(&waiting, at, MS);
        notices.reach(false, at);
        notices.observe(&waiting, at, woke);
        notices.reach(true, at);
        let pass = notices.observe(&waiting, at + SETTLE, later);
        assert_eq!(pass.rings.len(), rings, "woke at {woke}");
    }
}

/// A line the list has not held yet since the last start waits on in the
/// file, so a start after that one still knows it.
#[test]
fn a_wait_whose_line_a_start_never_listed_is_kept_for_the_next() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path();
    let at = Instant::now();
    let now = crate::mobile::now_ms();
    let waiting = list(&[agent("w1:p1", true, now - 60_000)]);
    let mut notices = Notifier::new(Rung::load(state));
    notices.observe(&list(&[]), at, now);
    notices.reach(false, at);
    notices.observe(&waiting, at, now);
    notices.save().expect("a write owed").run();
    let mut between = Notifier::new(Rung::load(state));
    between.observe(&list(&[]), at, now);
    between.save().expect("a write owed").run();

    let mut last = Notifier::new(Rung::load(state));
    last.observe(&waiting, at, now);
    assert_eq!(last.observe(&waiting, at + SETTLE, now).rings.len(), 1);
}

/// The file says a line waits no longer before that line rings, so a Hide
/// killed as it rings leaves nothing for the next one to ring again.
#[test]
fn a_line_that_waited_is_no_longer_said_to_wait_when_it_rings() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path();
    let at = Instant::now();
    let now = crate::mobile::now_ms();
    let waiting = list(&[agent("w1:p1", true, now)]);
    let mut notices = Notifier::new(Rung::load(state));
    notices.observe(&list(&[]), at, now);
    notices.reach(false, at);
    notices.observe(&waiting, at, now);
    notices.save().expect("it waits").run();
    notices.reach(true, at + SETTLE);
    assert!(notices.observe(&waiting, at + SETTLE, now).rings.is_empty());
    notices.save().expect("it waits no longer").run();
    assert_eq!(
        notices.observe(&waiting, at + SETTLE * 2, now).rings.len(),
        1
    );
    drop(notices);

    let mut killed = Notifier::new(Rung::load(state));
    killed.observe(&waiting, at, now);
    assert_eq!(
        killed.observe(&waiting, at + SETTLE, now),
        Pass::default(),
        "rung before the kill"
    );
}

/// The ledger is capped: past the cap the ask rung first that no line
/// stands for is dropped first, a save keeps exactly the rest, and a later
/// write is never replaced by an earlier one that finished after it.
#[test]
fn the_rung_ledger_drops_the_oldest_finished_asks_at_its_cap() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path();
    let mut rung = Rung::load(state);
    let asks: Vec<String> = (0..=RUNG_CAP + 1)
        .map(|index| format!("ask-{index}"))
        .collect();
    rung.extend(&asks);
    rung.drop_finished(0, &HashSet::from(["ask-0".to_owned()]));
    assert_eq!(rung.len(), RUNG_CAP);
    assert!(rung.contains("ask-0"), "a standing ask is kept");
    assert!(
        !rung.contains("ask-1") && !rung.contains("ask-2"),
        "the oldest finished go"
    );
    assert!(rung.contains("ask-3") && rung.contains(&format!("ask-{}", RUNG_CAP + 1)));
    let full = rung.save(Vec::new(), HashSet::new(), None).unwrap();
    rung.extend(&["later".to_owned()]);
    let later = rung.save(Vec::new(), HashSet::new(), None).unwrap();
    later.run();
    full.run();
    let loaded = Rung::load(state);
    assert_eq!(
        loaded.len(),
        RUNG_CAP,
        "a file past the cap is read to its newest"
    );
    assert!(loaded.contains("later"), "the later write stands");
    assert!(!loaded.contains("ask-1"));
}

/// The phone's frame keeps at most `MAX_AUTOMATIONS`, but an automation past
/// it that stops for the operator stands in 내 차례 on the desktop, so it
/// rings too: the notifier reads the core's whole list, and a cap belongs to
/// a channel after it (structure review of 2026-12-04).
#[test]
fn an_automation_past_the_phones_cap_that_stops_for_the_operator_rings() {
    use hide_core::agent_state::phone::MAX_AUTOMATIONS;
    let last = MAX_AUTOMATIONS + 35;
    let list = |paused| {
        TurnList::of(
            &Projection::default(),
            &PhoneBots::default(),
            &automations_of(last + 1, last, paused),
        )
    };
    let mut notices = notifier();
    let at = Instant::now();
    notices.observe(&list(None), at, MS);
    notices.observe(&list(Some(5)), at, MS);
    let pass = notices.observe(&list(Some(5)), at + SETTLE, MS);
    assert_eq!(
        pass.rings
            .iter()
            .map(|ring| ring.notice.key.tag())
            .collect::<Vec<_>>(),
        [format!("hide:automation|auto-{last}")]
    );
}

/// The phone's frame keeps the newest `MAX_OPEN` running missions, but the
/// oldest one past it that waits on the operator stands in 내 차례 on the
/// desktop, so it rings too (structure review of 2026-12-04).
#[test]
fn a_mission_past_the_phones_cap_that_waits_on_the_operator_rings() {
    use hide_core::agent_state::phone::MAX_OPEN;
    let count = MAX_OPEN as u64 + 6;
    let list = |since| {
        TurnList::of(
            &Projection::default(),
            &PhoneBots::default(),
            &missions_of(count, since),
        )
    };
    let mut notices = notifier();
    let at = Instant::now();
    notices.observe(&list(None), at, MS);
    notices.observe(&list(Some(5)), at, MS);
    let pass = notices.observe(&list(Some(5)), at + SETTLE, MS);
    assert_eq!(
        pass.rings
            .iter()
            .map(|ring| ring.notice.key.tag())
            .collect::<Vec<_>>(),
        ["hide:mission|mission-1"]
    );
}

/// Rule 4 at the ledger's cap: an ask a listed line still stands for is
/// never dropped, however many others come after it, so the line never
/// rings again, a restart included; while every ask kept stands, a line
/// past the cap is refused and rings nothing; once lines finish, the
/// oldest finished asks make room and new work rings.
#[test]
fn a_standing_ask_survives_the_ledgers_cap_and_never_rings_again() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path();
    let at = Instant::now();
    let standing = agent("w1:p1", true, 5);
    let others: Vec<Value> = (0..RUNG_CAP + 8)
        .map(|index| agent(&format!("w2:p{index}"), true, 9))
        .collect();
    let mut notices = Notifier::new(Rung::load(state));
    notices.observe(&list(&[]), at, MS);
    let alone = list(std::slice::from_ref(&standing));
    notices.observe(&alone, at, MS);
    assert_eq!(notices.observe(&alone, at + SETTLE, MS).rings.len(), 1);

    // More lines than the ledger keeps come while the first still stands.
    // Answered: listed, waiting on no one.
    let answered: Vec<Value> = std::iter::once(standing.clone())
        .chain((0..RUNG_CAP + 8).map(|index| agent(&format!("w2:p{index}"), false, 10)))
        .collect();
    let answered = list(&answered);
    let crowded: Vec<Value> = std::iter::once(standing.clone()).chain(others).collect();
    let crowded = list(&crowded);
    notices.observe(&crowded, at + SETTLE, MS);
    let pass = notices.observe(&crowded, at + SETTLE * 2, MS);
    assert_eq!(pass.rings.len(), 1, "one batch of the others");
    assert_eq!(
        pass.rings[0].rows.len(),
        RUNG_CAP - 1,
        "as many as the ledger keeps beside the first; every ask stands, so the rest are refused"
    );
    assert_eq!(notices.rung.len(), RUNG_CAP);
    assert!(
        notices.rung.contains(
            &list(std::slice::from_ref(&standing))
                .rows()
                .next()
                .unwrap()
                .asks[0]
        )
    );
    // While every ask stands, the refused lines ring nothing, pass after pass.
    notices.observe(&crowded, at + SETTLE * 3, MS);
    assert!(
        notices
            .observe(&crowded, at + SETTLE * 4, MS)
            .rings
            .is_empty()
    );
    assert!(notices.out.len() <= 2);

    // They are answered; the first stands on, its ask kept, and rings nothing.
    let pass = notices.observe(&answered, at + SETTLE * 5, MS);
    assert!(pass.rings.is_empty());
    assert_eq!(notices.rung.len(), RUNG_CAP);
    assert_eq!(
        notices.observe(&alone, at + SETTLE * 7, MS),
        Pass::default(),
        "the standing line never rings again"
    );
    notices.save().expect("a write owed").run();

    let mut restarted = Notifier::new(Rung::load(state));
    assert_eq!(restarted.observe(&alone, at, MS), Pass::default());
    assert_eq!(restarted.observe(&alone, at + SETTLE, MS), Pass::default());
    let fresh = list(&[standing, agent("w3:p1", true, 11)]);
    restarted.observe(&fresh, at + SETTLE, MS);
    let pass = restarted.observe(&fresh, at + SETTLE * 2, MS);
    assert_eq!(
        pass.rings
            .iter()
            .map(|ring| ring.notice.key.pane_id.clone())
            .collect::<Vec<_>>(),
        ["w3:p1"],
        "new work still rings, and only it"
    );
}

/// Rule 3 across a restart: a batch shown before the daemon stopped is
/// withdrawn under its own tag once none of its lines stands, and a line's
/// own notice under its own, whether the lines were listed when the next
/// daemon first read the list or only came back after it; nothing rings
/// again.
#[test]
fn a_notice_shown_before_a_restart_is_withdrawn_under_its_own_tag_after_it() {
    let at = Instant::now();
    let two = list(&[agent("w1:p1", true, 5), agent("w1:p2", true, 5)]);
    let answered = list(&[agent("w1:p1", false, 6), agent("w1:p2", false, 6)]);
    for restored_late in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path();
        let batch = {
            let mut notices = Notifier::new(Rung::load(state));
            notices.observe(&list(&[]), at, MS);
            notices.observe(&two, at, MS);
            let pass = notices.observe(&two, at + SETTLE, MS);
            assert_eq!(pass.rings.len(), 1);
            let batch = pass.rings[0].notice.key.clone();
            assert_eq!(batch.device_id, OWN_LIST);
            notices.went(
                &batch,
                Went {
                    computer: true,
                    phone: true,
                },
            );
            notices.save().expect("a write owed").run();
            batch
        };

        let mut restarted = Notifier::new(Rung::load(state));
        if restored_late {
            // The first read lists no pane yet: the panes come back after it.
            assert_eq!(restarted.observe(&list(&[]), at, MS), Pass::default());
            assert_eq!(restarted.next_due(), Some(at + VANISHED_TTL));
            assert_eq!(restarted.observe(&two, at + SETTLE, MS), Pass::default());
        } else {
            assert_eq!(restarted.observe(&two, at, MS), Pass::default());
        }
        assert_eq!(
            restarted.observe(&two, at + SETTLE * 2, MS),
            Pass::default(),
            "rung before the restart"
        );
        let pass = restarted.observe(&answered, at + SETTLE * 3, MS);
        assert!(pass.rings.is_empty());
        assert_eq!(
            pass.withdrawn
                .iter()
                .map(|withdrawn| (withdrawn.key.clone(), withdrawn.went))
                .collect::<Vec<_>>(),
            [(
                batch,
                Went {
                    computer: true,
                    phone: true,
                }
            )],
            "the batch's own tag, where it went (restored late: {restored_late})"
        );
    }

    // A line's own notice, its pane brought back after the first read.
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path();
    let one = list(&[agent("w1:p1", true, 5)]);
    {
        let mut notices = Notifier::new(Rung::load(state));
        notices.observe(&list(&[]), at, MS);
        notices.observe(&one, at, MS);
        assert_eq!(notices.observe(&one, at + SETTLE, MS).rings.len(), 1);
        notices.save().expect("a write owed").run();
    }
    let mut restarted = Notifier::new(Rung::load(state));
    restarted.observe(&list(&[]), at, MS);
    assert_eq!(restarted.observe(&one, at + SETTLE, MS), Pass::default());
    let pass = restarted.observe(&list(&[agent("w1:p1", false, 6)]), at + SETTLE * 2, MS);
    assert_eq!(
        pass.withdrawn
            .iter()
            .map(|withdrawn| withdrawn.key.pane_id.as_str())
            .collect::<Vec<_>>(),
        ["w1:p1"]
    );
}

/// The vanished line's grace ends on the notifier's own deadline: the
/// follower's timer is told it, and the pass it runs then, with nothing
/// else changed, withdraws the notice.
#[test]
fn a_vanished_lines_grace_is_the_next_deadline_and_ends_in_its_withdrawal() {
    let mut notices = notifier();
    let at = Instant::now();
    notices.observe(&list(&[]), at, MS);
    let waiting = list(&[agent("w1:p1", true, 5)]);
    notices.observe(&waiting, at, MS);
    assert_eq!(notices.observe(&waiting, at + SETTLE, MS).rings.len(), 1);
    assert_eq!(notices.next_due(), None, "nothing to wait for");
    let gone_at = at + SETTLE * 2;
    assert_eq!(notices.observe(&list(&[]), gone_at, MS), Pass::default());
    let due = notices.next_due().expect("the grace's end");
    assert_eq!(due, gone_at + VANISHED_TTL);
    let pass = notices.observe(&list(&[]), due, MS);
    assert_eq!(pass.withdrawn.len(), 1);
    assert_eq!(notices.next_due(), None);
}

/// Each line belongs to the newest notice that rang for it: a standing
/// line rung again with a new line beside it, window after window, leaves
/// no older batch standing for it, so the notices that stand stay as few
/// as the lines listed.
#[test]
fn notices_that_stand_stay_as_few_as_the_lines_listed() {
    let mut notices = notifier();
    let at = Instant::now();
    notices.observe(&list(&[]), at, MS);
    let mut now = at;
    let mut withdrawn = 0;
    for round in 0..20u64 {
        let both = list(&[
            agent("w1:p1", true, 100 + round),
            agent("w2:p1", true, 100 + round),
        ]);
        notices.observe(&both, now, MS);
        now += SETTLE;
        let pass = notices.observe(&both, now, MS);
        assert_eq!(pass.rings.len(), 1, "round {round}");
        withdrawn += pass.withdrawn.len();
        // The second line is answered; the first stands on.
        let answered = list(&[
            agent("w1:p1", true, 100 + round),
            agent("w2:p1", false, 100 + round),
        ]);
        let pass = notices.observe(&answered, now, MS);
        withdrawn += pass.withdrawn.len();
        assert!(
            notices.out.len() <= 2,
            "round {round}: {} notices stand",
            notices.out.len()
        );
    }
    assert_eq!(withdrawn, 19, "each older batch was withdrawn");
    assert_eq!(notices.out.len(), 1);
}

/// Rule 4 at the cap for a line that is away: an ask of a line in its
/// grace, restored from the file or vanished in this run, is in use like a
/// listed one, so filling the ledger with new work never drops it, and the
/// line back in its grace rings nothing (review of #3528, R1).
#[test]
fn an_ask_of_a_line_in_its_grace_survives_the_cap() {
    let at = Instant::now();
    let first = agent("w1:p1", true, 5);
    let crowd = |waits: bool, at: u64, count: usize| -> Vec<Value> {
        (0..count)
            .map(|index| agent(&format!("w2:p{index}"), waits, at))
            .collect()
    };
    for restart in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path();
        let mut notices = Notifier::new(Rung::load(state));
        notices.observe(&list(&[]), at, MS);
        let alone = list(std::slice::from_ref(&first));
        notices.observe(&alone, at, MS);
        assert_eq!(notices.observe(&alone, at + SETTLE, MS).rings.len(), 1);
        // The ledger fills with others that are answered after; the first's
        // ask is the oldest of it.
        let waiting: Vec<Value> = std::iter::once(first.clone())
            .chain(crowd(true, 9, RUNG_CAP - 1))
            .collect();
        notices.observe(&list(&waiting), at + SETTLE, MS);
        assert_eq!(
            notices
                .observe(&list(&waiting), at + SETTLE * 2, MS)
                .rings
                .len(),
            1
        );
        let answered: Vec<Value> = std::iter::once(first.clone())
            .chain(crowd(false, 10, RUNG_CAP - 1))
            .collect();
        notices.observe(&list(&answered), at + SETTLE * 3, MS);
        assert_eq!(notices.rung.len(), RUNG_CAP);
        // The first goes away (its device dropped), and new work comes.
        let newcomer = agent("w3:p1", true, 11);
        let mut notices = if restart {
            notices.save().expect("a write owed").run();
            let mut restarted = Notifier::new(Rung::load(state));
            restarted.observe(&list(std::slice::from_ref(&newcomer)), at, MS);
            restarted
        } else {
            let away = list(std::slice::from_ref(&newcomer));
            notices.observe(&away, at + SETTLE * 4, MS);
            assert_eq!(
                notices.observe(&away, at + SETTLE * 5, MS).rings.len(),
                1,
                "the new work rings"
            );
            notices
        };
        assert_eq!(notices.rung.len(), RUNG_CAP, "restart: {restart}");
        // Back within the grace: the same line, rung already.
        let back = list(&[first.clone(), newcomer.clone()]);
        notices.observe(&back, at + SETTLE * 6, MS);
        assert!(
            notices.observe(&back, at + SETTLE * 8, MS).rings.is_empty(),
            "restart: {restart}: the first rings nothing"
        );
    }
}

/// A batch whose line ended before a restart is written without it, so
/// after the restart its last line's end withdraws it at once, not after
/// the ended line's grace (review of #3528, R2).
#[test]
fn a_batch_written_after_one_of_its_lines_ended_ends_with_its_last() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path();
    let at = Instant::now();
    let asking =
        |asks: &[&str]| TurnList::of(&Projection::default(), &bots(asks), &OwnAsks::default());
    let batch = {
        let mut notices = Notifier::new(Rung::load(state));
        notices.observe(&asking(&[]), at, MS);
        notices.observe(&asking(&["desk:12:1", "desk:12:2"]), at, MS);
        let pass = notices.observe(&asking(&["desk:12:1", "desk:12:2"]), at + SETTLE, MS);
        assert_eq!(pass.rings.len(), 1);
        notices.save().expect("a write owed").run();
        // One question answered: the batch now stands for the other alone.
        assert!(
            notices
                .observe(&asking(&["desk:12:2"]), at + SETTLE * 2, MS)
                .withdrawn
                .is_empty()
        );
        notices.save().expect("the batch's change is written").run();
        pass.rings[0].notice.key.clone()
    };
    let mut restarted = Notifier::new(Rung::load(state));
    restarted.observe(&asking(&["desk:12:2"]), at, MS);
    let pass = restarted.observe(&asking(&[]), at + SETTLE, MS);
    assert_eq!(
        pass.withdrawn
            .iter()
            .map(|withdrawn| &withdrawn.key)
            .collect::<Vec<_>>(),
        [&batch]
    );
}

/// The notices that stand never pass the cap, a first read after a restart
/// included, and a file at the cap is read back whole (review of #3528, R7).
#[test]
fn the_notices_that_stand_stay_within_the_cap_through_a_restart() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path();
    let at = Instant::now();
    let rows: Vec<Value> = (0..RUNG_CAP + 4)
        .map(|index| agent(&format!("w1:p{index}"), true, 5))
        .collect();
    let mut notices = Notifier::new(Rung::load(state));
    notices.observe(&list(&rows[..RUNG_CAP / 2]), at, MS);
    notices.save().expect("a write owed").run();
    let mut restarted = Notifier::new(Rung::load(state));
    restarted.observe(&list(&rows), at, MS);
    assert!(restarted.out.len() <= RUNG_CAP, "{}", restarted.out.len());
    restarted.save().expect("a write owed").run();
    let again = Notifier::new(Rung::load(state));
    assert_eq!(again.out.len(), restarted.out.len());
}

/// Rule 4 for a pane that asks again and again: an answered ask is
/// finished though its pane asks anew, so past the cap the oldest answered
/// asks make room and every new ask rings once, across a restart too
/// (review of #3528, R14).
#[test]
fn a_pane_that_asks_again_past_the_cap_rings_each_new_ask_once() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path();
    let mut at = Instant::now();
    let turn = |notices: &mut Notifier, stamp: u64, at: &mut Instant| -> usize {
        let asking = list(&[agent("w1:p1", true, stamp)]);
        notices.observe(&asking, *at, MS);
        *at += SETTLE;
        let rang = notices.observe(&asking, *at, MS).rings.len();
        *at += SETTLE;
        notices.observe(&list(&[agent("w1:p1", false, stamp + 1)]), *at, MS);
        rang
    };
    let mut notices = Notifier::new(Rung::load(state));
    notices.observe(&list(&[]), at, MS);
    for index in 0..=RUNG_CAP as u64 {
        assert_eq!(
            turn(&mut notices, 10 + index * 2, &mut at),
            1,
            "turn {index}"
        );
        assert!(notices.rung.len() <= RUNG_CAP);
    }
    assert_eq!(notices.rung.len(), RUNG_CAP);
    notices.save().expect("a write owed").run();

    let mut restarted = Notifier::new(Rung::load(state));
    restarted.observe(&list(&[]), at, MS);
    let next = 10 + (RUNG_CAP as u64 + 1) * 2;
    assert_eq!(turn(&mut restarted, next, &mut at), 1);
    assert_eq!(turn(&mut restarted, next + 2, &mut at), 1);
    assert_eq!(restarted.rung.len(), RUNG_CAP);
}

#[test]
fn notice_state_keeps_the_successor_batch_on_each_recipient_across_a_restart() {
    let directory = tempfile::tempdir().unwrap();
    let state_dir = directory.path();
    let at = Instant::now();
    let no_asks = list(&[
        agent("w1:p1", false, 1),
        agent("w1:p2", false, 1),
        agent("w1:p3", false, 1),
    ]);
    let ab = list(&[
        agent("w1:p1", true, 5),
        agent("w1:p2", true, 5),
        agent("w1:p3", false, 1),
    ]);
    let ac_and_b = list(&[
        agent("w1:p1", true, 8),
        agent("w1:p2", true, 5),
        agent("w1:p3", true, 8),
    ]);
    let ac = list(&[
        agent("w1:p1", true, 8),
        agent("w1:p2", false, 9),
        agent("w1:p3", true, 8),
    ]);
    let peer = Recipient::Peer("macbook".into());
    let phone = Recipient::Phone("phone".into());
    let other_phone = Recipient::Phone("other".into());
    let first_line_phone = Recipient::Phone("first-line".into());
    let mut notifier = Notifier::new(Rung::load(state_dir));
    notifier.observe(&no_asks, at, MS);
    notifier.observe(&ab, at, MS);
    let first = notifier.observe(&ab, at + SETTLE, MS).rings.remove(0);
    notifier.observe(&ac_and_b, at + SETTLE * 2, MS);
    let second = notifier
        .observe(&ac_and_b, at + SETTLE * 3, MS)
        .rings
        .remove(0);
    assert_eq!(first.lead.key, second.lead.key);
    assert_eq!(first.rows[1].pane_id, "w1:p2");
    assert_eq!(second.rows[1].pane_id, "w1:p3");
    for recipient in [&peer, &phone] {
        for ring in [&first, &second] {
            notifier.delivered(
                &ring.notice.key,
                recipient.clone(),
                ring.notice.key.tag(),
                true,
            );
        }
        let tags = notifier.tags_for(recipient);
        assert_eq!(tags.len(), 2);
        assert!(tags.contains(&first.notice.key.tag()));
        assert!(tags.contains(&second.notice.key.tag()));
    }
    // This phone has only ever seen the newer batch.
    notifier.delivered(
        &second.notice.key,
        other_phone.clone(),
        second.notice.key.tag(),
        true,
    );
    assert_eq!(notifier.tags_for(&other_phone), [second.notice.key.tag()]);
    let lead = first.lead.key.tag();
    for ring in [&first, &second] {
        notifier.delivered(
            &ring.notice.key,
            first_line_phone.clone(),
            lead.clone(),
            true,
        );
    }
    assert_eq!(notifier.tags_for(&first_line_phone), [lead.as_str()]);
    notifier.save().unwrap().run();

    // Older ledger fields, if present, are ignored on read and absent when rewritten.
    let path = notifier.rung.file.as_ref().unwrap().path.clone();
    let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    file["owed"] = json!(["ignore this old field"]);
    file["out"][0][1]["handed"] = json!(["ignore this old field"]);
    file["out"][0][1]["lead"] = json!("ignore this old field");
    std::fs::write(&path, file.to_string()).unwrap();
    let mut notifier = Notifier::new(Rung::load(state_dir));
    assert_eq!(notifier.tags_for(&peer).len(), 2);
    assert_eq!(notifier.tags_for(&phone).len(), 2);
    assert!(notifier.observe(&ac_and_b, at, MS).rings.is_empty());
    let expired = notifier.observe(&ac, at + SETTLE, MS).withdrawn;
    assert_eq!(
        expired.iter().map(|notice| &notice.key).collect::<Vec<_>>(),
        [&first.notice.key]
    );
    for recipient in [&peer, &phone, &other_phone] {
        assert_eq!(notifier.tags_for(recipient), [second.notice.key.tag()]);
    }
    assert_eq!(notifier.tags_for(&first_line_phone), [lead]);
    notifier.save().unwrap().run();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(saved.get("owed").is_none());
    assert!(saved["out"][0][1].get("lead").is_none());
    assert!(saved["out"][0][1].get("handed").is_none());
}

#[test]
fn notice_state_at_the_standing_cap_is_whole_and_a_byte_cut_is_incomplete() {
    let tags: Vec<_> = (0..RUNG_CAP).map(|n| format!("hide:list|{n}")).collect();
    let whole = notice_state(
        tags.clone(),
        hide_peer::protocol::core::MAX_NOTICE_STATE_BYTES,
    );
    assert!(whole.complete);
    assert_eq!(whole.tags, tags);
    let cut = notice_state(tags, 1024);
    assert!(!cut.complete);
    assert!(
        cut.tags.is_empty(),
        "the device must make no absence-based withdrawal"
    );
}
