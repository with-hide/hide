//! What becomes of an end Hide AI judged once the agent left the rest it was
//! judged in (`LabelWorker::settle_end`): every way the end set aside from the
//! row is decided, waits or is forgotten.
use super::notification_tests::{projection, stop, working};
use super::*;
use crate::agent_state::push;
use crate::labels::worker::FOLLOW_UP_READ;
use crate::links::ledger::{LedgerContext, LedgerUpdate};

const QUESTION: &str = "A와 B 중 어느 쪽으로 할까요?";
const PERMISSION: &str = "파일을 옮기는 명령을 승인해 주세요";

/// One agent with a session file and a ledger, judged by a scripted Hide AI.
struct Bench {
    harness: Harness,
    client: crate::links::worker::LinkClient,
    store: Arc<LabelStore>,
    target: &'static str,
    worker: LabelWorker,
    woken: Receiver<()>,
    path: PathBuf,
}

impl Bench {
    /// An agent whose turn ended on [`QUESTION`]; `recorded` says its file
    /// holds the end of that turn, as Claude Code's does.
    fn new(target: &'static str, recorded: bool) -> Self {
        let bench = Self::over(
            target,
            &[("user", "배포 방법을 정해줘"), ("assistant", QUESTION)],
        );
        if recorded {
            bench.end_recorded(2);
        }
        bench
    }

    fn over(target: &'static str, turns: &[(&str, &str)]) -> Self {
        let harness = Harness::new();
        let path = later_session(&harness, turns);
        let client = crate::links::worker::LinkClient::open_mailbox_for_test();
        let store = harness.store();
        let (worker, woken) = Self::worker(&harness, &client, &store, target);
        Self {
            harness,
            client,
            store,
            target,
            worker,
            woken,
            path,
        }
    }

    fn worker(
        harness: &Harness,
        client: &crate::links::worker::LinkClient,
        store: &Arc<LabelStore>,
        target: &str,
    ) -> (LabelWorker, Receiver<()>) {
        let device = target.strip_prefix("device:").unwrap_or(target);
        client.prime_context_for_test(
            crate::links::ledger::SessionIdentity {
                device_id: device.to_owned(),
                ..claude_session("native-a")
            },
            LedgerContext::default(),
        );
        harness.spawn_with_ledger(
            Arc::clone(store),
            target,
            "agents.sock",
            harness.counting_source(),
            Arc::new(Mutex::new(Some(client.clone()))),
        )
    }

    /// Hide ends and starts again on what it saved.
    fn restart(&mut self) {
        self.store.flush();
        self.store = self.harness.store();
        (self.worker, self.woken) =
            Self::worker(&self.harness, &self.client, &self.store, self.target);
    }

    fn end_recorded(&self, second: u32) {
        append_line(
            &self.path,
            &json!({"type": "system", "subtype": "turn_duration", "sessionId": "native-a",
                "isSidechain": false, "timestamp": format!("2099-10-01T00:00:{second:02}Z"),
                "durationMs": 1000}),
        );
    }

    fn says(&self, second: u32, words: &str) {
        append_line(
            &self.path,
            &json!({"type": "assistant", "sessionId": "native-a",
                "timestamp": format!("2099-10-01T00:00:{second:02}Z"),
                "message": {"role": "assistant", "content": [{"type": "text", "text": words}]}}),
        );
    }

    /// A background task ends and wakes the agent, which calls a tool and
    /// says nothing yet.
    fn woken_in_silence(&self) {
        append_line(
            &self.path,
            &json!({"type": "user", "sessionId": "native-a", "timestamp": "2099-10-01T00:00:06Z",
                "origin": {"kind": "task-notification"}, "message": {"role": "user", "content":
                    "<task-notification>\n<task-id>bg1</task-id>\n<status>completed</status>\n</task-notification>"}}),
        );
        self.calls_a_tool(7, "call-1");
    }

