//! Native fixture contract for factory-ask-guard B6/B7. These provider-shaped
//! records contain no operator data; the independent expected text and limits
//! come from the sealed contract and the accepted UserTurnContent contract.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use hide_session::Agent;
use hide_session::label_transcript::{
    LabelEventKind, LabelTranscript, LabelTranscriptRequest, read,
};
use hide_session::turns::refusal::{Refusal, RefusalKind};
use hide_session::turns::{
    QUESTION_CALL_LIMIT, TurnEnded, TurnTracker, UserTurnContent, UserTurnFact, UserTurnKind,
    Waiting,
};
use serde_json::{Value, json};

struct Session {
    home: tempfile::TempDir,
    path: PathBuf,
    request: LabelTranscriptRequest,
}

fn fixture(name: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

impl Session {
    fn question(agent: Agent) -> Self {
        let (name, relative) = match agent {
            Agent::Claude => (
                "claude-2.1.288-question.jsonl",
                ".claude/projects/-work-app/question-session.jsonl",
            ),
            Agent::Codex => (
                "codex-0.160.1-question.jsonl",
                ".codex/sessions/2026/10/07/rollout-2026-10-07T01-00-00-0199a000-0000-7000-8000-0000000000b1.jsonl",
            ),
            _ => unreachable!("these fixtures cover native Claude/Codex"),
        };
        Self::new(agent, relative, &fixture(&format!("user-turns/{name}")))
    }

    fn new(agent: Agent, relative: &str, contents: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, contents).unwrap();
        let request = LabelTranscriptRequest {
            account: Default::default(),
            agent,
            reference_kind: "path".to_owned(),
            reference_value: path.display().to_string(),
            cwd: Some("/work/app".to_owned()),
            checkpoint: None,
            subagents: BTreeMap::new(),
            turns: None,
            tools: None,
        };
        Self {
            home,
            path,
            request,
        }
    }

    fn read(&self) -> LabelTranscript {
        read(
            &hide_session::Accounts::new(self.home.path()),
            &self.request,
        )
        .unwrap()
    }

    fn resume(&mut self, answer: &LabelTranscript) {
        // Both request and answer cross the real helper's serde boundary.
        let mut request = self.request.clone();
        request.checkpoint = Some(answer.checkpoint.clone());
        request.turns = answer.turns.clone();
        self.request = serde_json::from_slice(&serde_json::to_vec(&request).unwrap()).unwrap();
    }

    fn append(&self, record: &Value) {
        writeln!(
            fs::OpenOptions::new()
                .append(true)
                .open(&self.path)
                .unwrap(),
            "{record}"
        )
        .unwrap();
    }

    fn native_question(&self, call: &str, questions: Value) -> Value {
        match self.request.agent {
            Agent::Claude => {
                json!({"type":"assistant","sessionId":"question-session","timestamp":"2026-10-07T01:00:02Z",
                "message":{"role":"assistant","content":[{"type":"tool_use","id":call,"name":"AskUserQuestion","input":{"questions":questions}}]}})
            }
            _ => json!({"type":"response_item","timestamp":"2026-10-07T01:00:02Z",
                "payload":{"type":"function_call","call_id":call,"name":"request_user_input","arguments":json!({"questions":questions}).to_string()}}),
        }
    }

    fn result(&self, call: &str) -> Value {
        match self.request.agent {
            Agent::Claude => {
                json!({"type":"user","sessionId":"question-session","timestamp":"2026-10-07T01:00:03Z",
                "message":{"role":"user","content":[{"type":"tool_result","tool_use_id":call,"content":"미리보기"}]}})
            }
            _ => json!({"type":"response_item","timestamp":"2026-10-07T01:00:03Z",
                "payload":{"type":"function_call_output","call_id":call,"output":"{\"answers\":{\"deploy\":{\"answers\":[\"미리보기\"]}}}"}}),
        }
    }

    fn human(&self, text: &str) -> Value {
        match self.request.agent {
            Agent::Claude => {
                json!({"type":"user","sessionId":"question-session","origin":{"kind":"human"},
                "timestamp":"2026-10-07T01:00:04Z","message":{"role":"user","content":text}})
            }
            _ => json!({"type":"response_item","timestamp":"2026-10-07T01:00:04Z",
                "payload":{"type":"message","role":"user","content":[{"type":"input_text","text":text}]}}),
        }
    }
}

fn fact(answer: &LabelTranscript) -> Option<UserTurnFact> {
    answer
        .turns
        .as_ref()
        .expect("native reader reports turns")
        .user_turn()
}

fn question(text: &str, choices: &[&str]) -> Value {
    json!([{"id":"choice","header":"선택","question":text,
        "options":choices.iter().map(|label| json!({"label":label,"description":"native option"})).collect::<Vec<_>>() }])
}

/// Codex 0.162.1 asks with `request_user_input_async`: the tool returns
/// `{"accepted":true}` at once, the turn goes on, and the operator's answer
/// comes later as a user message naming the call and the question.
const ASYNC_CALL: &str = "call_async_question_1";

impl Session {
    fn async_question() -> Self {
        Self::new(
            Agent::Codex,
            ".codex/sessions/2026/10/14/rollout-2026-10-14T02-15-54-0199a000-0000-7000-8000-0000000000c1.jsonl",
            &fixture("user-turns/codex-0.162.1-async-question.jsonl"),
        )
    }

    /// The record Codex writes for one answered question of an async call;
    /// `question_item_id` is a JSON array inside a string, as Codex writes it.
    fn async_reply(&self, call: &str, index: u32, answer: &str) -> Value {
        let id = json!(["request_user_input_async", call, index]).to_string();
        let body = json!([{"answer":answer,"question":"질문 본문은 매칭에 쓰이지 않는다","questionItemId":id}]);
        json!({"type":"response_item","timestamp":"2026-10-14T02:19:30Z",
            "payload":{"type":"message","role":"user","content":[{"type":"input_text",
            "text":format!("<send_user_message_question_reply>\n{body}\n</send_user_message_question_reply>")}]}})
    }
}

#[test]
fn an_async_codex_question_waits_though_its_tool_result_came_back_at_once() {
    let session = Session::async_question();
    let answer: LabelTranscript =
        serde_json::from_slice(&serde_json::to_vec(&session.read()).unwrap()).unwrap();
    assert_eq!(
        answer.turns.as_ref().unwrap().waiting(),
        Some(Waiting::Question)
    );
    assert_eq!(
        serde_json::to_value(fact(&answer)).unwrap(),
        json!({
            "kind":"question", "content":{"text":"배포 대상을 골라주세요\n검토 방식을 고르세요",
            "choices":["미리보기","운영","직접","자동"], "truncated":false}
        })
    );
}

