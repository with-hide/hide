//! `보내기` on the sheet of a pane that asks (docs/ui-behavior/pane-asks.md):
//! what the agent's pane receives for each state it can be in, the answer the
//! sheet gets, and which questions the row still asks.

use super::open_asks::{ask, asking, ids, row};
use super::*;
use crate::model::{ThreadInputState, WaitingAnswersSnapshot};
use crate::runtime::AsksAnswerPayload;
use crate::runtime::session_thread::tests::GrantingTerminals;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};

const PAY: &str = "결제는 무엇을 먼저 붙일까요?";
const PICTURE: &str = "임시 그림으로 채울까요?";
const PUBLISH: &str = "이대로 공개해도 될까요?";
/// Two of the three questions, answered in one message.
const TWO: &str = "> [질문에 답함] 결제는 무엇을 먼저 붙일까요?\n\n토스 먼저요\n\n> [질문에 답함] 임시 그림으로 채울까요?\n\n알아서 정해 주세요";
const FIRST_REQUEST: &str = "11111111-1111-4111-8111-111111111111";
const SECOND_REQUEST: &str = "22222222-2222-4222-8222-222222222222";

type Answer = Result<ThreadInputState, &'static str>;
type Fake = Arc<crate::engine::fake::FakeEngine<'static>>;

/// How the engine answers words given to it.
type Take = dyn Fn() -> crate::engine::fake::Reply + Send + Sync;

fn takes() -> crate::engine::fake::Reply {
    crate::engine::fake::reply(())
}

/// The lead's pane with three questions waiting, over an engine that shows
/// `screen` and answers typed words with `take`.
fn pane(status: &str, screen: &'static str, take: Box<Take>) -> (Runtime, Fake) {
    let mut runtime = asking(vec![
        ask("m1", PAY, 1_000),
        ask("m2", PICTURE, 1_000),
        ask("m3", PUBLISH, 2_000),
    ]);
    runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
    let fake = crate::engine::fake::FakeEngine::start(move |method, _| match method {
        "read_screen" => crate::engine::fake::reply(crate::engine::PaneText {
            text: screen.to_owned(),
            truncated: false,
        }),
        "prompt_agent" => take(),
        other => panic!("only a read and words, got {other}"),
    });
    super::super::delivery::tests::set_live(&mut runtime, Some(&fake));
    observe(&mut runtime, status, 1);
    (runtime, fake)
}

/// The engine's next look at the lead: `status` under its sequence `seq`.
fn observe(runtime: &mut Runtime, status: &str, seq: u64) {
    let payload: SessionSnapshotPayload = serde_json::from_value(json!({
        "agents": [{"id": "lead", "pane_id": "lead", "agent": "claude", "agent_status": status,
            "state_change_seq": seq, "lineage_session": "s", "cwd": "/checkouts/fixture",
            "agent_session": {"kind": "id", "value": "lead-session"}}],
        "panes": [{"pane_id": "lead", "terminal_id": "t-lead"}],
    }))
    .unwrap();
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
    super::super::delivery::tests::read_nothing_waits(
        runtime.delivery_observations.get_mut("lead").unwrap(),
    );
    runtime.snapshot.navigator.agents = vec![row(status)];
    runtime.relay_open_asks();
}

fn payload(text: &str) -> AsksAnswerPayload {
    AsksAnswerPayload {
        pane_id: "lead".into(),
        session_id: "lead-session".into(),
        request_id: FIRST_REQUEST.into(),
        text: text.into(),
    }
}

/// Sends `payload` and gives the answer the sheet got.
fn send(runtime: &mut Runtime, payload: AsksAnswerPayload) -> Answer {
    let (tx, rx) = std::sync::mpsc::channel();
    runtime.answer_session_asks_answered(
        payload,
        Some(Arc::new(move |answer| tx.send(answer).unwrap())),
    );
    rx.try_recv().expect("the sheet is answered")
}

/// The words the pane received, each with whom they were typed as.
fn received(fake: &Fake) -> Vec<(String, String)> {
    let word = |call: &Value, key: &str| call[key].as_str().unwrap_or_default().to_owned();
    fake.calls_of("prompt_agent")
        .iter()
        .map(|call| (word(call, "text"), word(call, "by")))
        .collect()
}

fn once(text: &str) -> Vec<(String, String)> {
    vec![(text.to_owned(), "Letter".to_owned())]
}

fn open(runtime: &Runtime) -> Vec<String> {
    ids(&runtime.snapshot.navigator.agents[0])
}