    /// The next answer reads an end that asks `question`.
    fn answers(&self, question: &str) {
        self.harness.respond(json!({
            "goal": "배포 방법 결정 작업", "goal_update": "replace", "line": question,
            "end": "question",
            "work": {"missed": [{"kind": "ask", "text": question, "same_as": null,
                "quote": question, "ask_type": "decision", "addressed_to": "operator"}],
                "resolved": []},
        }));
    }

    /// The next answer reads what a permission prompt waits on.
    fn permission_read(&self) {
        self.harness.respond(json!({
            "goal": "파일 정리 작업", "goal_update": "keep", "line": PERMISSION, "end": "blocked",
            "work": {"missed": [], "resolved": []},
        }));
    }

    fn calls_a_tool(&self, second: u32, id: &str) {
        append_line(
            &self.path,
            &json!({"type": "assistant", "sessionId": "native-a",
                "timestamp": format!("2099-10-01T00:00:{second:02}Z"), "message": {"role": "assistant",
                    "content": [{"type": "tool_use", "id": id, "name": "Bash",
                        "input": {"command": "mv a b"}}]}}),
        );
    }

    fn tool_answered(&self, second: u32, id: &str, answer: &str) {
        append_line(
            &self.path,
            &json!({"type": "user", "sessionId": "native-a",
                "timestamp": format!("2099-10-01T00:00:{second:02}Z"), "message": {"role": "user",
                    "content": [{"type": "tool_result", "tool_use_id": id, "content": answer}]}}),
        );
    }

    fn seen(&mut self, status: &str, seq: u64) -> ObservedAgent {
        let agent = agent(&self.path, status, seq);
        observe(&mut self.worker, &agent);
        agent
    }

    /// The end is asked about and its answer held, and the agent leaves that
    /// rest to work before the answer lands; or, when `landed`, after.
    fn judged_as_it_leaves(&mut self, landed: bool) {
        self.answers(QUESTION);
        self.harness.backend.hold();
        self.seen("done", 3);
        let backend = Arc::clone(&self.harness.backend);
        drain_until(&mut self.worker, &self.woken, |worker| {
            backend.calls() == 1 && worker.reader_idle()
        });
        if landed {
            self.harness.backend.release();
            settle(&mut self.worker, &self.woken);
        }
        self.seen("working", 4);
        self.harness.backend.release();
        settle_with_ticks(&mut self.worker, &self.woken);
    }

    fn settle(&mut self) {
        settle_with_ticks(&mut self.worker, &self.woken);
    }

    /// The question the row asks now.
    fn asks(&self, agent: &ObservedAgent) -> Option<String> {
        shown(&self.worker, agent)
            .filter(|label| label.question)
            .and_then(|label| label.expected_reply)
    }

    /// What a prompt on the row waits on, in Hide AI's words.
    fn waits_on(&self, agent: &ObservedAgent) -> Option<String> {
        shown(&self.worker, agent)
            .and_then(|label| label.progress)
            .filter(|line| line == PERMISSION)
    }

    /// The ends the session's record was handed, each with where its turn
    /// begins and what it asks.
    fn recorded(&self) -> Vec<(u64, Vec<String>)> {
        self.client
            .ledger_updates_for_test()
            .into_iter()
            .filter_map(|update| match update {
                LedgerUpdate::TurnEnd {
                    offset, judgment, ..
                } => Some((
                    offset,
                    judgment.missed.iter().map(|one| one.text.clone()).collect(),
                )),
                _ => None,
            })
            .collect()
    }

    fn calls(&self) -> usize {
        self.harness.backend.calls()
    }
}