#[test]
fn an_async_codex_question_is_answered_by_replies_matched_on_its_item_id_and_never_on_text() {
    let mut session = Session::async_question();
    let asked = session.read();
    session.resume(&asked);
    // Another call's reply, and a result for this call, answer nothing.
    session.append(&session.async_reply("call_other", 0, "미리보기"));
    session.append(&session.result(ASYNC_CALL));
    let unrelated = session.read();
    assert_eq!(fact(&unrelated), fact(&asked));
    session.resume(&unrelated);
    // The call asked two questions: one reply leaves the other open.
    session.append(&session.async_reply(ASYNC_CALL, 0, "미리보기"));
    let half = session.read();
    assert_eq!(
        half.turns.as_ref().unwrap().waiting(),
        Some(Waiting::Question)
    );
    session.resume(&half);
    session.append(&session.async_reply(ASYNC_CALL, 1, "직접"));
    let answered = session.read();
    assert_eq!(fact(&answered), None);
    assert_eq!(
        answered.turns.as_ref().unwrap().waiting(),
        Some(Waiting::Nothing)
    );
}

#[test]
fn a_question_reply_is_not_a_human_turn_but_a_typed_answer_still_ends_the_wait() {
    let mut session = Session::async_question();
    let asked = session.read();
    session.resume(&asked);
    session.append(&session.async_reply("call_other", 0, "미리보기"));
    let reply = session.read();
    // A human turn would have cleared the open question.
    assert_eq!(fact(&reply), fact(&asked));
    assert!(
        reply
            .events
            .iter()
            .all(|event| event.kind != LabelEventKind::Human),
        "{:?}",
        reply.events
    );
    session.resume(&reply);
    session.append(&session.human("미리보기로 해줘"));
    assert_eq!(fact(&session.read()), None);
}

#[test]
fn an_async_reply_that_cannot_be_placed_leaves_the_wait_unknown_not_nothing() {
    let mut session = Session::async_question();
    let asked = session.read();
    session.resume(&asked);
    let id = json!(["request_user_input_async", ASYNC_CALL]).to_string();
    let body = json!([{"answer":"미리보기","question":"q","questionItemId":id}]);
    session.append(&json!({"type":"response_item","timestamp":"2026-10-14T02:19:30Z",
        "payload":{"type":"message","role":"user","content":[{"type":"input_text",
        "text":format!("<send_user_message_question_reply>\n{body}\n</send_user_message_question_reply>")}]}}));
    let read = session.read();
    assert_eq!(read.turns.as_ref().unwrap().waiting(), None);
    assert_eq!(fact(&read), None);
}

#[test]
fn an_async_question_outlives_the_turn_that_asked_it() {
    let mut session = Session::async_question();
    let asked = session.read();
    session.resume(&asked);
    session.append(&json!({"type":"event_msg","timestamp":"2026-10-14T02:19:00Z","payload":{"type":"task_complete","turn_id":"turn-1"}}));
    session.append(&json!({"type":"event_msg","timestamp":"2026-10-14T02:19:10Z","payload":{"type":"task_started","turn_id":"turn-2","collaboration_mode_kind":"default"}}));
    let next_turn = session.read();
    assert_eq!(fact(&next_turn), fact(&asked));
    session.resume(&next_turn);
    session.append(&session.async_reply(ASYNC_CALL, 0, "미리보기"));
    session.append(&session.async_reply(ASYNC_CALL, 1, "직접"));
    assert_eq!(fact(&session.read()), None);
}

#[test]
fn native_question_fixtures_preserve_exact_text_and_choices_through_serde() {
    for agent in [Agent::Claude, Agent::Codex] {
        let session = Session::question(agent);
        let answer: LabelTranscript =
            serde_json::from_slice(&serde_json::to_vec(&session.read()).unwrap()).unwrap();
        assert_eq!(
            answer.turns.as_ref().unwrap().waiting(),
            Some(Waiting::Question)
        );
        assert_eq!(
            serde_json::to_value(fact(&answer)).unwrap(),
            json!({
                "kind":"question", "content":{"text":"배포 대상을 골라주세요\n검토 방식을 고르세요",
                "choices":["미리보기","운영","직접","자동"],
                "notes":["검토용 배포","공개 배포","직접 검토","자동 검토"], "truncated":false}
            })
        );
    }
}

#[test]
fn only_the_correlated_native_result_clears_a_question_and_a_replayed_call_stays_answered() {
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let asked = session.read();
        session.resume(&asked);
        session.append(&session.result("unrelated-call"));
        let unrelated = session.read();
        assert_eq!(fact(&unrelated), fact(&asked));
        session.resume(&unrelated);
        session.append(&session.result("question-1"));
        let answered = session.read();
        assert_eq!(
            fact(&answered),
            None,
            "{agent:?} native answer clears its fact"
        );
        session.resume(&answered);
        session.append(&session.native_question(
            "question-1",
            question("A replay must not ask again", &["Again"]),
        ));
        assert_eq!(fact(&session.read()), None, "{agent:?} call-id replay");
    }
}

/// 2026-11-23: Claude Code 2.1.330 drew a question before it wrote the call,
/// so a read between the two must say it holds nothing a dialog could ask
/// about (what the core reads again on), whether the question follows an
/// interrupted call or a call that ran in the same turn. A call still
/// waiting for its result is held, and the question's call, once written,
/// carries its words and choices.
#[test]
fn a_read_before_a_questions_call_holds_no_open_call_and_the_written_call_carries_its_words() {
    let records = fixture("user-turns/claude-2.1.330-question-after-interrupt.jsonl");
    let records: Vec<&str> = records.lines().collect();
    let call = records[5];
    let session = |before: &[&str]| {
        Session::new(
            Agent::Claude,
            ".claude/projects/-work-app/question-after-interrupt.jsonl",
            &format!("{}\n", before.join("\n")),
        )
    };
    let holds = |before: &[&str]| session(before).read().turns.unwrap().holds_open_call();
    assert!(holds(&records[..2]), "the Bash call has no result yet");
    for before in [&records[..5], &records[..3]] {
        assert!(!holds(before), "{} records", before.len());
        let mut session = session(before);
        let drawn = session.read();
        session.resume(&drawn);
        session.append(&serde_json::from_str::<Value>(call).unwrap());
        let read = session.read();
        assert!(read.turns.as_ref().unwrap().holds_open_call());
        let asked = fact(&read).expect("the call asks a question");
        assert_eq!(asked.kind, UserTurnKind::Question);
        let content = asked.content.expect("the call's words are read");
        assert_eq!(content.text(), "Which font should the title use?");
        assert_eq!(content.choices(), ["Serif", "Sans", "Mono"]);
    }
}

