//! A Hide Bot thread judged as one conversation of the label pipeline (PRD
//! bot-thread-analysis D-01 to D-04, D-12, B6 to B10, B14, B15, B18 to B20),
//! driven through the worker with the thread's items in memory, a real
//! links ledger and a scripted model, as `super`'s session tests are.

use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hide_session::label_transcript::{LabelTranscript, LabelTranscriptRequest};
use serde_json::{Value, json};

use super::super::thread::{
    RelayQuestion, ThreadFacts, ThreadNews, ThreadTranscript, ThreadTurn, events_after,
};
use super::super::worker::{LabelWorker, ReadFailure, ThreadLabel, TranscriptSource};
use super::{Harness, Links, settle};
use crate::desk::AdapterId;
use crate::labels::analysis::LabelEnd;
use crate::links::ledger::{LedgerAnswer, LedgerCall, MissedKind, SessionIdentity};
use crate::model::{DeskItem, DeskThreadOpener};
use crate::suggestions::ledger::Signal;
use crate::suggestions::worker::{Command, SuggestionClient};

const THREAD: u64 = 75;
const PLACE: &str = "/work/app";

/// The desk's side of a thread: its items, what names it, the questions its
/// last reply was handed, and each read the worker asked for.
#[derive(Default)]
struct Desk {
    items: Mutex<Vec<DeskItem>>,
    relay: Mutex<Option<(u64, Vec<RelayQuestion>)>>,
    /// The words the turn that runs has written so far.
    running: Mutex<Option<String>>,
    reads: Mutex<Vec<Option<u64>>>,
}

impl Desk {
    fn push(&self, item: DeskItem) {
        self.items.lock().unwrap().push(item);
    }
}

impl TranscriptSource for Desk {
    fn read(&self, _request: &LabelTranscriptRequest) -> Result<LabelTranscript, ReadFailure> {
        Err(ReadFailure::Refused("no_panes".into()))
    }

    fn read_thread(
        &self,
        number: u64,
        after: Option<u64>,
    ) -> Result<ThreadTranscript, ReadFailure> {
        assert_eq!(number, THREAD);
        self.reads.lock().unwrap().push(after);
        let (events, checkpoint, unanswered) = events_after(&self.items.lock().unwrap(), after);
        Ok(ThreadTranscript {
            events,
            checkpoint,
            unanswered,
            facts: ThreadFacts {
                bot: "bot-2".into(),
                bot_name: "지킬".into(),
                title: "시안 두 개 만들어줘".into(),
                places: vec![(super::LOCAL_TARGET.into(), PLACE.into())],
            },
            relay: self.relay.lock().unwrap().clone(),
            running: self.running.lock().unwrap().clone(),
        })
    }
}

fn now() -> u64 {
    crate::links::now_ms()
}

fn user(id: u64, text: &str) -> DeskItem {
    DeskItem::User {
        id,
        text: text.into(),
        at_ms: now(),
        mentions: Vec::new(),
        attachments: Vec::new(),
        author: DeskThreadOpener::default(),
        intent: None,
        spoken: false,
        call: None,
    }
}

fn reply(id: u64, text: &str) -> DeskItem {
    serde_json::from_value(json!({
        "kind": "reply", "id": id, "agent": AdapterId::CLAUDE, "text": text,
        "at_ms": now(), "state": "done",
    }))
    .unwrap()
}

fn letter(id: u64, name: &str, body: &str) -> DeskItem {
    DeskItem::Letter {
        thread: None,
        id,
        agent_id: "agent-9".into(),
        pane_id: "w1:p9".into(),
        name: name.into(),
        letter_kind: "request".into(),
        line: body.into(),
        body: body.into(),
        letter_id: "letter-9".into(),
        at_ms: now(),
        agent_kind: None,
        mark: None,
    }
}

/// A worker reading `desk`, writing a real links ledger and handing its
/// suggestions to a test client.
struct Bench {
    worker: LabelWorker,
    woken: Receiver<()>,
    client: crate::links::worker::LinkClient,
    suggestions: Receiver<Command>,
    _links: Links,
}