/// The agent leaves the rest it was judged in, before the answer or after,
/// works or shows a menu, writes nothing and rests again: those are still its
/// last words, so the row asks its question again, for no second call and
/// with one ring in all.
#[test]
fn an_agent_that_rests_again_and_said_nothing_asks_its_question_once() {
    for landed in [false, true] {
        for between in ["working", "blocked"] {
            let mut bench = Bench::new(LOCAL_TARGET, true);
            let mut notices = push::Rings::default();
            let first = agent(&bench.path, "working", 2);
            bench.seen("working", 2);
            notices.observe(&projection(&bench.worker, &first));
            bench.judged_as_it_leaves(landed);
            let calls = bench.calls();
            let left = bench.seen(between, 5);
            bench.settle();
            assert_eq!(bench.asks(&left), None, "{landed} {between}");
            let rests = bench.seen("done", 6);
            bench.settle();
            assert_eq!(
                bench.asks(&rests).as_deref(),
                Some(QUESTION),
                "{landed} {between}"
            );
            assert_eq!(bench.calls(), calls, "{landed} {between}");
            assert_eq!(bench.recorded().len(), 1, "{landed} {between}");
            let rang = notices.observe(&projection(&bench.worker, &rests)).0;
            assert_eq!(rang.len(), 1, "{landed} {between}");
            // Another rest with nothing new is the same question still.
            bench.seen("working", 7);
            bench.settle();
            notices.observe(&projection(
                &bench.worker,
                &agent(&bench.path, "working", 7),
            ));
            let again = bench.seen("done", 8);
            bench.settle();
            assert_eq!(bench.asks(&again).as_deref(), Some(QUESTION));
            assert!(
                notices
                    .observe(&projection(&bench.worker, &again))
                    .0
                    .is_empty()
            );
            assert_eq!(bench.calls(), calls, "{landed} {between}");
        }
    }
}

/// The agent goes on after a judged end under the same message, and no record
/// says that end or a wake (a rest that was none, an agent whose records name
/// no turn): its new words are judged and recorded in their own place, so the
/// first judgment does not stand in the way of the later one, and a restart
/// asks about neither again.
#[test]
fn words_after_a_judged_end_are_a_turn_of_their_own_in_the_record() {
    let later = "C로 바꿀까요?";
    for landed in [false, true] {
        for target in [LOCAL_TARGET, "device:mini"] {
            let mut bench = Bench::new(target, false);
            bench.judged_as_it_leaves(landed);
            bench.says(9, later);
            bench.answers(later);
            let calls = bench.calls();
            let rests = bench.seen("done", 5);
            bench.settle();
            assert_eq!(
                bench.asks(&rests).as_deref(),
                Some(later),
                "{landed} {target}"
            );
            assert_eq!(bench.calls(), calls + 1, "{landed} {target}");
            let recorded = bench.recorded();
            assert_eq!(
                recorded
                    .iter()
                    .map(|(_, asks)| asks.clone())
                    .collect::<Vec<_>>(),
                [vec![QUESTION.to_owned()], vec![later.to_owned()]],
                "{landed} {target}"
            );
            assert!(
                recorded[0].0 < recorded[1].0,
                "each in its own place: {recorded:?}"
            );
            bench.restart();
            let rests = bench.seen("done", 5);
            bench.settle();
            assert_eq!(
                bench.asks(&rests).as_deref(),
                Some(later),
                "{landed} {target}"
            );
            assert_eq!(bench.calls(), calls + 1, "{landed} {target}: asked again");
        }
    }
}

/// Hide ends while an end waits aside and the agent works in silence. The next
/// one goes on from what was saved, on this machine and on a device, whose
/// saved mark is all a restart keeps.
#[test]
fn an_end_set_aside_outlives_a_restart() {
    for target in [LOCAL_TARGET, "device:mini"] {
        let mut bench = Bench::new(target, true);
        bench.judged_as_it_leaves(false);
        let calls = bench.calls();
        bench.restart();
        let works = bench.seen("working", 4);
        bench.settle();
        assert_eq!(bench.asks(&works), None, "{target}");
        let rests = bench.seen("done", 5);
        bench.settle();
        assert_eq!(bench.asks(&rests).as_deref(), Some(QUESTION), "{target}");
        assert_eq!(bench.calls(), calls, "{target}");
    }
}