/// Only a format that marks each of the agent's records (Claude Code) can
/// say a turn holds no call: a running Codex turn may hold one it never
/// marks. And a call an earlier turn left without a result holds no dialog
/// of the next turn.
#[test]
fn only_a_turn_whose_every_call_is_marked_can_hold_no_open_call() {
    let codex = Session::new(
        Agent::Codex,
        ".codex/sessions/2026/10/07/rollout-2026-10-07T01-00-00-0199a000-0000-7000-8000-0000000000b4.jsonl",
        &[
            json!({"type":"session_meta","timestamp":"2026-10-07T01:00:00Z","payload":{"id":"0199a000-0000-7000-8000-0000000000b4","timestamp":"2026-10-07T01:00:00Z","cwd":"/work/app","originator":"codex_cli_rs","cli_version":"0.160.1","source":"cli","model_provider":"openai"}}),
            json!({"type":"event_msg","timestamp":"2026-10-07T01:00:00Z","payload":{"type":"task_started","turn_id":"turn-1","collaboration_mode_kind":"default"}}),
            json!({"type":"response_item","timestamp":"2026-10-07T01:00:01Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"빌드를 돌려줘"}]}}),
        ]
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>(),
    );
    let turns = codex.read().turns.unwrap();
    assert_eq!(turns.waiting(), Some(Waiting::Nothing));
    assert!(turns.holds_open_call(), "Codex marks no call");

    let records = fixture("user-turns/claude-2.1.330-question-after-interrupt.jsonl");
    let records: Vec<&str> = records.lines().collect();
    // A prompt, a Bash call that never got its result, and the next prompt.
    let claude = Session::new(
        Agent::Claude,
        ".claude/projects/-work-app/question-after-interrupt.jsonl",
        &format!("{}\n{}\n{}\n", records[0], records[1], records[4]),
    );
    assert!(!claude.read().turns.unwrap().holds_open_call());
}

#[test]
fn a_human_answer_or_native_abort_clears_question_content() {
    for agent in [Agent::Claude, Agent::Codex] {
        for interrupted in [false, true] {
            let mut session = Session::question(agent);
            let asked = session.read();
            session.resume(&asked);
            let record = if interrupted && agent == Agent::Codex {
                json!({"type":"event_msg","timestamp":"2026-10-07T01:00:04Z","payload":{"type":"turn_aborted","turn_id":"turn-1"}})
            } else {
                session.human(if interrupted {
                    "[Request interrupted by user]"
                } else {
                    "미리보기로 해줘"
                })
            };
            session.append(&record);
            assert_eq!(
                fact(&session.read()),
                None,
                "{agent:?} interruption={interrupted}"
            );
        }
    }
}

#[test]
fn anchor_replay_and_session_replacement_do_not_reopen_an_answered_question() {
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let asked = session.read();
        session.resume(&asked);
        session.append(&session.result("question-1"));
        let answered = session.read();
        session.resume(&answered);
        session.request.checkpoint = asked.anchor.clone();
        assert_eq!(fact(&session.read()), None, "{agent:?} anchor replay");

        // A shorter replacement is a rescan, so a question from the prior
        // incarnation does not carry into the replacement's first record.
        let first = fs::read_to_string(&session.path)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .to_owned();
        session.resume(&asked);
        fs::write(&session.path, format!("{first}\n")).unwrap();
        let replaced = session.read();
        assert!(replaced.rescanned.is_some());
        assert_eq!(fact(&replaced), None, "{agent:?} replacement");
    }
}

/// One question of one choice at a time is a pick a phone can make by the
/// choice's place, with what the agent says under each choice; a question of
/// several choices at once, or several questions, is answered by text alone.
#[test]
fn one_question_of_one_choice_keeps_each_choice_note_and_is_one_pick() {
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let asked = session.read();
        session.resume(&asked);
        session.append(&session.human("one question"));
        let one = json!([{"question":"어느 쪽으로 할까요?","header":"방식","multiSelect":false,"options":[
            {"label":"전부 반영","description":"리뷰 4건을 이 PR에서 고칩니다"},
            {"label":"나눠서"}]}]);
        session.append(&session.native_question("one", one));
        let answer: LabelTranscript =
            serde_json::from_slice(&serde_json::to_vec(&session.read()).unwrap()).unwrap();
        let content = fact(&answer).unwrap().content.unwrap();
        assert_eq!(content.choices(), ["전부 반영", "나눠서"]);
        assert_eq!(content.note(0), Some("리뷰 4건을 이 PR에서 고칩니다"));
        assert_eq!(content.note(1), None);
        assert!(content.pick_one(), "{agent:?}");

        let mut several = Session::question(agent);
        let first = several.read();
        several.resume(&first);
        several.append(&several.human("several at once"));
        let many = json!([{"question":"무엇을 넣을까요?","multiSelect":true,"options":[{"label":"A"},{"label":"B"}]}]);
        several.append(&several.native_question("many", many));
        let content = fact(&several.read()).unwrap().content.unwrap();
        assert!(!content.pick_one(), "{agent:?}");
        assert_eq!(content.note(0), None);
    }
    // Two questions in one call are answered in turn, never by one pick.
    let two = fact(&Session::question(Agent::Claude).read())
        .unwrap()
        .content
        .unwrap();
    assert!(!two.pick_one());
}

#[test]
fn native_content_limits_cut_utf8_and_report_omitted_questions_and_choices() {
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let asked = session.read();
        session.resume(&asked);
        session.append(&session.human("new question"));
        let text = "질".repeat(2731);
        let choice = "선".repeat(86);
        let choices = vec![choice.as_str(); 9];
        session.append(&session.native_question("question-limit", question(&text, &choices)));
        let content = fact(&session.read()).unwrap().content.unwrap();
        assert_eq!(content.text(), "질".repeat(2730));
        assert_eq!(content.choices(), vec!["선".repeat(85); 8]);
        assert!(content.truncated());

        let mut second = Session::question(agent);
        let first = second.read();
        second.resume(&first);
        second.append(&second.human("multiple questions"));
        second.append(&second.native_question(
            "many",
            Value::Array((0..9).map(|_| question("Q", &[])[0].clone()).collect()),
        ));
        let content = fact(&second.read()).unwrap().content.unwrap();
        assert_eq!(content.text(), "Q\nQ\nQ\nQ\nQ\nQ\nQ\nQ");
        assert!(content.truncated(), "omitting a native question is visible");
    }
}

#[test]
fn a_native_call_id_past_its_bound_is_a_reported_read_failure() {
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let asked = session.read();
        session.resume(&asked);
        session.append(&session.native_question(&"x".repeat(257), question("Q", &["A"])));
        assert_eq!(
            read(
                &hide_session::Accounts::new(session.home.path()),
                &session.request
            )
            .unwrap_err(),
            hide_session::ReadRefusal::Refused("user_turn_capacity".into())
        );
    }
}

/// More questions waiting at once than the tracker keeps: what the turn
/// waits for is not known, so no bell rings and no question is shown, and
/// the read goes on, so the person's message or the new turn after them is
/// read and settles it. A failed read here used to be read again from the
/// same place every time and never reached that message.
#[test]
fn more_waiting_questions_than_kept_are_unknown_until_a_person_writes_or_a_turn_starts() {
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let asked = session.read();
        session.resume(&asked);
        // The fixture already holds one unanswered call.
        for index in 1..=QUESTION_CALL_LIMIT {
            session.append(
                &session.native_question(&format!("capacity-{index}"), question("Q", &["A"])),
            );
        }
        let crowded = read(
            &hide_session::Accounts::new(session.home.path()),
            &session.request,
        )
        .unwrap_or_else(|reason| panic!("{agent:?}: the read stopped: {reason}"));
        assert_eq!(
            crowded.turns.as_ref().unwrap().waiting(),
            None,
            "{agent:?}: not known"
        );
        assert_eq!(fact(&crowded), None, "{agent:?}: no question is shown");
        session.resume(&crowded);
        if agent == Agent::Claude {
            session.append(&session.human("미리보기"));
        } else {
            session.append(&json!({"type":"event_msg","timestamp":"2026-10-07T01:00:05Z",
                "payload":{"type":"task_started","turn_id":"turn-2","collaboration_mode_kind":"default"}}));
        }
        let settled = session.read();
        assert_eq!(
            settled.turns.as_ref().unwrap().waiting(),
            Some(Waiting::Nothing),
            "{agent:?}"
        );
    }
}