fn bench(harness: &Harness, desk: &Arc<Desk>, store: Arc<super::LabelStore>) -> Bench {
    let (client, links) = harness.links();
    let (suggestion_client, suggestions) = SuggestionClient::for_test();
    let (worker, woken) = harness.spawn_with_handles(
        store,
        super::LOCAL_TARGET,
        "local.sock",
        Arc::clone(desk) as Arc<dyn TranscriptSource>,
        Arc::new(Mutex::new(Some(client.clone()))),
        Arc::new(Mutex::new(Some(suggestion_client))),
    );
    Bench {
        worker,
        woken,
        client,
        suggestions,
        _links: links,
    }
}

impl Bench {
    /// The desk says the thread's turn started (`working`) or ended, and the
    /// worker runs until the model was asked `calls` times in all: a turn's
    /// end waits for its record's context, which the links worker fills
    /// after a first miss (`CONTEXT_READ_RETRY`), so the clock is moved on.
    fn turn(&mut self, harness: &Harness, working: bool, seq: u64, calls: usize) {
        self.worker.observe_threads(
            ThreadNews {
                turns: vec![(THREAD, ThreadTurn { working, seq })],
                gone: Vec::new(),
            },
            Instant::now(),
            now(),
        );
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            settle(&mut self.worker, &self.woken);
            if harness.backend.calls() >= calls {
                break;
            }
            assert!(Instant::now() < deadline, "the model was not asked");
            let _ = self.woken.recv_timeout(Duration::from_millis(100));
            self.worker.tick(Instant::now() + Duration::from_secs(1));
        }
        settle(&mut self.worker, &self.woken);
    }

    /// The thread's record once the links worker wrote what `ready` waits
    /// for: its updates are applied on its own thread, after the worker
    /// queued them.
    fn record(
        &self,
        ready: impl Fn(&crate::links::ledger::SessionRecord) -> bool,
    ) -> crate::links::ledger::SessionRecord {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let read = self.client.call(LedgerCall::Record(SessionIdentity::thread(
                super::LOCAL_TARGET,
                THREAD,
            )));
            if let Ok(LedgerAnswer::Record(record)) = &read
                && ready(record)
            {
                let Ok(LedgerAnswer::Record(record)) = read else {
                    unreachable!("matched above");
                };
                return *record;
            }
            assert!(
                Instant::now() < deadline,
                "the record was not written: {read:?}"
            );
            let _ = self.woken.recv_timeout(Duration::from_millis(50));
        }
    }
}

fn ask(quote: &str, same_as: Option<&str>) -> Value {
    json!({"kind": "ask", "text": quote, "same_as": same_as, "quote": quote,
        "ask_type": "decision", "addressed_to": "operator"})
}