fn waiting(runtime: &Runtime) -> Vec<WaitingAnswersSnapshot> {
    let asks = runtime.snapshot.navigator.agents[0].open_asks.as_ref();
    asks.map_or_else(Vec::new, |asks| asks.waiting.clone())
}

/// Rows 12, 17 and 19: at rest the message is typed once, as words an
/// approval would refuse; the questions it names leave the row at once, the
/// other stays, and the same answers sent again reach nothing.
#[test]
fn answers_at_rest_are_typed_once_and_leave_the_question_not_answered() {
    use crate::product_analytics::{Event, Feature};
    let (mut runtime, fake) = pane("idle", "", Box::new(takes));
    let statistics = Arc::new(RecordedStatistics::default());
    runtime.install_product_analytics(statistics.clone());
    let counted = || -> Vec<Event> {
        let events = statistics.take().into_iter();
        events
            .filter(|event| matches!(event, Event::FeatureUsed { .. }))
            .collect()
    };
    counted();
    assert_eq!(open(&runtime), ["m1", "m2", "m3"]);

    assert_eq!(send(&mut runtime, payload(TWO)), Ok(ThreadInputState::Sent));
    assert_eq!(received(&fake), once(TWO));
    assert_eq!(open(&runtime), ["m3"]);
    let used = Event::FeatureUsed {
        feature: Feature::PaneAnswer,
    };
    assert_eq!(counted(), [used]);

    // The same press from another window, before the session's record says it.
    assert_eq!(send(&mut runtime, payload(TWO)), Err("asks_settled"));
    assert_eq!(received(&fake), once(TWO));
}

/// Row 19: the question the turn ended on, which Hide AI's reading of that end
/// holds on its own, leaves with the answers and the one left leads the row;
/// what the next turn ends on is asked anew.
#[test]
fn the_question_a_turn_ended_on_leaves_with_its_answer() {
    let (mut runtime, _fake) = pane("idle", "", Box::new(takes));
    let end_on_question = |runtime: &mut Runtime, turn: u64| {
        let mut ended = row("idle");
        ended.demand = "question".into();
        ended.turn.number = turn;
        crate::agent_state::derive_from_axes(&mut ended);
        runtime.snapshot.navigator.agents = vec![ended];
        runtime.relay_open_asks();
    };
    let lead = |runtime: &Runtime| {
        let row = &runtime.snapshot.navigator.agents[0];
        let kept = match &row.ask_subject {
            Some(crate::model::AskSubject::OpenAsk { id, .. }) => Some(id.clone()),
            _ => None,
        };
        (row.demand.clone(), kept)
    };
    end_on_question(&mut runtime, 7);
    assert_eq!(lead(&runtime), ("question".into(), None));

    assert_eq!(send(&mut runtime, payload(TWO)), Ok(ThreadInputState::Sent));
    assert_eq!(lead(&runtime), ("question".into(), Some("m3".into())));
    end_on_question(&mut runtime, 7);
    assert_eq!(
        lead(&runtime),
        ("question".into(), Some("m3".into())),
        "the engine sending the same turn again asks nothing new"
    );

    end_on_question(&mut runtime, 8);
    assert_eq!(lead(&runtime), ("question".into(), None));
}

/// Row 13: at work the answers wait in the pane's line, drawn beside their
/// questions, and go once at the agent's rest.
#[test]
fn answers_at_work_wait_and_go_once_when_the_agent_rests() {
    let (mut runtime, fake) = pane("working", "", Box::new(takes));
    assert_eq!(
        send(&mut runtime, payload(TWO)),
        Ok(ThreadInputState::Queued)
    );
    let held = waiting(&runtime);
    assert_eq!(held.len(), 1);
    assert_eq!((held[0].text.as_str(), held[0].paused), (TWO, false));
    assert_eq!(open(&runtime), ["m1", "m2", "m3"], "asked until it goes");
    assert_eq!(
        send(&mut runtime, payload(TWO)),
        Err("asks_settled"),
        "an answer waiting already is not queued again"
    );
    runtime.send_queued_lines(unix_milliseconds());
    assert_eq!(received(&fake), []);

    observe(&mut runtime, "idle", 2);
    let now = unix_milliseconds();
    runtime.send_queued_lines(now);
    runtime.send_queued_lines(now + 3_000);
    assert_eq!(received(&fake), once(TWO));
    assert_eq!(
        (open(&runtime), waiting(&runtime)),
        (vec!["m3".into()], vec![])
    );
}