/// An interview turn: one prompt, then more native questions than a turn
/// keeps open at once, each answered before the next is asked. The bound is
/// on questions that wait, so the read goes on and no question waits. Before
/// this held, the ninth answered question failed every read of the session
/// from the last saved position, and the doorbell held each letter to that
/// pane as `session_unread` until it expired.
#[test]
fn questions_answered_one_after_another_never_fill_a_turn() {
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        // The fixture's own question is the first of the turn.
        session.append(&session.result("question-1"));
        for index in 2..=QUESTION_CALL_LIMIT {
            let call = format!("interview-{index}");
            session.append(&session.native_question(&call, question("Q", &["A"])));
            session.append(&session.result(&call));
        }
        let full = session.read();
        assert_eq!(fact(&full), None, "{agent:?}: every question is answered");
        session.resume(&full);
        let call = "interview-next";
        session.append(&session.native_question(call, question("Q", &["A"])));
        session.append(&session.result(call));
        let next = read(
            &hide_session::Accounts::new(session.home.path()),
            &session.request,
        )
        .unwrap_or_else(|reason| panic!("{agent:?}: an answered question refused: {reason}"));
        assert_eq!(fact(&next), None, "{agent:?}");
        if agent == Agent::Claude {
            // Claude's turn has no mode to settle: nothing waits, so a bell
            // can ring. Codex's fixture turn runs in plan mode and is open.
            assert_eq!(
                next.turns.as_ref().unwrap().waiting(),
                Some(Waiting::Nothing)
            );
        }
    }
}

#[test]
fn oversized_native_questions_and_answers_keep_their_turn_without_their_content() {
    for agent in [Agent::Claude, Agent::Codex] {
        for answering in [false, true] {
            let mut session = Session::question(agent);
            let asked = session.read();
            assert_eq!(fact(&asked).unwrap().kind, UserTurnKind::Question);
            session.resume(&asked);
            let mut record = if answering {
                session.result("question-1")
            } else {
                session.native_question("question-large", question("", &["A"]))
            };
            let path = if agent == Agent::Claude {
                "/message/content/0/content"
            } else {
                "/payload/output"
            };
            if answering {
                *record.pointer_mut(path).unwrap() = json!("");
            }
            // Include the physical newline in the source-admission budget.
            let huge =
                "x".repeat(hide_session::SESSION_LINE_LIMIT_BYTES - record.to_string().len());
            if answering {
                *record.pointer_mut(path).unwrap() = json!(huge);
            } else {
                record = session.native_question("question-large", question(&huge, &["A"]));
            }
            assert_eq!(
                record.to_string().len() + 1,
                hide_session::SESSION_LINE_LIMIT_BYTES + 1
            );
            session.append(&record);
            // The discarded record still answers or asks its call; a large
            // question waits with its content absent rather than invented.
            let read = session.read();
            if answering {
                assert_eq!(fact(&read), None, "{agent:?}");
            } else {
                let waiting = fact(&read).unwrap();
                assert_eq!(waiting.kind, UserTurnKind::Question, "{agent:?}");
                assert_eq!(waiting.content, None, "{agent:?}");
            }
        }
    }
}

#[test]
fn a_lost_screenshot_message_keeps_the_wait_and_an_unreadable_record_holds_it_until_a_person_writes()
 {
    let huge = "A".repeat(hide_session::SESSION_LINE_LIMIT_BYTES);
    let waiting = |answer: &LabelTranscript| answer.turns.as_ref().unwrap().waiting();
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let asked = session.read();
        session.resume(&asked);
        session.append(&session.result("question-1"));
        if agent == Agent::Codex {
            session.append(
                &json!({"type":"event_msg","timestamp":"2026-10-07T01:00:03Z",
                "payload":{"type":"task_complete","turn_id":"turn-1"}}),
            );
        }
        let answered = session.read();
        assert_eq!(waiting(&answered), Some(Waiting::Nothing), "{agent:?}");
        session.resume(&answered);
        // A person's message with a pasted screenshot loses its text; it
        // could only have cleared a wait, so the wait read stands.
        session.append(&match agent {
            Agent::Claude => json!({"type":"user","sessionId":"question-session",
                "timestamp":"2026-10-07T01:00:05Z","message":{"role":"user","content":[
                    {"type":"text","text":"이 화면 봐줘"},
                    {"type":"image","source":{"type":"base64","media_type":"image/png","data":huge}}]}}),
            _ => json!({"type":"response_item","timestamp":"2026-10-07T01:00:05Z",
                "payload":{"type":"message","role":"user","content":[
                    {"type":"input_text","text":"이 화면 봐줘"},
                    {"type":"input_image","image_url":format!("data:image/png;base64,{huge}")}]}}),
        });
        let lost = session.read();
        assert_eq!(
            lost.skipped_reasons.get("conversation_capacity"),
            Some(&1),
            "{agent:?}"
        );
        assert_eq!(waiting(&lost), Some(Waiting::Nothing), "{agent:?}");
        session.resume(&lost);
        // An envelope nothing certifies may have asked: the wait is not
        // known until a person writes.
        session.append(&json!({"kind":"unknown","data":huge}));
        let unknown = session.read();
        assert_eq!(waiting(&unknown), None, "{agent:?}");
        session.resume(&unknown);
        session.append(&session.human("다음 단계로 가자"));
        assert_eq!(
            waiting(&session.read()),
            Some(Waiting::Nothing),
            "{agent:?}"
        );
    }
}

#[test]
fn a_large_native_question_at_the_record_cap_still_truncates_its_content() {
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let asked = session.read();
        session.resume(&asked);
        session.append(&session.result("question-1"));
        let envelope = session.native_question("question-large", question("", &["A"]));
        let text =
            "x".repeat(hide_session::SESSION_LINE_LIMIT_BYTES - envelope.to_string().len() - 1);
        let record = session.native_question("question-large", question(&text, &["A"]));
        assert_eq!(
            record.to_string().len() + 1,
            hide_session::SESSION_LINE_LIMIT_BYTES
        );
        session.append(&record);
        let content = fact(&session.read()).unwrap().content.unwrap();
        assert_eq!(content.text(), "x".repeat(8192));
        assert_eq!(content.choices(), ["A"]);
        assert!(content.truncated());
    }
}