/// D-05, D-07, B1, B6, B7, B9, B15, B20: a thread's turn gets a session's
/// two judgments: its start names the thread and gives the working line,
/// its end the reply's line and question, missed work in the record at the
/// message the turn answered, and improvements in each project of the
/// thread, named by the thread and that message.
#[test]
fn a_threads_turn_is_judged_at_its_start_and_end_as_a_sessions_is() {
    let harness = Harness::new();
    let desk = Arc::new(Desk::default());
    let mut bench = bench(&harness, &desk, harness.store());
    desk.push(user(1, "시안 두 개 만들어줘"));
    harness.backend.begin("봇 스레드 시안");
    bench.turn(&harness, true, 1, 1);
    assert_eq!(
        bench.worker.take_thread_labels(),
        [ThreadLabel {
            number: THREAD,
            title: Some("봇 스레드 시안".into()),
            working_line: Some("봇 스레드 시안 진행".into()),
            ..ThreadLabel::default()
        }]
    );

    let question = "시안 A와 B 중 어느 쪽으로 할까요?";
    desk.push(reply(2, &format!("두 시안을 만들었어요. {question}")));
    let point = "시안 규칙이 문서에 없어 기존 화면을 뒤져 찾음";
    harness.backend.answers.lock().unwrap().push_back(json!({
        "goal": "봇 스레드 시안", "goal_update": "keep", "line": question, "end": "question",
        "work": {"missed": [
            {"kind": "follow_up", "text": "tray 동작은 직접 확인 못함", "same_as": null,
             "quote": "", "ask_type": null, "addressed_to": null},
            ask(question, None),
        ], "resolved": []},
        "improvements": [{"kind": "no_doc", "text": point}],
    }));
    bench.turn(&harness, false, 2, 2);
    let [label] = bench.worker.take_thread_labels().try_into().unwrap();
    assert_eq!(label.reply, Some((2, LabelEnd::Question)));
    assert_eq!(label.line.as_deref(), Some(question));

    let record = bench.record(|record| {
        record
            .missed
            .iter()
            .any(|missed| missed.kind == MissedKind::FollowUp)
    });
    let follow_up = record
        .missed
        .iter()
        .find(|missed| missed.kind == MissedKind::FollowUp)
        .expect("the turn's follow-up is the thread's missed work");
    assert_eq!(follow_up.turn_offset, 1, "named by the message it answered");
    let observed: Vec<_> = bench
        .suggestions
        .try_iter()
        .filter_map(|command| match command {
            Command::Observe { project, facts } => Some((project.path, facts)),
            _ => None,
        })
        .collect();
    let [(path, facts)] = observed.as_slice() else {
        panic!("one project's records: {observed:?}");
    };
    assert_eq!(path, PLACE);
    let improvement = facts
        .iter()
        .find(|fact| fact.signal == Signal::Improvement)
        .expect("the improvement");
    assert_eq!(improvement.tag, point);
    let session = improvement.session.as_ref().unwrap();
    assert_eq!(
        (
            session.agent.as_str(),
            session.id.as_str(),
            improvement.item
        ),
        ("hide-bot", "75", Some(1))
    );
}

/// A thread's reply that lands in a pause at the usage limit is judged once the
/// pause ends, and its question is in the thread's record as any other is.
#[test]
fn a_threads_end_judged_after_a_usage_pause_is_in_its_record() {
    let harness = Harness::new();
    let desk = Arc::new(Desk::default());
    let mut bench = bench(&harness, &desk, harness.store());
    let question = "시안 A와 B 중 어느 쪽으로 할까요?";
    desk.push(user(1, "시안 두 개 만들어줘"));
    desk.push(reply(2, question));
    harness.respond(json!({
        "goal": "봇 스레드 시안", "goal_update": "replace", "line": question, "end": "question",
        "work": {"missed": [ask(question, None)], "resolved": []},
    }));
    bench.worker.set_paused(true, Instant::now());
    bench.turn(&harness, false, 1, 0);
    assert_eq!(harness.backend.calls(), 0);
    bench.worker.set_paused(false, Instant::now());
    bench.turn(&harness, false, 1, 1);
    let record = bench.record(|record| !record.asks.is_empty());
    let asks: Vec<_> = record.asks.iter().map(|ask| ask.text.as_str()).collect();
    assert_eq!(asks, [question]);
    assert_eq!(harness.backend.calls(), 1);
}