/// The hook tells the rest of a turn the agent began by itself before its
/// words are written: the end before it is not laid on that rest, whose own
/// is judged once its words are there.
#[test]
fn a_rest_told_before_its_words_are_written_takes_no_earlier_end() {
    let mut bench = Bench::new(LOCAL_TARGET, true);
    bench.judged_as_it_leaves(false);
    bench.woken_in_silence();
    let told = ObservedAgent {
        status: "working".into(),
        ..agent(&bench.path, "done", 5)
    };
    let now = Instant::now();
    observe_at(&mut bench.worker, &told, now);
    settle(&mut bench.worker, &bench.woken);
    assert_eq!(bench.asks(&told), None);
    let later = "빌드가 깨졌는데 되돌릴까요?";
    bench.says(9, later);
    bench.end_recorded(10);
    bench.answers(later);
    let due = now + FOLLOW_UP_READ;
    bench.worker.tick(due);
    settle_with_clock(&mut bench.worker, &bench.woken, || due);
    assert_eq!(bench.asks(&told).as_deref(), Some(later));
    assert_eq!(bench.recorded().len(), 2);
}

/// Words read while the end of the same rest is judged are none it judged.
#[test]
fn words_read_while_the_end_is_judged_are_judged_after_it() {
    let mut bench = Bench::new(LOCAL_TARGET, false);
    let later = "C로 바꿀까요?";
    bench.answers(QUESTION);
    bench.answers(later);
    bench.harness.backend.hold();
    let rests = bench.seen("done", 3);
    let backend = Arc::clone(&bench.harness.backend);
    drain_until(&mut bench.worker, &bench.woken, |worker| {
        backend.calls() == 1 && worker.reader_idle()
    });
    bench.says(9, later);
    let rests = ObservedAgent {
        state_change_seq: 9,
        ..rests
    };
    observe(&mut bench.worker, &rests);
    drain_until(&mut bench.worker, &bench.woken, |worker| {
        worker.reader_idle()
    });
    bench.harness.backend.release();
    bench.settle();
    assert_eq!(bench.asks(&rests).as_deref(), Some(later));
    assert_eq!((bench.recorded().len(), bench.calls()), (2, 2));
}

/// Words written late under an end the row shows, laid on the rest it was
/// judged in or on a later one, are judged too.
#[test]
fn words_written_late_under_a_laid_end_are_judged() {
    for again in [false, true] {
        let mut bench = Bench::new(LOCAL_TARGET, false);
        let rests = if again {
            bench.judged_as_it_leaves(true);
            bench.seen("done", 5)
        } else {
            bench.answers(QUESTION);
            bench.seen("done", 3)
        };
        bench.settle();
        assert_eq!(bench.asks(&rests).as_deref(), Some(QUESTION), "{again}");
        let later = "C로 바꿀까요?";
        bench.says(9, later);
        bench.answers(later);
        // The screen is drawn anew; the agent rests where it did.
        let rests = ObservedAgent {
            state_change_seq: 9,
            ..rests
        };
        observe(&mut bench.worker, &rests);
        bench.settle();
        assert_eq!(bench.asks(&rests).as_deref(), Some(later), "{again}");
        assert_eq!(bench.recorded().len(), 2, "{again}");
    }
}

/// What forgets an end set aside: another session in the pane, the person
/// stopping the agent and the session's file written anew. What was judged
/// stays in the record.
#[test]
fn an_end_set_aside_is_forgotten_with_the_words_it_judged() {
    for cause in ["another session", "stopped", "written anew"] {
        let mut bench = Bench::new(LOCAL_TARGET, true);
        bench.judged_as_it_leaves(false);
        for _ in 0..2 {
            bench.harness.backend.answer("다른 작업", "done", "");
        }
        match cause {
            "another session" => {
                bench.path = bench.harness.session(
                    "b",
                    "native-b",
                    &[("user", "다른 일"), ("assistant", "끝냈습니다")],
                );
            }
            "stopped" => append_line(
                &bench.path,
                &json!({"type": "user", "sessionId": "native-a",
                    "timestamp": "2099-10-01T00:00:08Z", "message": {"role": "user",
                        "content": [{"type": "text", "text": "[Request interrupted by user]"}]}}),
            ),
            _ => {
                later_session(
                    &bench.harness,
                    &[("user", "새로 쓴 요청"), ("assistant", "끝냈습니다")],
                );
            }
        }
        let rests = bench.seen("done", 5);
        bench.settle();
        assert_eq!(bench.asks(&rests), None, "{cause}");
        let asked: Vec<_> = bench
            .recorded()
            .into_iter()
            .flat_map(|(_, asks)| asks)
            .collect();
        assert_eq!(asked, [QUESTION], "{cause}");
    }
}