#[test]
fn a_native_question_without_a_valid_correlation_is_a_reported_read_failure() {
    for agent in [Agent::Claude, Agent::Codex] {
        for invalid in [None, Some(Value::Null), Some(json!("")), Some(json!(17))] {
            let session = Session::question(agent);
            let mut record = session.native_question("question-invalid", question("Q", &["A"]));
            let (path, key) = if agent == Agent::Claude {
                ("/message/content/0", "id")
            } else {
                ("/payload", "call_id")
            };
            let native = record.pointer_mut(path).unwrap().as_object_mut().unwrap();
            if let Some(invalid) = invalid {
                native.insert(key.to_owned(), invalid);
            } else {
                native.remove(key);
            }
            session.append(&record);
            assert_eq!(
                read(
                    &hide_session::Accounts::new(session.home.path()),
                    &session.request
                )
                .unwrap_err(),
                hide_session::ReadRefusal::Refused("user_turn_invalid".into())
            );
        }
    }
}

#[test]
fn a_completed_native_plan_carries_its_text_and_clears_on_answer_without_invented_choices() {
    let contents = fixture(
        "adapters/codex-0.160.1-plan/sessions/2026/10/07/rollout-2026-10-07T01-00-00-0199a000-0000-7000-8000-0000000000a1.jsonl",
    );
    let mut session = Session::new(
        Agent::Codex,
        ".codex/sessions/2026/10/07/rollout-2026-10-07T01-00-00-0199a000-0000-7000-8000-0000000000a1.jsonl",
        &contents,
    );
    let plan = session.read();
    assert_eq!(
        serde_json::to_value(fact(&plan)).unwrap(),
        json!({"kind":"plan_approval",
        "content":{"text":"1. 입력 검증을 고친다\n2. 테스트를 더한다","choices":[],"truncated":false}})
    );
    session.resume(&plan);
    session.append(&session.human("Implement the plan."));
    let answered = session.read();
    assert_eq!(fact(&answered), None);
    session.resume(&answered);
    session.append(
        &json!({"type":"event_msg","timestamp":"2026-10-07T01:00:04Z",
        "payload":{"type":"task_complete","turn_id":"turn-2"}}),
    );
    assert_eq!(
        fact(&session.read()),
        None,
        "repeated native turn completion cannot reopen a plan"
    );
}