/// D-04, D-12, B8, B14: a letter of a session the thread started is a
/// named sender in the record and never its request, so the title stays
/// the operator's; the reply that put that session's question to the
/// operator relays it in the same turn end, and the question stays the
/// child's, not a line of the thread's own.
#[test]
fn a_childs_letter_is_no_request_and_the_question_its_reply_relays_stays_the_childs() {
    let harness = Harness::new();
    let desk = Arc::new(Desk::default());
    let mut bench = bench(&harness, &desk, harness.store());
    desk.push(user(1, "릴리스 준비해줘"));
    desk.push(reply(2, "worker를 시작했어요."));
    harness.backend.answer("릴리스 준비 작업", "done", "");
    bench.turn(&harness, false, 1, 1);
    bench.worker.take_thread_labels();

    let question = "서명 키를 새로 만들까요?";
    desk.push(letter(3, "worker", question));
    desk.push(reply(4, &format!("worker가 묻습니다. {question}")));
    let key = ("w1:p9".to_owned(), 5);
    *desk.relay.lock().unwrap() = Some((
        4,
        vec![RelayQuestion {
            key: key.clone(),
            name: "worker".into(),
            text: question.into(),
        }],
    ));
    harness.backend.answers.lock().unwrap().push_back(json!({
        "goal": "서명 키 만들기", "goal_update": "replace", "line": question, "end": "question",
        "work": {"missed": [ask(question, Some("child-0"))], "resolved": []},
    }));
    bench.turn(&harness, false, 2, 2);
    let input = harness
        .backend
        .inputs
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert!(
        input.contains("\"id\":\"child-0\"") && input.contains("<complete-reply>"),
        "{input}"
    );
    let [label] = bench.worker.take_thread_labels().try_into().unwrap();
    assert_eq!(label.relayed, [key]);
    assert_eq!(label.line.as_deref(), Some(question));
    assert_eq!(label.reply.unwrap().1, LabelEnd::Question);
    assert_eq!(
        label.title.as_deref(),
        Some("릴리스 준비 작업"),
        "a letter's turn does not move the goal"
    );

    let record =
        bench.record(|record| record.flows.iter().flat_map(|flow| &flow.requests).count() == 2);
    let requests: Vec<_> = record
        .flows
        .iter()
        .flat_map(|flow| &flow.requests)
        .map(|request| (request.offset, request.letter_from.as_deref()))
        .collect();
    assert_eq!(requests, [(1, None), (3, Some("worker"))]);
    assert!(
        record.missed.iter().all(|missed| missed.text != question),
        "the child's question is no line of the thread's: {:?}",
        record.missed
    );
}

/// B18, B19: a worker that starts again reads on from the thread's last
/// message, asks nothing about a turn already judged, and the thread stays
/// one conversation of the record across the profile switch between its
/// turns, which opened a new agent session.
#[test]
fn a_thread_reads_on_after_a_restart_and_stays_one_conversation_across_a_profile_switch() {
    let harness = Harness::new();
    let desk = Arc::new(Desk::default());
    let store = harness.store();
    {
        let mut bench = bench(&harness, &desk, Arc::clone(&store));
        desk.push(user(10, "로그인 고쳐줘"));
        desk.push(reply(11, "고쳤어요."));
        harness.backend.answer("로그인 오류 수정", "done", "");
        bench.turn(&harness, false, 1, 1);
        desk.push(DeskItem::Profile {
            agent: None,
            id: 12,
            name: Some("work".into()),
        });
        desk.push(user(13, "테스트도 추가해줘"));
        desk.push(reply(14, "추가했어요."));
        harness.backend.answer("로그인 오류 수정", "done", "");
        bench.turn(&harness, false, 2, 2);
        assert_eq!(harness.backend.calls(), 2);
    }
    store.flush();

    let mut bench = bench(&harness, &desk, harness.store());
    desk.push(user(15, "배포해줘"));
    desk.push(reply(16, "배포했어요."));
    harness.backend.answer("로그인 오류 수정", "done", "");
    bench.turn(&harness, false, 1, 3);
    assert_eq!(harness.backend.calls(), 3, "no judged turn is asked again");
    assert_eq!(
        desk.reads.lock().unwrap().last(),
        Some(&Some(12)),
        "the read starts at the last message read before the restart"
    );
    let requests: Vec<u64> = bench
        .record(|record| record.flows.iter().flat_map(|flow| &flow.requests).count() == 3)
        .flows
        .iter()
        .flat_map(|flow| &flow.requests)
        .map(|request| request.offset)
        .collect();
    assert_eq!(requests, [10, 13, 15]);
}

/// B3: a thread never told a turn since the worker started is not read, so
/// an old thread is never analyzed in bulk; and a turn the operator stopped
/// is settled unjudged, as an interrupted session's turn is.
#[test]
fn an_untold_thread_is_not_read_and_a_stopped_turn_is_not_judged() {
    let harness = Harness::new();
    let desk = Arc::new(Desk::default());
    let mut bench = bench(&harness, &desk, harness.store());
    desk.push(user(1, "예전 글"));
    desk.push(reply(2, "예전 답"));
    bench.worker.tick(Instant::now());
    settle(&mut bench.worker, &bench.woken);
    assert!(desk.reads.lock().unwrap().is_empty());

    desk.push(user(3, "멈출 일"));
    desk.push(
        serde_json::from_value(json!({
            "kind": "reply", "id": 4, "agent": AdapterId::CLAUDE, "text": "반쯤",
            "at_ms": now(), "state": "stopped",
        }))
        .unwrap(),
    );
    bench.turn(&harness, false, 1, 0);
    assert_eq!(harness.backend.calls(), 0);
    assert!(bench.worker.take_thread_labels().is_empty());
}