/// Rows 13 and 23: the answers in the pane's line are looked at again before
/// they are typed. A session that took the other's place, or a question
/// settled meanwhile, stops them with the reason; they stay on the row to be
/// taken back, with no question left beside them too.
#[test]
fn waiting_answers_whose_question_or_session_is_gone_are_never_typed() {
    type Change = fn(&mut Runtime);
    let cases: [(&str, Change); 3] = [
        ("another session", |runtime| {
            runtime.snapshot.navigator.agents[0].session_id = Some("another".into());
        }),
        (
            "another session, with nothing keeping the questions",
            |runtime| {
                runtime.snapshot.navigator.agents[0].session_id = Some("another".into());
                runtime.ai_settings.as_mut().unwrap().agent_summary = false;
            },
        ),
        ("answered elsewhere", |runtime| {
            runtime.snapshot.link_summaries.as_mut().unwrap().projects =
                super::open_asks::summaries(Vec::new());
        }),
    ];
    for (case, change) in cases {
        let (mut runtime, fake) = pane("working", "", Box::new(takes));
        send(&mut runtime, payload(TWO)).unwrap();
        observe(&mut runtime, "idle", 2);
        change(&mut runtime);
        runtime.relay_open_asks();
        let now = unix_milliseconds();
        runtime.send_queued_lines(now);
        runtime.send_queued_lines(now + 3_000);
        assert_eq!(received(&fake), [], "{case}");
        let held = waiting(&runtime);
        assert_eq!(held.len(), 1, "{case}");
        assert_eq!(
            (
                held[0].paused,
                held[0].failure,
                held[0].session_id.as_deref()
            ),
            (
                true,
                Some(crate::input_queue::Failure::AsksSettled),
                Some("lead-session")
            ),
            "{case}"
        );
    }
}

/// Just after a restart nothing says yet which questions wait, so the
/// answers wait for the record and go once it is read.
#[test]
fn waiting_answers_wait_for_a_record_not_read_yet() {
    let (mut runtime, fake) = pane("working", "", Box::new(takes));
    send(&mut runtime, payload(TWO)).unwrap();
    let read = runtime.snapshot.link_summaries.take();
    observe(&mut runtime, "idle", 2);
    let now = unix_milliseconds();
    runtime.send_queued_lines(now);
    assert_eq!(received(&fake), []);
    runtime.snapshot.link_summaries = read;
    runtime.relay_open_asks();
    assert_eq!(
        (waiting(&runtime)[0].paused, waiting(&runtime)[0].failure),
        (false, None)
    );
    runtime.send_queued_lines(now + 3_000);
    assert_eq!(received(&fake), once(TWO));
}

/// Row 14: a waiting line on its way into the terminal says so, and one whose
/// typing was never answered says that nobody knows, so neither is offered
/// as one that can simply be taken back or sent again.
#[test]
fn waiting_answers_say_when_they_are_on_their_way_or_may_have_landed() {
    let lost = || crate::engine::fake::unanswered("gone");
    let (mut runtime, fake) = pane("working", "", Box::new(lost));
    send(&mut runtime, payload(TWO)).unwrap();
    assert!(!waiting(&runtime)[0].typing);

    let taken = runtime.input_queue.queues.take("lead", None, Some(1));
    assert!(taken.is_some());
    runtime.relay_open_asks();
    assert!(waiting(&runtime)[0].typing);
    runtime
        .input_queue
        .queues
        .panes
        .get_mut("lead")
        .unwrap()
        .typing = None;

    observe(&mut runtime, "idle", 2);
    runtime.send_queued_lines(unix_milliseconds());
    assert_eq!(received(&fake).len(), 1);
    let held = waiting(&runtime);
    assert_eq!(
        (held[0].typing, held[0].paused, held[0].failure),
        (false, true, Some(crate::input_queue::Failure::Uncertain))
    );
}

/// Row 16: waiting answers that meet words left in the terminal stop there
/// and say so, until a key there may have changed them.
#[test]
fn waiting_answers_say_they_stopped_at_words_left_in_the_terminal() {
    const TYPED: &str =
        include_str!("../../../../hide-agent-adapter/tests/fixtures/composer/claude-1-typed.ansi");
    let (mut runtime, fake) = pane("working", TYPED, Box::new(takes));
    super::super::delivery::tests::trust_claude(&mut runtime, "2.1.0");
    send(&mut runtime, payload(TWO)).unwrap();
    observe(&mut runtime, "idle", 2);
    runtime.send_queued_lines(unix_milliseconds());
    assert_eq!(received(&fake), []);
    let held = waiting(&runtime);
    assert_eq!((held[0].paused, held[0].over_words), (true, true));

    runtime
        .delivery_observations
        .get_mut("lead")
        .unwrap()
        .input_generation += 1;
    runtime.follow_leftovers();
    assert!(!waiting(&runtime)[0].over_words);
}