#[test]
fn missing_native_content_stays_absent_and_plain_question_prose_is_no_native_fact() {
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let asked = session.read();
        session.resume(&asked);
        session.append(&session.result("question-1"));
        let prose = if agent == Agent::Claude {
            json!({"type":"assistant","sessionId":"question-session","timestamp":"2026-10-07T01:00:04Z",
                "message":{"role":"assistant","content":[{"type":"text","text":"Which choice would you prefer?"}]}})
        } else {
            json!({"type":"response_item","timestamp":"2026-10-07T01:00:04Z",
                "payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"An example <proposed_plan> is not a plan. Which choice would you prefer?"}]}})
        };
        session.append(&prose);
        let no_native_question = session.read();
        assert_eq!(
            fact(&no_native_question),
            None,
            "{agent:?} prose supplies no native fact"
        );
        session.resume(&no_native_question);
        session.append(&session.human("new request"));
        session.append(&session.native_question("missing", json!([{"header":"No text"}])));
        assert_eq!(
            fact(&session.read()),
            Some(UserTurnFact {
                kind: UserTurnKind::Question,
                content: None
            })
        );

        fs::remove_file(&session.path).unwrap();
        assert!(
            read(
                &hide_session::Accounts::new(session.home.path()),
                &session.request
            )
            .is_err(),
            "an unreadable source supplies no fabricated fact"
        );
    }
}

#[test]
fn old_checkpoints_keep_their_kind_and_foreign_content_cannot_exceed_the_contract() {
    let old: TurnTracker = serde_json::from_value(json!({"through":5,"last":{
        "id":"turn-1","mode":"plan","plan":true,"end":"completed","answered":false}}))
    .unwrap();
    assert_eq!(
        old.user_turn(),
        Some(UserTurnFact {
            kind: UserTurnKind::PlanApproval,
            content: None
        })
    );
    for content in [
        json!({"text":"x".repeat(8193),"choices":[],"truncated":true}),
        json!({"text":"Q","choices":vec!["A";9],"truncated":true}),
        json!({"text":"Q","choices":["x".repeat(257)],"truncated":true}),
    ] {
        assert!(serde_json::from_value::<UserTurnContent>(content).is_err());
    }
}

/// with-hide/hide#4066: Claude Code 2.1.348 writes `continued-in` in a pane's
/// session when `/bg` or `←` moves the conversation to a background session,
/// nothing more while that one works, and its `SessionStart:resume` hook
/// records in this same file when `claude --resume` takes it up in the pane
/// again (the record shapes captured 2026-12-16, with no operator data).
/// The real reader holds the move across a resumed read and lets it go at
/// the resume, while the start before the move does not end it.
#[test]
fn a_claude_session_moved_to_the_background_reads_back_once_it_is_resumed() {
    let start = |name: &str, at: &str| {
        json!({"isSidechain":false,"type":"attachment","timestamp":at,
            "sessionId":"bg-session","version":"2.1.348",
            "attachment":{"type":"hook_success","hookName":name,"hookEvent":"SessionStart","exitCode":0}})
    };
    let records = [
        start("SessionStart:startup", "2026-12-16T14:15:54.383Z"),
        json!({"type":"user","sessionId":"bg-session","origin":{"kind":"human"},
            "timestamp":"2026-12-16T14:16:00Z","message":{"role":"user","content":"hello"}}),
        json!({"type":"assistant","sessionId":"bg-session","timestamp":"2026-12-16T14:16:01Z",
            "message":{"role":"assistant","content":[{"type":"text","text":"ok"}]}}),
        json!({"type":"system","subtype":"turn_duration","isSidechain":false,
            "sessionId":"bg-session","timestamp":"2026-12-16T14:16:02Z"}),
        json!({"type":"continued-in","timestamp":"2026-12-16T14:17:06.638Z","sessionId":"bg-session",
            "continuedInSessionId":"9bacd703-550f-4984-91d3-91ad5f869d0d"}),
    ];
    let contents: String = records.iter().map(|record| format!("{record}\n")).collect();
    let mut session = Session::new(
        Agent::Claude,
        ".claude/projects/-work-app/bg-session.jsonl",
        &contents,
    );
    let moved = |answer: &LabelTranscript| {
        answer
            .turns
            .as_ref()
            .and_then(|turns| turns.continued_in().map(str::to_owned))
    };
    let background = Some("9bacd703-550f-4984-91d3-91ad5f869d0d".to_owned());
    let read = session.read();
    assert_eq!(moved(&read), background, "the move is read");
    session.resume(&read);
    session.append(&json!({"type":"cost-state","sessionId":"bg-session"}));
    let read = session.read();
    assert_eq!(moved(&read), background, "a resumed read keeps it");
    session.resume(&read);
    session.append(&start("SessionStart:resume", "2026-12-16T14:23:43.048Z"));
    let read = session.read();
    assert_eq!(moved(&read), None, "the resume in the pane ends it");
}

/// One assistant record of `agent`, its words `text`.
fn says(agent: Agent, text: &str, second: u32) -> Value {
    let at = format!("2026-10-07T01:02:{second:02}Z");
    match agent {
        Agent::Claude => json!({"type":"assistant","sessionId":"question-session","timestamp":at,
            "message":{"role":"assistant","content":[{"type":"text","text":text}]}}),
        _ => json!({"type":"response_item","timestamp":at,
            "payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]}}),
    }
}

/// The record `agent` ends a turn with.
fn end_record(agent: Agent) -> Value {
    match agent {
        Agent::Claude => json!({"type":"system","subtype":"turn_duration","isSidechain":false,
            "sessionId":"question-session","timestamp":"2026-10-07T01:02:09Z"}),
        _ => json!({"type":"event_msg","timestamp":"2026-10-07T01:02:09Z",
            "payload":{"type":"task_complete","turn_id":"turn-1"}}),
    }
}

/// A turn no message began, which the agent's own
/// background work woke it for, stands after a line of its own, so it is
/// told from the turn before it. Every read gives it the same line, whether
/// it reads from the start, on from the read before or from the last message
/// again, and it is no message a reader comes back to.
#[test]
fn a_turn_the_agent_began_by_itself_stands_after_a_line_of_its_own() {
    use hide_session::label_transcript::LabelEvent;
    let lines = |events: &[LabelEvent]| -> Vec<(u64, bool)> {
        events
            .iter()
            .filter(|event| event.begins_own_turn())
            .map(|event| (event.offset, event.is_message()))
            .collect()
    };
    for agent in [Agent::Claude, Agent::Codex] {
        let mut session = Session::question(agent);
        let ended = |session: &Session| session.read().turns.unwrap().ended();
        session.append(&session.result("question-1"));
        session.append(&says(agent, "빌드를 돌려 두었습니다.", 5));
        session.append(&end_record(agent));
        let rested = session.read();
        assert_eq!(
            lines(&rested.events),
            [],
            "{agent:?}: the person's own turn"
        );
        assert_eq!(ended(&session), Some(TurnEnded::Completed), "{agent:?}");

        let whole = session.request.clone();
        session.resume(&rested);
        session.append(&json!({"type":"user","sessionId":"question-session",
            "timestamp":"2026-10-07T01:02:10Z","origin":{"kind":"task-notification"},
            "message":{"role":"user","content":"<task-notification>\n<task-id>bg1</task-id>\n<status>completed</status>\n</task-notification>"}}));
        let woken = fs::metadata(&session.path).unwrap().len();
        session.append(&says(agent, "빌드가 끝났습니다.", 11));
        let working = session.read();
        assert_eq!(
            lines(&working.events),
            [(woken, false)],
            "{agent:?}: read on"
        );
        assert_eq!(
            working.turns.as_ref().unwrap().ended(),
            None,
            "{agent:?}: the end before is not this turn's"
        );
        assert!(working.anchor.is_none(), "{agent:?}: no message came");

        session.resume(&working);
        session.append(&says(agent, "A와 B 중 어디에 배포할까요?", 12));
        session.append(&end_record(agent));
        let on = session.read();
        assert_eq!(lines(&on.events), [], "{agent:?}: the line is given once");
        assert_eq!(
            on.turns.as_ref().unwrap().ended(),
            Some(TurnEnded::Completed),
            "{agent:?}: its own end"
        );

        // A reader that lost its events starts at the last message again.
        session.resume(&on);
        session.request.checkpoint = rested.anchor.clone();
        assert_eq!(
            lines(&session.read().events),
            [(woken, false)],
            "{agent:?}: from the last message"
        );
        session.request = whole;
        assert_eq!(
            lines(&session.read().events),
            [(woken, false)],
            "{agent:?}: from the start"
        );
    }
}

/// A turn the agent began by itself after one the operator interrupted ends
/// as its own records say, not as the interrupted one did.
#[test]
fn a_woken_turn_after_an_interrupted_one_ends_as_its_own() {
    let mut session = Session::question(Agent::Claude);
    session.append(&session.human("[Request interrupted by user]"));
    let interrupted = session.read();
    assert_eq!(
        interrupted.turns.as_ref().unwrap().ended(),
        Some(TurnEnded::Interrupted)
    );
    session.resume(&interrupted);
    session.append(&says(Agent::Claude, "빌드가 끝났습니다.", 11));
    session.append(&end_record(Agent::Claude));
    assert_eq!(
        session.read().turns.unwrap().ended(),
        Some(TurnEnded::Completed)
    );
}

/// Words a person types into a turn the agent began by itself make it theirs,
/// and Claude Code writes them in no message: the turn runs on past the end
/// before it, and its own end is the next one, read at once or on the way.
#[test]
fn words_typed_into_a_turn_the_agent_began_by_itself_make_it_the_persons() {
    let typed = json!({"type": "attachment", "sessionId": "question-session", "isSidechain": false,
        "timestamp": "2026-10-07T01:02:12Z", "attachment": {"type": "queued_command",
        "commandMode": "prompt", "prompt": "테스트도 돌려줘", "origin": {"kind": "human"}}});
    let says = |text, second| says(Agent::Claude, text, second);
    let mut session = Session::question(Agent::Claude);
    session.append(&session.result("question-1"));
    session.append(&says("빌드를 돌려 두었습니다.", 5));
    session.append(&end_record(Agent::Claude));
    let rested = session.read();
    session.resume(&rested);
    let from_rest = session.request.clone();
    let rest = [
        says("빌드가 끝났습니다.", 11),
        typed,
        says("테스트도 통과했습니다.", 13),
        end_record(Agent::Claude),
    ];
    let mut seen = Vec::new();
    for record in &rest {
        session.append(record);
        let read = session.read();
        let own = read.events.iter().any(|event| event.begins_own_turn());
        seen.push((own, read.turns.as_ref().unwrap().ended()));
        session.resume(&read);
    }
    let ended = Some(TurnEnded::Completed);
    assert_eq!(
        seen,
        [(true, None), (false, None), (false, None), (false, ended)]
    );
    session.request = from_rest;
    assert_eq!(session.read().turns.unwrap().ended(), ended, "in one read");
}

/// The words of a turn the agent began by itself are read back whole from
/// where its line stands, as a person's turn is from its message.
#[test]
fn the_turn_an_agent_began_by_itself_is_read_back_by_its_line() {
    use hide_session::label_transcript::{WorkTurnRequest, read_work_turn, work_turn};
    let session = Session::question(Agent::Claude);
    session.append(&session.result("question-1"));
    session.append(&says(Agent::Claude, "빌드를 돌려 두었습니다.", 5));
    session.append(&end_record(Agent::Claude));
    session.append(&says(Agent::Claude, "빌드가 끝났습니다.", 11));
    session.append(&says(Agent::Claude, "어디에 배포할까요?", 12));
    session.append(&end_record(Agent::Claude));
    let read = session.read();
    let line = read
        .events
        .iter()
        .find(|event| event.begins_own_turn())
        .expect("the line of its own");
    let judged = work_turn(&read.events, line.offset).unwrap();
    assert_eq!(judged.assistant, "빌드가 끝났습니다.\n어디에 배포할까요?");
    let turn = WorkTurnRequest {
        agent: Agent::Claude,
        session_id: read.confirmed.native_session_id.clone().unwrap(),
        path: read.confirmed.source_path.clone(),
        cwd: "/work/app".to_owned(),
        offset: line.offset,
        witness: judged.witness(),
    };
    let accounts = hide_session::Accounts::new(session.home.path());
    assert_eq!(read_work_turn(&accounts, &turn).unwrap(), judged);
}

/// Folds what `agent`'s `records` say of its turns, as each read does.
fn tracked(agent: Agent, records: &[Value]) -> TurnTracker {
    let contents: String = records.iter().map(|record| format!("{record}\n")).collect();
    let mut turns = TurnTracker::default();
    for (offset, mark) in hide_session::parse_events(agent, &contents).turn_marks {
        turns.fold(offset, &mark);
    }
    turns
}

/// How each prefix of `records` leaves the last turn.
fn ends(agent: Agent, records: &[Value]) -> Vec<Option<TurnEnded>> {
    (1..=records.len())
        .map(|read| tracked(agent, &records[..read]).ended())
        .collect()
}

/// agy 1.6.6 runs no hook and writes no end when the operator stops it, so
/// its own steps say where the turn stands: a prompt with no answer never
/// ran, whatever a hook hands agy after it, a cut step stopped the turn
/// whatever a second tool writes after it, and an answer that calls no tool
/// finished it, until a task it left wakes it again.
#[test]
fn an_agy_turn_ends_as_its_own_steps_say() {
    let step = |source: &str, kind: &str, status: &str, calls: &[&str]| {
        let calls: Vec<_> = calls
            .iter()
            .map(|name| json!({"name": name, "args": {}}))
            .collect();
        json!({"step_index": 1, "source": source, "type": kind, "status": status,
            "created_at": "2026-12-31T00:00:00Z", "content": "words", "tool_calls": calls})
    };
    let prompt = |text: &str| {
        json!({"step_index": 1, "source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE",
            "created_at": "2026-12-31T00:00:00Z",
            "content": format!("<USER_REQUEST>\n{text}\n</USER_REQUEST>")})
    };
    let given = step("SYSTEM_SDK", "SYSTEM_MESSAGE", "DONE", &[]);
    let calls = step("MODEL", "PLANNER_RESPONSE", "DONE", &["run_command"]);
    let result = step("MODEL", "GENERIC", "DONE", &[]);
    let answer = step("MODEL", "PLANNER_RESPONSE", "DONE", &[]);
    let woken = step("SYSTEM", "SYSTEM_MESSAGE", "DONE", &[]);
    let cut = |kind: &str| step("MODEL", kind, "CANCELED", &[]);
    let (never, stopped, finished) = (
        Some(TurnEnded::Unanswered),
        Some(TurnEnded::Interrupted),
        Some(TurnEnded::Completed),
    );
    for (records, expected) in [
        (vec![prompt("go"), given.clone()], vec![never, never]),
        (
            vec![
                prompt("go"),
                calls.clone(),
                cut("GENERIC"),
                result.clone(),
                prompt("again"),
            ],
            vec![never, None, stopped, stopped, never],
        ),
        (
            vec![prompt("go"), cut("PLANNER_RESPONSE")],
            vec![never, stopped],
        ),
        (
            vec![
                prompt("go"),
                calls.clone(),
                result.clone(),
                answer.clone(),
                woken,
                calls,
                result,
                answer,
            ],
            vec![never, None, None, finished, finished, None, None, finished],
        ),
        // A letter's bell is a prompt Hide types: it starts a turn as the
        // operator's words do.
        (
            vec![
                prompt("go"),
                step("MODEL", "PLANNER_RESPONSE", "DONE", &[]),
                prompt("<system-reminder>1 letter</system-reminder>"),
            ],
            vec![never, finished, never],
        ),
    ] {
        assert_eq!(ends(Agent::Antigravity, &records), expected, "{records:?}");
    }
}

/// Grok 1.0.116 records nothing but the prompt of a turn stopped before its
/// first output, and why the provider refused one it ended itself.
#[test]
fn a_grok_turn_ends_as_its_records_say_and_a_prompt_alone_never_ran() {
    let update = |update: Value| {
        json!({"timestamp": 1798677000, "method": "session/update",
            "params": {"sessionId": "s", "update": update}})
    };
    let ended = |stop: &str, error: Value| {
        json!({"timestamp": 1798677009, "method": "_x.ai/session/update", "params": {"sessionId": "s",
            "update": {"sessionUpdate": "turn_completed", "prompt_id": "p", "stop_reason": stop, "error": error}}})
    };
    let words = |kind: &str| {
        update(json!({"sessionUpdate": kind, "content": {"type": "text", "text": "words"}}))
    };
    let prompt = words("user_message_chunk");
    let mut wake = prompt.clone();
    wake["params"]["update"]["_meta"] = json!({"hideFromScrollback": true});
    let thought = words("agent_thought_chunk");
    let (never, stopped, finished) = (
        Some(TurnEnded::Unanswered),
        Some(TurnEnded::Interrupted),
        Some(TurnEnded::Completed),
    );
    for (records, expected) in [
        (
            vec![
                prompt.clone(),
                thought.clone(),
                ended("end_turn", Value::Null),
                wake,
            ],
            vec![never, None, finished, never],
        ),
        (
            vec![prompt.clone(), thought, ended("cancelled", Value::Null)],
            vec![never, None, stopped],
        ),
    ] {
        assert_eq!(ends(Agent::Grok, &records), expected, "{records:?}");
    }
    let refused = |stop: &str, data: &str| {
        let error = json!({"code": -32603, "message": "Internal error", "data": {"message": data}});
        let turns = tracked(Agent::Grok, &[prompt.clone(), ended(stop, error)]);
        assert_eq!(turns.ended(), finished, "no one stopped it");
        turns.refusal().cloned().unwrap()
    };
    let (key, minute, plan) = (
        "Unauthorized (401): Invalid API key",
        "Rate limit of 3 requests per minute",
        "You hit your weekly limit",
    );
    for (stop, data, kind) in [
        ("error", key, RefusalKind::Error),
        ("rate_limit", minute, RefusalKind::Error),
        ("rate_limit", plan, RefusalKind::Limit),
    ] {
        let line = data.to_owned();
        assert_eq!(refused(stop, data), Refusal { kind, line });
    }
}

/// A turn Claude Code's provider refused has ended, with why, though no
/// `turn_duration` follows: the compaction of 2.1.358 that failed in the
/// middle of one runs no hook either. A refusal the agent goes on after
/// ended nothing.
#[test]
fn a_claude_refusal_ends_its_turn_unless_the_agent_goes_on() {
    let record = |kind: &str, more: Value| {
        let mut record = json!({"type": kind, "sessionId": "failed", "isSidechain": false,
            "timestamp": "2026-12-31T00:00:09Z"});
        for (key, value) in more.as_object().unwrap() {
            record[key] = value.clone();
        }
        record
    };
    let prompt = record(
        "user",
        json!({"origin": {"kind": "human"}, "message": {"role": "user", "content": "go on"}}),
    );
    let says =
        |text: &str| json!({"role": "assistant", "content": [{"type": "text", "text": text}]});
    let reply = record("assistant", json!({"message": says("working")}));
    let refused = |error: &str, text: &str| {
        record(
            "assistant",
            json!({"isApiErrorMessage": true, "error": error, "message": says(text)}),
        )
    };
    let end = record("system", json!({"subtype": "turn_duration"}));
    let too_long = "Prompt is too long \u{b7} automatic compaction failed: 500";
    let failed = refused("invalid_request", too_long);
    let started = [prompt, reply.clone()];
    let after = |more: &[Value]| tracked(Agent::Claude, &[&started[..], more].concat());

    for records in [vec![failed.clone()], vec![failed.clone(), end.clone()]] {
        let turns = after(&records);
        assert_eq!(turns.ended(), Some(TurnEnded::Completed));
        let refusal = turns.refusal().unwrap();
        assert_eq!(
            (refusal.kind, refusal.line.as_str()),
            (RefusalKind::Error, too_long)
        );
    }
    let went_on = after(&[failed.clone(), reply.clone()]);
    assert_eq!((went_on.ended(), went_on.refusal()), (None, None));
    let finished = after(&[failed, reply, end]);
    assert_eq!(finished.ended(), Some(TurnEnded::Completed));
    assert_eq!(finished.refusal(), None);

    let kind = |text: &str| {
        after(&[refused("rate_limit", text)])
            .refusal()
            .unwrap()
            .kind
    };
    assert_eq!(kind("You've hit your 5-hour limit"), RefusalKind::Limit);
    let busy = "API Error: Server is temporarily limiting requests (not your usage limit)";
    assert_eq!(kind(busy), RefusalKind::Error);
}

/// Codex sends no hook event for a turn its provider refused: its record
/// says why the turn ended.
#[test]
fn a_codex_turn_that_ended_on_an_error_says_why() {
    let event = |payload: Value| json!({"type": "event_msg", "timestamp": "2026-12-31T00:00:00Z", "payload": payload});
    let start = event(
        json!({"type": "task_started", "turn_id": "t", "collaboration_mode_kind": "default"}),
    );
    let ended = |error: Value| {
        let end = event(json!({"type": "task_complete", "turn_id": "t", "error": error}));
        let turns = tracked(Agent::Codex, &[start.clone(), end]);
        assert_eq!(turns.ended(), Some(TurnEnded::Completed));
        turns
            .refusal()
            .map(|refusal| (refusal.kind, refusal.line.clone()))
    };
    let error = |info: &str, message: &str| json!({"message": message, "codex_error_info": info});
    assert_eq!(
        ended(error(
            "usage_limit_exceeded",
            "You’ve hit your usage limit."
        )),
        Some((
            RefusalKind::Limit,
            "You’ve hit your usage limit.".to_owned()
        ))
    );
    assert_eq!(
        ended(error("model_not_found", "No such model")),
        Some((RefusalKind::Error, "No such model".to_owned()))
    );
    assert_eq!(ended(Value::Null), None);
}

/// Claude Code 2.1.358 keeps what a person typed while it worked in an
/// attachment and nowhere else: it is their request and answers what was
/// asked, in the turn it was typed into. A task's end handed over the same
/// way is no one's words.
#[test]
fn words_typed_into_a_running_claude_turn_are_the_persons_and_start_no_turn() {
    let mut session = Session::question(Agent::Claude);
    let asked = session.read();
    session.resume(&asked);
    let queued = |origin: &str, prompt: Value| {
        json!({"type": "attachment", "sessionId": "question-session", "isSidechain": false,
            "timestamp": "2026-10-07T01:00:05Z", "attachment": {"type": "queued_command",
            "commandMode": "prompt", "prompt": prompt, "origin": {"kind": origin}}})
    };
    session.append(&queued("task-notification", json!("the build ended")));
    let told = session.read();
    assert_eq!(told.events, []);
    assert!(fact(&told).is_some(), "no person answered");
    // A letter's bell, which Hide types into the running turn.
    session.append(&queued("human", json!("🦉 리뷰어 보고: 통과했어요")));
    let rung = session.read();
    assert_eq!(rung.events, [], "no request of anyone's");
    assert!(fact(&rung).is_some(), "no person answered");
    session.append(&queued(
        "human",
        json!([{"type": "text", "text": "A로 해줘"}, {"type": "image", "source": {}}]),
    ));
    let typed = session.read();
    let words: Vec<_> = typed
        .events
        .iter()
        .map(|event| (event.kind, event.text.as_str(), event.images))
        .collect();
    assert_eq!(words, [(LabelEventKind::Human, "A로 해줘", 1)]);
    assert_eq!(fact(&typed), None, "the question is answered");
    let ended = typed.turns.unwrap().ended();
    assert_eq!(ended, None, "the turn they were typed into still runs");
}

/// A reader that starts over (Hide started again) reads the last turn anew
/// from its message, in as many reads as it is long, with the tracker the
/// last one left: the turn ended as it did, it is one turn, and what its work
/// wakes the agent for is the agent's own.
#[test]
fn a_long_turn_read_again_from_its_message_ends_as_it_did() {
    let stopped = Session::question(Agent::Claude).human("[Request interrupted by user]");
    for (end, expected) in [
        (end_record(Agent::Claude), TurnEnded::Completed),
        (stopped, TurnEnded::Interrupted),
    ] {
        let mut session = Session::question(Agent::Claude);
        session.append(&session.human("계속해줘"));
        for second in 10..18 {
            session.append(&says(Agent::Claude, &"x".repeat(200 * 1024), second));
        }
        session.append(&end);
        let mut read = session.read();
        let mut anchor = read.anchor.clone();
        while read.has_more {
            session.resume(&read);
            read = session.read();
            anchor = read.anchor.clone().or(anchor);
        }
        assert_eq!(read.turns.as_ref().unwrap().ended(), Some(expected));

        session.resume(&read);
        session.request.checkpoint = anchor;
        let (mut reads, mut lines) = (0, 0);
        let again = loop {
            let again = session.read();
            reads += 1;
            lines += again
                .events
                .iter()
                .filter(|event| event.begins_own_turn())
                .count();
            session.resume(&again);
            if !again.has_more {
                break again;
            }
        };
        assert!(reads > 1, "one read held it all");
        assert_eq!(lines, 0, "{expected:?}: one turn");
        let ended = again.turns.as_ref().unwrap().ended();
        assert_eq!(ended, Some(expected), "read again");

        session.append(&says(Agent::Claude, "빌드가 끝났습니다. 배포할까요?", 30));
        let woken = session.read();
        let own = woken.events.iter().any(|event| event.begins_own_turn());
        assert!(own, "{expected:?}: its work woke the agent");
    }
}