/// D-07, B6: a turn's start reads what the running turn has written so far,
/// as a session's start reads the messages its file holds so far, and its
/// line is the thread's working line; the turn's end reads the reply the
/// record holds in their place.
#[test]
fn a_threads_start_reads_the_running_turns_words_and_its_end_the_reply() {
    let harness = Harness::new();
    let desk = Arc::new(Desk::default());
    let mut bench = bench(&harness, &desk, harness.store());
    desk.push(user(1, "README 한 줄 만들어줘"));
    desk.push(reply(2, "만들었어요."));
    harness.backend.answer("README 한 줄 작성", "done", "");
    bench.turn(&harness, false, 1, 1);
    bench.worker.take_thread_labels();

    desk.push(user(3, "테스트 문서도 써줘"));
    let running = "테스트 문서 초안을 쓰는 중이에요";
    *desk.running.lock().unwrap() = Some(running.into());
    harness.backend.begin("README 한 줄 작성");
    bench.turn(&harness, true, 2, 2);
    let start = harness.backend.inputs.lock().unwrap()[1].clone();
    assert!(start.contains(running), "{start}");
    let [label] = bench.worker.take_thread_labels().try_into().unwrap();
    assert_eq!(
        label.working_line.as_deref(),
        Some("README 한 줄 작성 진행")
    );

    *desk.running.lock().unwrap() = None;
    desk.push(reply(4, "테스트 문서를 썼어요."));
    harness.backend.answer("README 한 줄 작성", "done", "");
    bench.turn(&harness, false, 3, 3);
    let end = harness.backend.inputs.lock().unwrap()[2].clone();
    assert!(
        end.contains("테스트 문서를 썼어요") && !end.contains(running),
        "{end}"
    );
}

/// B6, B7: a post that lands while the last turn's end is still judged
/// drops that end's sentence from the row, the newer turn running, and
/// keeps its record; the new turn still gets its start once it has worked
/// the start's delay, as a pane's turn does.
#[test]
fn a_post_while_the_last_end_is_judged_still_gets_its_start() {
    let mut harness = Harness::new();
    harness.start_delay = Duration::from_secs(15);
    let desk = Arc::new(Desk::default());
    let mut bench = bench(&harness, &desk, harness.store());
    desk.push(user(1, "README 한 줄 만들어줘"));
    harness.backend.begin("README 한 줄 작성");
    bench.turn(&harness, true, 1, 1);

    desk.push(reply(2, "만들었어요. config/app.json이 깨져 있어요."));
    let broken = "config/app.json이 올바른 JSON이 아님";
    harness.backend.answers.lock().unwrap().push_back(json!({
        "goal": "README 한 줄 작성", "goal_update": "keep", "line": "README 한 줄 작성 끝",
        "end": "done",
        "work": {"missed": [{"kind": "problem", "text": broken, "same_as": null,
            "quote": "", "ask_type": null, "addressed_to": null}], "resolved": []},
    }));
    harness.backend.hold();
    let news = |working, seq| ThreadNews {
        turns: vec![(THREAD, ThreadTurn { working, seq })],
        gone: Vec::new(),
    };
    let run_until = |bench: &mut Bench, calls: usize, ahead: Duration| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while harness.backend.calls() < calls {
            assert!(Instant::now() < deadline, "the model was not asked");
            let _ = bench.woken.recv_timeout(Duration::from_millis(50));
            bench.worker.drain(Instant::now(), now());
            bench.worker.tick(Instant::now() + ahead);
        }
    };
    bench
        .worker
        .observe_threads(news(false, 2), Instant::now(), now());
    run_until(&mut bench, 2, Duration::from_secs(1));

    desk.push(user(3, "테스트 문서도 써줘"));
    let running = "테스트 문서 초안을 쓰는 중이에요";
    *desk.running.lock().unwrap() = Some(running.into());
    bench
        .worker
        .observe_threads(news(true, 3), Instant::now(), now());
    for _ in 0..5 {
        let _ = bench.woken.recv_timeout(Duration::from_millis(50));
        bench.worker.drain(Instant::now(), now());
    }
    harness.backend.begin("README 한 줄 작성");
    harness.backend.release();
    settle(&mut bench.worker, &bench.woken);
    // The answer's end still reaches its thread, without the line the newer
    // turn took over: an answer not read stays one to read.
    let [late] = bench.worker.take_thread_labels().try_into().unwrap();
    assert_eq!((late.reply, late.line), (Some((2, LabelEnd::Done)), None));
    assert_eq!(harness.backend.calls(), 2, "the start waits its delay");

    run_until(&mut bench, 3, Duration::from_secs(16));
    let start = harness.backend.inputs.lock().unwrap()[2].clone();
    assert!(
        start.contains("테스트 문서도 써줘") && start.contains(running),
        "{start}"
    );
    settle(&mut bench.worker, &bench.woken);
    let label = bench
        .worker
        .take_thread_labels()
        .into_iter()
        .rfind(|label| label.working_line.is_some())
        .expect("the start's line reaches the thread");
    assert_eq!(
        label.working_line.as_deref(),
        Some("README 한 줄 작성 진행")
    );
    let record = bench.record(|record| record.missed.iter().any(|missed| missed.text == broken));
    let missed = record
        .missed
        .iter()
        .find(|missed| missed.text == broken)
        .expect("the dropped end's judgment keeps its record");
    assert_eq!(missed.turn_offset, 1);
}