/// A read that fails decides nothing, and laying an end needs no Hide AI: the
/// end waits through both.
#[test]
fn an_end_set_aside_waits_for_a_read_and_not_for_hide_ai() {
    let mut bench = Bench::new(LOCAL_TARGET, true);
    bench.judged_as_it_leaves(false);
    let calls = bench.calls();
    bench.worker.set_paused(true, Instant::now());
    let gone = bench.path.with_extension("away");
    std::fs::rename(&bench.path, &gone).unwrap();
    let rests = bench.seen("done", 5);
    settle(&mut bench.worker, &bench.woken);
    assert_eq!(bench.asks(&rests), None);
    std::fs::rename(&gone, &bench.path).unwrap();
    let later = Instant::now() + Duration::from_secs(60);
    bench.worker.tick(later);
    settle_with_clock(&mut bench.worker, &bench.woken, || later);
    assert_eq!(bench.asks(&rests).as_deref(), Some(QUESTION));
    assert_eq!(bench.calls(), calls);
}

/// A call that fails judged nothing: the end is asked about again once the
/// agent rests, though it left the rest meanwhile, and its start never is.
#[test]
fn an_end_whose_call_failed_as_the_agent_left_is_asked_about_again() {
    let mut bench = Bench::new(LOCAL_TARGET, true);
    bench.harness.backend.time_out_in_turn();
    bench.judged_as_it_leaves(false);
    assert_eq!(bench.calls(), 1);
    let rests = bench.seen("done", 5);
    bench.settle();
    assert_eq!(bench.asks(&rests).as_deref(), Some(QUESTION));
    assert_eq!((bench.recorded().len(), bench.calls()), (1, 2));
}

/// A new rest under the same message once the judgment of the one before
/// landed: what it said stands.
#[test]
fn a_rest_that_begins_after_the_one_before_was_judged_keeps_its_question() {
    for worked in [false, true] {
        let harness = Harness::new();
        let (mut worker, woken, working) = working(&harness);
        for _ in 0..2 {
            harness
                .backend
                .answer("알림 검증 작업", "question", "진행 방법을 골라주세요");
        }
        let first = stop(&harness, &working);
        observe(&mut worker, &first);
        settle_with_ticks(&mut worker, &woken);
        let shown = projection(&worker, &first);
        assert_eq!(shown.agents().next().unwrap().group, "needs_you");
        if worked {
            let again = ObservedAgent {
                state_change_seq: 3,
                turn: stands("working", 3),
                status: "working".into(),
                ..first.clone()
            };
            observe(&mut worker, &again);
            settle_with_ticks(&mut worker, &woken);
        }
        let rests = ObservedAgent {
            state_change_seq: 4,
            turn: stands("done", 4),
            ..first
        };
        observe(&mut worker, &rests);
        settle_with_ticks(&mut worker, &woken);
        let shown = projection(&worker, &rests);
        assert_eq!(
            (shown.agents().next().unwrap().group.as_str(), worked),
            ("needs_you", worked),
            "calls {}",
            harness.backend.calls()
        );
    }
}