/// `이어 보내기` sends on the pane's whole line, so the row offers it for
/// answers alone: not past a message written in the conversation, and not
/// past answers that may have landed, which it would type a second time.
#[test]
fn stopped_answers_are_sent_on_from_the_row_only_with_nothing_else_stopped() {
    use crate::input_queue::Failure;
    let resumes = |message: bool, failure: Option<Failure>| {
        let (mut runtime, _) = pane("working", "", Box::new(takes));
        if message {
            runtime
                .queue_input(
                    "lead",
                    "앞서 보낸 말".into(),
                    Vec::new(),
                    0,
                    SECOND_REQUEST.into(),
                )
                .unwrap();
        }
        send(&mut runtime, payload(TWO)).unwrap();
        assert!(!waiting(&runtime)[0].resumes, "it is not stopped yet");
        let queue = runtime.input_queue.queues.panes.get_mut("lead").unwrap();
        queue.paused = true;
        queue.lines[0].failure = failure;
        runtime.relay_open_asks();
        waiting(&runtime)[0].resumes
    };
    assert!(resumes(false, None));
    assert!(resumes(false, Some(Failure::DeviceUnreachable)));
    assert!(!resumes(false, Some(Failure::Uncertain)));
    assert!(!resumes(true, None));
    assert!(!resumes(true, Some(Failure::Uncertain)));
}

fn take_back(runtime: &mut Runtime, ids: &[u64]) -> Answer {
    let (tx, rx) = std::sync::mpsc::channel();
    let reply: crate::runtime::ThreadInputReply = Arc::new(move |answer| tx.send(answer).unwrap());
    runtime.take_back_asks_answers(
        crate::runtime::AsksTakeBackPayload {
            pane_id: "lead".into(),
            request_id: "take-back".into(),
            ids: ids.to_vec(),
        },
        Some(&reply),
    );
    rx.try_recv().expect("the press is answered")
}

/// Row 14: `취소` takes the waiting answers out of the line, so nothing is
/// typed, and their questions can be answered again.
#[test]
fn waiting_answers_taken_back_never_go_and_can_be_sent_again() {
    let (mut runtime, fake) = pane("working", "", Box::new(takes));
    send(&mut runtime, payload(TWO)).unwrap();
    let line = waiting(&runtime)[0].line;
    // One on its way into the terminal, or gone, takes nothing back: the
    // sheet would otherwise send the same words twice.
    runtime
        .input_queue
        .queues
        .panes
        .get_mut("lead")
        .unwrap()
        .typing = Some(line);
    assert_eq!(take_back(&mut runtime, &[line]), Err("in_flight"));
    runtime
        .input_queue
        .queues
        .panes
        .get_mut("lead")
        .unwrap()
        .typing = None;
    assert_eq!(take_back(&mut runtime, &[line, line + 1]), Err("in_flight"));
    assert_eq!(waiting(&runtime).len(), 1);
    assert_eq!(
        take_back(&mut runtime, &[line]),
        Ok(ThreadInputState::TakenBack)
    );
    assert_eq!(waiting(&runtime), []);

    observe(&mut runtime, "idle", 2);
    runtime.send_queued_lines(unix_milliseconds());
    assert_eq!(received(&fake), []);
    assert_eq!(send(&mut runtime, payload(TWO)), Ok(ThreadInputState::Sent));
    assert_eq!(received(&fake), once(TWO));
}

/// Row 15: an approval on the agent's screen takes no answers: not at the
/// press, not when it comes up between the press and the typing, and not
/// while the answers wait in line.
#[test]
fn an_approval_on_the_screen_takes_no_answers() {
    let (mut runtime, fake) = pane("blocked", "", Box::new(takes));
    assert_eq!(send(&mut runtime, payload(TWO)), Err("agent_asking"));
    assert_eq!(received(&fake), []);
    assert_eq!((open(&runtime).len(), waiting(&runtime)), (3, vec![]));

    // The engine sees the approval the core has not heard of yet: it types
    // nothing, and the answers do not wait behind it either.
    let raced = || crate::engine::fake::refused("agent_blocked", "asking");
    let (mut runtime, _) = pane("idle", "", Box::new(raced));
    assert_eq!(send(&mut runtime, payload(TWO)), Err("agent_asking"));
    assert_eq!((open(&runtime).len(), waiting(&runtime)), (3, vec![]));

    let (mut runtime, fake) = pane("working", "", Box::new(takes));
    send(&mut runtime, payload(TWO)).unwrap();
    observe(&mut runtime, "blocked", 2);
    runtime.send_queued_lines(unix_milliseconds());
    assert_eq!(received(&fake), []);
    assert_eq!(waiting(&runtime).len(), 1);
}