/// D-12, B8: a reply that relays all but one of its sessions' questions
/// has every one it relays judged in the one turn end, each the child's,
/// past the nine a turn's own missed lines would leave room for, and the
/// one it did not relay stays its session's own.
#[test]
fn a_reply_relays_every_child_question_it_puts_to_the_operator() {
    for relayed in [10, 40] {
        relays_all_but_one(relayed + 1);
    }
}

fn relays_all_but_one(asked: usize) {
    let harness = Harness::new();
    let desk = Arc::new(Desk::default());
    let mut bench = bench(&harness, &desk, harness.store());
    desk.push(user(1, "릴리스 준비해줘"));
    desk.push(reply(2, "worker들을 시작했어요."));
    harness.backend.answer("릴리스 준비 작업", "done", "");
    bench.turn(&harness, false, 1, 1);
    bench.worker.take_thread_labels();

    let questions: Vec<RelayQuestion> = (0..asked)
        .map(|at| RelayQuestion {
            key: (format!("w1:p{at}"), 5),
            name: format!("worker-{at}"),
            text: format!("{at}번 서명 키를 새로 만들까요?"),
        })
        .collect();
    let said: Vec<&str> = questions[..asked - 1]
        .iter()
        .map(|question| question.text.as_str())
        .collect();
    desk.push(letter(3, "worker-0", said[0]));
    desk.push(reply(
        4,
        &format!("worker들이 묻습니다. {}", said.join(" ")),
    ));
    *desk.relay.lock().unwrap() = Some((4, questions.clone()));
    let relays: Vec<Value> = said
        .iter()
        .enumerate()
        .map(|(at, text)| ask(text, Some(&format!("child-{at}"))))
        .collect();
    harness.backend.answers.lock().unwrap().push_back(json!({
        "goal": "릴리스 준비 작업", "goal_update": "keep", "line": said[0], "end": "question",
        "work": {"missed": relays, "resolved": []},
    }));
    bench.turn(&harness, false, 2, 2);
    let input = harness
        .backend
        .inputs
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    let last = format!("\"id\":\"child-{}\"", asked - 1);
    assert!(input.contains(&last), "{input}");
    let [label] = bench.worker.take_thread_labels().try_into().unwrap();
    let mut relayed: Vec<_> = questions[..asked - 1]
        .iter()
        .map(|question| question.key.clone())
        .collect();
    relayed.sort_unstable();
    assert_eq!(label.relayed, relayed, "{asked} asked");
}