/// The agent asks for permission on the way, a word before each. The first
/// prompt of a message is read so its row says what it waits on, and no other
/// is; whatever becomes of that reading, the end is judged once by the agent's
/// last words and is the one end the session's record is handed.
#[test]
fn a_permission_asked_on_the_way_is_read_once_and_ends_no_turn() {
    for (target, prompts, first) in [
        (LOCAL_TARGET, 1_u32, "read"),
        (LOCAL_TARGET, 4, "read"),
        (LOCAL_TARGET, 4, "answered before it is read"),
        (LOCAL_TARGET, 4, "timed out"),
        (LOCAL_TARGET, 4, "read before a restart"),
        ("device:mini", 4, "read before a restart"),
    ] {
        let case = format!("{target}, {prompts} prompts, the first {first}");
        let mut bench = Bench::over(target, &[("user", "정리해줘")]);
        bench.harness.backend.begin("파일 정리 작업");
        bench.seen("working", 1);
        bench.settle();
        for prompt in 0..prompts {
            let seq = 2 + 2 * u64::from(prompt);
            let call = format!("toolu_{prompt}");
            bench.says(2 + prompt, &format!("{prompt}번째 파일을 옮길게요"));
            bench.calls_a_tool(2 + prompt, &call);
            match (prompt, first) {
                (0, "timed out") => bench.harness.backend.time_out_in_turn(),
                (0, "answered before it is read") => {
                    bench.permission_read();
                    bench.harness.backend.hold();
                }
                (0, _) => bench.permission_read(),
                _ => {}
            }
            let mut asks = bench.seen("blocked", seq);
            if (prompt, first) == (0, "answered before it is read") {
                let backend = Arc::clone(&bench.harness.backend);
                drain_until(&mut bench.worker, &bench.woken, |worker| {
                    backend.calls() == 2 && worker.reader_idle()
                });
            } else {
                bench.settle();
            }
            if (prompt, first) == (0, "read before a restart") {
                bench.restart();
                asks = bench.seen("blocked", seq);
                bench.settle();
            }
            let says = (prompt == 0 && first.starts_with("read")).then_some(PERMISSION);
            assert_eq!(
                bench.waits_on(&asks).as_deref(),
                says,
                "{case}: prompt {prompt}"
            );
            bench.tool_answered(2 + prompt, &call, "ok");
            let works = bench.seen("working", seq + 1);
            bench.harness.backend.release();
            bench.settle();
            assert_eq!(bench.waits_on(&works), None, "{case}: prompt {prompt}");
        }
        assert_eq!(bench.recorded(), [], "{case}");
        bench.answers(QUESTION);
        bench.says(8, QUESTION);
        bench.end_recorded(9);
        let rests = bench.seen("done", 2 + 2 * u64::from(prompts));
        bench.settle();
        assert_eq!(bench.asks(&rests).as_deref(), Some(QUESTION), "{case}");
        assert_eq!(bench.recorded(), [(0, vec![QUESTION.to_owned()])], "{case}");
        assert_eq!(bench.calls(), 3, "{case}");
    }
}

/// Refusing a permission stops the agent with no work in between: the row at
/// rest does not go on asking for it.
#[test]
fn a_refused_permission_leaves_the_row_with_its_prompt() {
    let mut bench = Bench::over(LOCAL_TARGET, &[("user", "정리해줘")]);
    bench.harness.backend.begin("파일 정리 작업");
    bench.seen("working", 1);
    bench.settle();
    bench.says(2, "파일을 옮길게요");
    bench.calls_a_tool(2, "toolu_0");
    bench.permission_read();
    let asks = bench.seen("blocked", 2);
    bench.settle();
    assert_eq!(bench.waits_on(&asks).as_deref(), Some(PERMISSION));
    bench.tool_answered(3, "toolu_0", "The user doesn't want to proceed");
    append_line(
        &bench.path,
        &json!({"type": "user", "sessionId": "native-a", "timestamp": "2099-10-01T00:00:08Z",
            "message": {"role": "user", "content": [{"type": "text",
                "text": "[Request interrupted by user for tool use]"}]}}),
    );
    let rests = bench.seen("idle", 3);
    bench.settle();
    assert_eq!(bench.waits_on(&rests), None);
    assert_eq!(bench.calls(), 2);
}