/// Row 16: words left in the terminal's input stay as they are and the
/// answers are not typed over them.
#[test]
fn answers_are_not_typed_over_words_left_in_the_terminal() {
    const TYPED: &str =
        include_str!("../../../../hide-agent-adapter/tests/fixtures/composer/claude-1-typed.ansi");
    let (mut runtime, fake) = pane("idle", TYPED, Box::new(takes));
    super::super::delivery::tests::trust_claude(&mut runtime, "2.1.0");
    assert_eq!(send(&mut runtime, payload(TWO)), Err("terminal_holds"));
    assert_eq!(received(&fake), []);
    assert_eq!((open(&runtime).len(), waiting(&runtime)), (3, vec![]));
}

/// Row 16 on an agent version Hide has not seen empty yet, as each daily
/// update is: keys nobody submitted and words on the screen hold the answers,
/// words typed and erased do not, and a screen alone, which that version may
/// draw otherwise, does not either.
#[test]
fn words_left_in_a_version_not_proven_yet_hold_the_answers_too() {
    const TYPED: &str =
        include_str!("../../../../hide-agent-adapter/tests/fixtures/composer/claude-1-typed.ansi");
    const ERASED: &str =
        include_str!("../../../../hide-agent-adapter/tests/fixtures/composer/claude-2-erased.ansi");
    let sent = Ok(ThreadInputState::Sent);
    for (screen, keys, answer) in [
        (TYPED, true, Err("terminal_holds")),
        (ERASED, true, sent),
        (TYPED, false, sent),
    ] {
        let (mut runtime, fake) = pane("idle", screen, Box::new(takes));
        let observation = runtime.delivery_observations.get_mut("lead").unwrap();
        observation.last_input_at_unix_ms = if keys { unix_milliseconds() } else { 0 };
        assert_eq!(observation.unsent_draft(), keys);
        assert_eq!(send(&mut runtime, payload(TWO)), answer);
        assert_eq!(received(&fake).len(), usize::from(answer.is_ok()));
    }
}

/// Row 17: a second press while the first one's words are on their way.
#[test]
fn a_second_press_while_the_answers_are_on_their_way_types_nothing() {
    let (mut runtime, fake) = pane("idle", "", Box::new(takes));
    let terminals = Arc::new(GrantingTerminals::default());
    terminals.hold.store(true, Ordering::SeqCst);
    runtime.set_terminals(Arc::clone(&terminals) as _);
    let shared = SharedRuntime::new(runtime);
    shared.lock().unwrap().worker_context = Some(RuntimeWorkerContext {
        runtime: shared.weak(),
        notifier: ChangeNotifier::noop(),
    });
    let (tx, rx) = std::sync::mpsc::channel();
    let press = |request: &str| {
        let tx = tx.clone();
        let mut payload = payload(TWO);
        payload.request_id = request.into();
        shared.lock().unwrap().answer_session_asks_answered(
            payload,
            Some(Arc::new(move |answer: Answer| tx.send(answer).unwrap())),
        );
    };
    press(FIRST_REQUEST);
    wait_for("the first press's permit", || {
        terminals.held.lock().unwrap().is_some()
    });
    press(SECOND_REQUEST);
    let answer = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(answer(), Err("in_flight"));
    terminals.held.lock().unwrap().take().unwrap()(Ok(()));
    assert_eq!(answer(), Ok(ThreadInputState::Sent));
    assert_eq!(received(&fake), once(TWO));
}