/// The next message comes while Hide AI judges the
/// end before it, and the answer lands before that message is read. The end
/// has its judgment: nothing asks about it again.
#[test]
fn an_end_answered_before_the_next_message_is_read_keeps_its_record() {
    let question = "A와 B 중 어느 쪽으로 할까요?";
    for read_first in [true, false] {
        let harness = Harness::new();
        let client = crate::links::worker::LinkClient::open_mailbox_for_test();
        let source = harness.counting_source();
        let (mut worker, woken) = harness.spawn_with_ledger(
            harness.store(),
            LOCAL_TARGET,
            "local.sock",
            source.clone(),
            Arc::new(Mutex::new(Some(client.clone()))),
        );
        client.prime_context_for_test(claude_session("native-a"), LedgerContext::default());
        let mut lines = vec![("user", "배포 방법을 정해줘"), ("assistant", question)];
        let path = later_session(&harness, &lines);
        harness.backend.hold();
        harness.respond(json!({
            "goal": "배포 방법 결정 작업", "goal_update": "replace", "line": question,
            "end": "question",
            "work": {"missed": [{"kind": "ask", "text": question, "same_as": null,
                "quote": question, "ask_type": "decision", "addressed_to": "operator"}],
                "resolved": []},
        }));
        observe(&mut worker, &agent(&path, "idle", 3));
        drain_until(&mut worker, &woken, |worker| {
            harness.backend.calls() == 1 && worker.reader_idle()
        });
        // A child's letter wakes the agent while its question is judged.
        lines.push((
            "user",
            "Hide letter letter-1 from impl-a (claude) [report]\n끝났어요",
        ));
        later_session(&harness, &lines);
        if !read_first {
            source.hold();
        }
        for _ in 0..4 {
            harness.backend.begin("배포 방법 결정 작업");
        }
        let reads = source.completed.load(Ordering::SeqCst);
        observe(&mut worker, &agent(&path, "working", 4));
        if read_first {
            drain_until(&mut worker, &woken, |worker| {
                source.completed.load(Ordering::SeqCst) > reads && worker.reader_idle()
            });
        }
        harness.backend.release();
        drain_until(&mut worker, &woken, |worker| {
            harness.backend.calls() >= 1 && worker.analyzer_idle()
        });
        source.release();
        settle(&mut worker, &woken);
        harness.backend.answers.lock().unwrap().clear();
        lines.push(("assistant", "머지했습니다"));
        later_session(&harness, &lines);
        harness.backend.answer("배포 방법 결정 작업", "done", "");
        observe(&mut worker, &agent(&path, "idle", 5));
        settle_with_ticks(&mut worker, &woken);
        let ends: Vec<_> = client
            .ledger_updates_for_test()
            .into_iter()
            .filter_map(|update| match update {
                LedgerUpdate::TurnEnd { end, judgment, .. } => Some((
                    end,
                    judgment.missed.iter().map(|one| one.text.clone()).collect(),
                )),
                _ => None,
            })
            .collect::<Vec<(_, Vec<String>)>>();
        assert!(
            ends.iter()
                .any(|(_, asks)| asks.iter().any(|ask| ask == question)),
            "the question the end asked is in no record; the next message read first: \
             {read_first}; ends recorded: {ends:?}"
        );
    }
}

/// An agent ends and another starts in its pane an
/// hour later, listed before its screen is read. Where the second rests is no
/// rest of the first.
#[test]
fn an_agent_started_where_another_ended_rests_since_its_own_time() {
    const LATER: u64 = 3_600_000;
    let harness = Harness::new();
    let path = harness.session("a", "native-a", &[("user", "첫 일"), ("assistant", "끝")]);
    harness.backend.answer("첫 일을 하는 작업", "done", "");
    let (mut worker, woken, _) = harness.worker(harness.store());
    let first = agent(&path, "idle", 3);
    observe(&mut worker, &first);
    settle(&mut worker, &woken);
    // It ends, and the shell keeps the pane.
    let live = HashSet::from(["w1:p1".to_owned()]);
    worker.observe(&[], Some(&live), Instant::now(), 10_000);
    settle(&mut worker, &woken);
    let next = harness.session("b", "native-b", &[]);
    let mut turns = crate::agent_state::agent_turn::Turns::default();
    let mut lay = |status: &str, seq: u64, now: u64| {
        let mut payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [{
            "pane_id": "w1:p1", "agent": "claude", "agent_status": status,
            "state_change_seq": seq,
            "agent_session": {"kind": "path", "value": next.display().to_string()},
        }]}))
        .unwrap();
        worker.overlay().apply(&mut payload);
        turns.lay(
            &mut payload,
            str::to_owned,
            |_| true,
            |_| false,
            |_| 0,
            |_, _| None,
            now,
        );
        payload.agents[0].turn.take().unwrap().shown.since_unix_ms
    };
    lay("unknown", 4, LATER);
    let since = lay("idle", 5, LATER + 70);
    assert!(
        since >= LATER,
        "the new agent rests since {since}, when the one before it did ({})",
        first.turn.since
    );
}

/// A background task wakes the agent while Hide AI
/// judges the end it woke from, and the answer lands before the woken agent
/// said a word, so before its records hold a turn of its own.
#[test]
fn an_end_answered_before_a_woken_agents_first_words_keeps_its_record() {
    let question = "A와 B 중 어느 쪽으로 할까요?";
    let harness = Harness::new();
    let client = crate::links::worker::LinkClient::open_mailbox_for_test();
    let source = harness.counting_source();
    let (mut worker, woken) = harness.spawn_with_ledger(
        harness.store(),
        LOCAL_TARGET,
        "local.sock",
        source.clone(),
        Arc::new(Mutex::new(Some(client.clone()))),
    );
    client.prime_context_for_test(claude_session("native-a"), LedgerContext::default());
    let path = later_session(
        &harness,
        &[("user", "배포 방법을 정해줘"), ("assistant", question)],
    );
    let ended = |at: &str| {
        json!({"type":"system","subtype":"turn_duration","sessionId":"native-a",
            "isSidechain":false,"timestamp":at,"durationMs":1000})
    };
    append_line(&path, &ended("2099-10-01T00:00:02Z"));
    harness.backend.hold();
    harness.respond(json!({
        "goal": "배포 방법 결정 작업", "goal_update": "replace", "line": question,
        "end": "question",
        "work": {"missed": [{"kind": "ask", "text": question, "same_as": null,
            "quote": question, "ask_type": "decision", "addressed_to": "operator"}],
            "resolved": []},
    }));
    observe(&mut worker, &agent(&path, "done", 3));
    drain_until(&mut worker, &woken, |worker| {
        harness.backend.calls() == 1 && worker.reader_idle()
    });
    append_line(
        &path,
        &json!({"type":"user","sessionId":"native-a","timestamp":"2099-10-01T00:00:06Z",
            "origin":{"kind":"task-notification"},
            "message":{"role":"user","content":
                "<task-notification>\n<task-id>bg1</task-id>\n<status>completed</status>\n</task-notification>"}}),
    );
    for _ in 0..4 {
        harness.backend.begin("배포 방법 결정 작업");
    }
    let reads = source.completed.load(Ordering::SeqCst);
    observe(&mut worker, &agent(&path, "working", 4));
    // The read the wake asked for lands first: it holds no word of the agent's.
    drain_until(&mut worker, &woken, |worker| {
        source.completed.load(Ordering::SeqCst) > reads && worker.reader_idle()
    });
    harness.backend.release();
    settle(&mut worker, &woken);
    harness.backend.answers.lock().unwrap().clear();
    append_line(
        &path,
        &json!({"type":"assistant","sessionId":"native-a","timestamp":"2099-10-01T00:00:12Z",
            "message":{"role":"assistant","content":[{"type":"text","text":"빌드가 끝났습니다."}]}}),
    );
    append_line(&path, &ended("2099-10-01T00:00:13Z"));
    harness.backend.answer("배포 방법 결정 작업", "done", "");
    observe(&mut worker, &agent(&path, "done", 5));
    settle_with_ticks(&mut worker, &woken);
    let ends: Vec<(_, Vec<String>)> = client
        .ledger_updates_for_test()
        .into_iter()
        .filter_map(|update| match update {
            LedgerUpdate::TurnEnd { end, judgment, .. } => Some((
                end,
                judgment.missed.iter().map(|one| one.text.clone()).collect(),
            )),
            _ => None,
        })
        .collect();
    assert!(
        ends.iter()
            .any(|(_, asks)| asks.iter().any(|ask| ask == question)),
        "the question the end asked is in no record; ends recorded: {ends:?}; calls {}",
        harness.backend.calls()
    );
}