/// Row 23, past the press: a question settled elsewhere while the words are
/// on their way takes the whole message back, nothing typed.
#[test]
fn a_question_settled_while_the_answers_are_on_their_way_types_nothing() {
    let (mut runtime, fake) = pane("idle", "", Box::new(takes));
    let terminals = Arc::new(GrantingTerminals::default());
    terminals.hold.store(true, Ordering::SeqCst);
    runtime.set_terminals(Arc::clone(&terminals) as _);
    let shared = SharedRuntime::new(runtime);
    let (tx, rx) = std::sync::mpsc::channel();
    {
        let mut runtime = shared.lock().unwrap();
        runtime.worker_context = Some(RuntimeWorkerContext {
            runtime: shared.weak(),
            notifier: ChangeNotifier::noop(),
        });
        runtime.answer_session_asks_answered(
            payload(TWO),
            Some(Arc::new(move |answer: Answer| tx.send(answer).unwrap())),
        );
    }
    wait_for("the press's permit", || {
        terminals.held.lock().unwrap().is_some()
    });
    shared
        .lock()
        .unwrap()
        .ingest_link_summaries(super::open_asks::summaries(vec![ask("m3", PUBLISH, 2_000)]));
    terminals.held.lock().unwrap().take().unwrap()(Ok(()));
    let answer = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(answer, Err("asks_settled"));
    assert_eq!(received(&fake), []);
}

/// An agent that began to work before the words went takes them at its rest,
/// as one already at work does.
#[test]
fn answers_that_meet_an_agent_just_begun_to_work_wait_for_its_rest() {
    let working = Arc::new(AtomicBool::new(true));
    let take = {
        let working = Arc::clone(&working);
        move || match working.load(Ordering::SeqCst) {
            true => crate::engine::fake::refused("agent_not_ready", "working"),
            false => takes(),
        }
    };
    let (mut runtime, fake) = pane("idle", "", Box::new(take));
    assert_eq!(
        send(&mut runtime, payload(TWO)),
        Ok(ThreadInputState::Queued)
    );
    assert_eq!(waiting(&runtime).len(), 1);
    working.store(false, Ordering::SeqCst);
    observe(&mut runtime, "idle", 3);
    runtime.send_queued_lines(unix_milliseconds());
    assert_eq!(received(&fake).len(), 2, "refused, then taken");
    assert_eq!(
        (open(&runtime), waiting(&runtime)),
        (vec!["m3".into()], vec![])
    );
}

/// An engine that never answered may have typed the words: the sheet hears
/// that, the answers wait nowhere, and the questions stay for the record to
/// settle.
#[test]
fn answers_whose_typing_was_never_answered_are_not_typed_again() {
    let lost = || crate::engine::fake::unanswered("gone");
    let (mut runtime, fake) = pane("idle", "", Box::new(lost));
    assert_eq!(send(&mut runtime, payload(TWO)), Err("uncertain"));
    assert_eq!(waiting(&runtime), []);
    observe(&mut runtime, "idle", 2);
    runtime.send_queued_lines(unix_milliseconds());
    assert_eq!(received(&fake).len(), 1);
    assert_eq!(open(&runtime).len(), 3);
}

/// Row 18: a pane whose device is away, whose agent sleeps, that closed or
/// that runs another session now takes nothing, and the sheet hears why; so
/// does a message that names no question.
#[test]
fn a_pane_that_cannot_take_answers_says_why_and_types_nothing() {
    type Change = fn(&mut Runtime, &mut AsksAnswerPayload);
    let cases: [(&str, Change); 6] = [
        ("device_unreachable", |runtime, _| {
            let observation = runtime.delivery_observations.get_mut("lead").unwrap();
            observation.actor.device_id = "away".into();
        }),
        ("asleep", |runtime, _| {
            runtime.snapshot.navigator.agents[0].sleep = Some(crate::model::AgentSleepSnapshot {
                state: crate::model::SleepState::Sleeping,
                reason: None,
                since_unix_ms: 1_000,
                progress: None,
                cause: None,
                wait: None,
            });
        }),
        ("pane_gone", |runtime, _| {
            runtime.snapshot.navigator.agents.clear();
        }),
        ("pane_changed", |runtime, _| {
            runtime.snapshot.navigator.agents[0].session_id = Some("another".into());
        }),
        ("invalid_request", |_, payload| {
            payload.text = "토스 먼저요".into();
        }),
        ("too_long", |_, payload| {
            payload.text = format!("{TWO}{}", "가".repeat(crate::operator_input::LIMIT_BYTES));
        }),
    ];
    for (reason, change) in cases {
        let (mut runtime, fake) = pane("idle", "", Box::new(takes));
        let mut payload = payload(TWO);
        change(&mut runtime, &mut payload);
        assert_eq!(send(&mut runtime, payload), Err(reason));
        assert_eq!(received(&fake), [], "{reason}");
        assert!(runtime.input_queue_snapshot("lead").is_none(), "{reason}");
    }
}
