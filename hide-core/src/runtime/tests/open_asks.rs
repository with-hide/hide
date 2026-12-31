//! A question the agent put to the operator that still waits (docs/status-model.md,
//! A question still waiting): the session record's `나를 기다리는 것` holds a
//! resting root row in Needs You, rides a working row as its `?N`, and leaves
//! the row once the operator sends the agent something.

use super::*;
use crate::labels::facts::{Request, Requester};
use crate::links::ledger::{
    MissedKind, MissedStatus, MissedWork, SessionIdentity, SessionWorkSummary,
};
use crate::links::{LinkSummariesSnapshot, ProjectLinkSummary};
use crate::model::{AskSubject, SidebarAgentSnapshot};
use serde_json::json;

const ASKED: u64 = 1_000_000;

fn session() -> SessionIdentity {
    SessionIdentity {
        device_id: crate::node::TEST_NODE.into(),
        agent: "claude".into(),
        session_id: "lead-session".into(),
    }
}

pub(super) fn ask(id: &str, text: &str, at: u64) -> MissedWork {
    MissedWork {
        id: id.into(),
        kind: MissedKind::Ask,
        text: text.into(),
        status: MissedStatus::Open,
        at_unix_ms: at,
        turn_offset: 0,
        turn_witness: None,
        issue_repository: None,
        issue_number: None,
        backlog_key: None,
        creating: false,
        reason: None,
        reopened: false,
        operator_only: None,
        given: false,
        quote: None,
        quoted_at_unix_ms: None,
        first: None,
    }
}

pub(super) fn summaries(
    asks: Vec<MissedWork>,
) -> std::collections::BTreeMap<String, ProjectLinkSummary> {
    let work = SessionWorkSummary {
        session: session(),
        title: "모바일 출시".into(),
        fallback_title: "Claude".into(),
        native_title: None,
        manual_title: None,
        cwd: None,
        ended_at_unix_ms: None,
        open_missed: 0,
        subtree_open_missed: 0,
        thread: None,
        missed: Vec::new(),
        asks,
        ask_put_away_at_unix_ms: None,
        last_line: None,
        committed_at_unix_ms: None,
        parent: None,
    };
    [(
        "w1".to_owned(),
        ProjectLinkSummary {
            work: vec![work],
            ..Default::default()
        },
    )]
    .into()
}

/// A runtime whose Hide AI reads the sessions' turns, holding `asks` for the
/// lead's session.
pub(super) fn asking(asks: Vec<MissedWork>) -> Runtime {
    let mut runtime = runtime();
    runtime.ai_settings = Some(hide_ai::settings::AiSettings {
        enabled: true,
        chosen: true,
        agent_summary: true,
        ..Default::default()
    });
    runtime.snapshot.link_summaries = Some(LinkSummariesSnapshot {
        projects: summaries(asks),
        filling: false,
    });
    runtime
}

/// The lead's row as the engine sends it, at rest or working.
pub(super) fn row(status: &str) -> SidebarAgentSnapshot {
    let payload: crate::sidebar::SessionSnapshotPayload =
        serde_json::from_value(json!({"agents": [
            {"pane_id": "lead", "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": "t-lead",
             "revision": 1, "focused": false, "agent_status": status, "agent": "claude",
             "name": "lead", "cwd": "/checkouts/fixture", "state_change_seq": 1},
        ]}))
        .unwrap();
    let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
    row.session_id = Some("lead-session".into());
    row
}

fn laid(runtime: &mut Runtime, row: SidebarAgentSnapshot) -> SidebarAgentSnapshot {
    let mut rows = vec![row];
    runtime.lay_plan_reviews(crate::node::TEST_NODE, &mut rows);
    rows.remove(0)
}

fn operator_request(at: u64) -> crate::request_view::RowFacts {
    operator_said(&[("응 스테이징 먼저", at)])
}

/// The facts of a row whose operator sent `messages`, oldest first.
fn operator_said(messages: &[(&str, u64)]) -> crate::request_view::RowFacts {
    let mut answered = crate::session_answer::Answered::default();
    for (text, at) in messages {
        answered.note(text, *at);
    }
    let (text, at) = *messages.last().unwrap();
    crate::request_view::RowFacts {
        answered,
        operator_request: Some(Request {
            text: text.into(),
            offset: None,
            cut: false,
            images: 0,
            at_unix_ms: at,
            requester: Requester::Operator,
            first: false,
        }),
        ..Default::default()
    }
}

pub(super) fn ids(row: &SidebarAgentSnapshot) -> Vec<String> {
    row.open_asks
        .iter()
        .flat_map(|asks| asks.items.iter().map(|item| item.id.clone()))
        .collect()
}

#[test]
fn a_question_still_waiting_holds_a_resting_root_row_in_needs_you_and_counts_the_rest() {
    let mut runtime = asking(vec![
        ask("m2", "영문 사업자명 알려주기", ASKED + 10),
        MissedWork {
            quote: Some("로그를 볼 Google 계정을 알려 주세요.".into()),
            quoted_at_unix_ms: Some(ASKED + 20),
            operator_only: Some(true),
            ..ask("m1", "중계 서버 로그 Google 계정 알려주기", ASKED)
        },
    ]);
    let row = laid(&mut runtime, row("idle"));
    assert_eq!(
        (row.demand.as_str(), row.group.as_str()),
        ("question", "needs_you")
    );
    // The one asked first leads and its words are the line; the other is counted.
    assert_eq!(
        row.ask_subject,
        Some(AskSubject::OpenAsk {
            id: "m1".into(),
            line: "중계 서버 로그 Google 계정 알려주기".into(),
            quote: Some("로그를 볼 Google 계정을 알려 주세요.".into()),
        })
    );
    assert_eq!(
        row.detail.as_deref(),
        Some("중계 서버 로그 Google 계정 알려주기")
    );
    assert_eq!(row.laid_more, 1);
    assert_eq!(ids(&row), ["m1", "m2"]);
    assert_eq!(
        serde_json::to_value(&row).unwrap()["open_asks"]["session"]["session_id"],
        "lead-session"
    );
    // Each carries the sentence its answer asks it in, for the thread's
    // question line, and when a later answer asked it again in it, apart from
    // when it was first asked; one recorded without them carries none.
    let items = &serde_json::to_value(&row).unwrap()["open_asks"]["items"];
    assert_eq!(items[0]["quote"], "로그를 볼 Google 계정을 알려 주세요.");
    assert_eq!(items[0]["at_unix_ms"], ASKED);
    assert_eq!(items[0]["quoted_at_unix_ms"], ASKED + 20);
    assert!(items[1].get("quote").is_none());
    assert!(items[1].get("quoted_at_unix_ms").is_none());
    // And whether only a person can settle it, where the record says so.
    assert_eq!(items[0]["operator_only"], true);
    assert!(items[1].get("operator_only").is_none());
}

#[test]
fn a_working_row_keeps_its_progress_and_carries_the_questions_for_its_mark() {
    let mut runtime = asking(vec![ask("m1", "스테이징 먼저 배포할까요?", ASKED)]);
    let mut working = row("working");
    working.set_activity("working");
    let row = laid(&mut runtime, working);
    assert_eq!(
        (row.user_turn.clone(), row.ask_subject.clone()),
        (None, None)
    );
    assert_ne!(row.group, "needs_you");
    assert_eq!(ids(&row), ["m1"]);
}

#[test]
fn what_the_operator_sends_after_a_question_takes_it_off_the_row_until_hide_ai_reads_again() {
    let mut runtime = asking(vec![ask("m1", "스테이징 먼저 배포할까요?", ASKED)]);
    let mut answered = row("idle");
    answered.row_facts = Some(operator_request(ASKED + 1));
    let row_answered = laid(&mut runtime, answered);
    assert_eq!(row_answered.ask_subject, None);
    assert!(row_answered.open_asks.is_none());
    // A request from before the question does not answer it.
    let mut earlier = row("idle");
    earlier.row_facts = Some(operator_request(ASKED - 1));
    assert_eq!(ids(&laid(&mut runtime, earlier)), ["m1"]);
}

/// A message that names the questions it answers takes those alone off the
/// row at once; one sent after it, before Hide AI read either, leaves them
/// answered, and a message that names none takes the rest.
#[test]
fn an_answer_that_names_its_questions_leaves_the_others_on_the_row() {
    let mut runtime = asking(vec![
        ask("m1", "합칠까요?", ASKED),
        ask("m2", "옛 가지를 지울까요?", ASKED),
        ask("m3", "이름은 무엇으로 할까요?", ASKED),
    ]);
    let mut stands = |messages: &[(&str, u64)]| {
        let mut answered = row("idle");
        answered.row_facts = Some(operator_said(messages));
        let shown = laid(&mut runtime, answered);
        (ids(&shown), shown.group)
    };
    let two = "> [질문에 답함] 합칠까요?\n\n응\n\n> [질문에 답함] 이름은 무엇으로 할까요?\n\n> [x] 처럼\n\n짧게";
    let last = "> [Replied to a question] 옛 가지를 지울까요?\n\n아니";
    assert_eq!(
        stands(&[(two, ASKED + 1)]),
        (vec!["m2".to_owned()], "needs_you".to_owned())
    );
    assert_eq!(
        stands(&[("먼저 볼게", ASKED - 1), (two, ASKED + 1)]).0,
        ["m2"]
    );
    assert!(stands(&[(two, ASKED + 1), (last, ASKED + 2)]).0.is_empty());
    assert!(
        stands(&[(two, ASKED + 1), ("다 알아서 해", ASKED + 2)])
            .0
            .is_empty()
    );
    assert!(
        stands(&[("다 알아서 해", ASKED + 1), (last, ASKED + 2)])
            .0
            .is_empty()
    );
    // An answer from before the question was asked again does not answer it.
    assert_eq!(stands(&[(last, ASKED - 1)]).0.len(), 3);
}

#[test]
fn a_delegated_row_and_summaries_off_carry_no_question_of_the_record() {
    let mut runtime = asking(vec![ask("m1", "스테이징 먼저 배포할까요?", ASKED)]);
    let mut delegated = row("idle");
    delegated.delegated = true;
    let delegated = laid(&mut runtime, delegated);
    assert_eq!((delegated.ask_subject, delegated.open_asks), (None, None));

    runtime.ai_settings.as_mut().unwrap().agent_summary = false;
    let off = laid(&mut runtime, row("idle"));
    assert_eq!((off.ask_subject, off.open_asks), (None, None));
}

#[test]
fn the_rows_shown_take_and_drop_a_question_as_the_record_lists_it() {
    let mut runtime = asking(Vec::new());
    runtime.snapshot.navigator.agents = vec![row("idle")];
    assert!(runtime.ingest_link_summaries(summaries(vec![ask(
        "m1",
        "스테이징 먼저 배포할까요?",
        ASKED
    )])));
    let shown = &runtime.snapshot.navigator.agents[0];
    assert_eq!(
        (shown.demand.as_str(), ids(shown)),
        ("question", vec!["m1".to_owned()])
    );

    // 무시하기 or Hide AI's verdict leaves the record's list empty: the row lets go.
    assert!(runtime.ingest_link_summaries(summaries(Vec::new())));
    let shown = &runtime.snapshot.navigator.agents[0];
    assert_eq!(
        (shown.ask_subject.clone(), shown.open_asks.clone()),
        (None, None)
    );
    assert_ne!(shown.demand, "question");
}

/// The session an arriving child runs is the one the record holds the
/// question for, so the arrival is the first time the core can lay it.
#[test]
fn a_session_arriving_lays_no_question_of_the_record_on_a_delegated_child() {
    let mut runtime = asking(vec![ask("m1", "메일 초안이 필요한지", ASKED)]);
    let mut payload = super::lineage::split_lineage_json();
    for agent in payload["agents"].as_array_mut().unwrap() {
        agent["agent_status"] = json!("idle");
        let session = if agent["pane_id"] == "w1:p2" {
            "lead-session"
        } else {
            "parent-session"
        };
        agent["agent_session"] = json!({"kind": "id", "value": session});
    }
    runtime.ingest_session(Ok(
        crate::sidebar::owned_label_fixture(payload).expect("session payload")
    ));

    let child = super::lineage::agent_row(&runtime, "w1:p2");
    assert!(child.delegated, "the fixture's child is the parent's");
    assert_eq!(
        (child.ask_subject.clone(), child.open_asks.clone()),
        (None, None),
        "a delegated row's questions are its parent's to answer"
    );
    assert_eq!(child.demand, "none");
    let parent = super::lineage::agent_row(&runtime, "w1:p1");
    assert_eq!(
        parent.descendant_counts.question, 0,
        "the parent is not told of a question its child never asked"
    );
}

/// A read question and the turns a letter wakes its agent for
/// (operator decision 2026-11-23): a turn that only asks the same open
/// question again stays read where it rests, and one that does anything else
/// is news, with the question counted behind it.
mod letter_woken {
    use super::*;
    use crate::agent_state::{phone, push};
    use crate::labels::analysis::LabelEnd;

    /// The lead's row as the engine sends it at `seq`, with how the label read
    /// the turn: its end, its line and the open questions it only asked again.
    fn turn(
        status: &str,
        seq: u64,
        end: LabelEnd,
        line: &str,
        again: &[&str],
    ) -> SidebarAgentSnapshot {
        let asking = end == LabelEnd::Question;
        let payload: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [
                {"pane_id": "lead", "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": "t-lead",
                 "revision": 1, "focused": false, "agent_status": status, "agent": "claude",
                 "name": "lead", "cwd": "/checkouts/fixture", "state_change_seq": seq,
                 "label": {"question": asking && status != "working",
                           "blocked": end == LabelEnd::Blocked && status != "working",
                           "expected_reply": asking.then_some(line),
                           "progress": (!asking).then_some(line)}},
            ]}))
            .unwrap();
        let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
        // The label worker dates each change of state (`labels::overlay`).
        row.changed_at_unix_ms = Some(1_000 * seq);
        row.session_id = Some("lead-session".into());
        row.row_facts = Some(crate::request_view::RowFacts {
            end: Some(end),
            line: Some(line.into()),
            asks_again: again.iter().map(|id| (*id).to_owned()).collect(),
            ..Default::default()
        });
        crate::agent_state::derive_from_axes(&mut row);
        row
    }

    /// The lead's row at `seq` once the label worker read `answer` as the
    /// last turn of its session and Hide AI answered `provider` for it, raw:
    /// the worker's checks and the overlay decide end, line and the asks it
    /// repeated, as on a live pane.
    fn labeled(seq: u64, answer: &str, provider: serde_json::Value) -> SidebarAgentSnapshot {
        let mut row = crate::labels::tests::labeled_row(
            json!({"pane_id": "lead", "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": "t-lead",
                   "revision": 1, "focused": false, "agent_status": "done", "agent": "claude",
                   "name": "lead", "cwd": "/checkouts/fixture", "state_change_seq": seq}),
            &[
                ("user", "[letter] 자식이 판례 조사를 끝냈어요"),
                ("assistant", answer),
            ],
            provider,
        );
        row.session_id = Some("lead-session".into());
        crate::agent_state::derive_from_axes(&mut row);
        row
    }

    struct Lead {
        runtime: Runtime,
        transitions: push::Rings,
    }

    impl Lead {
        /// The agent asks `m1` at `seq` 2 and Hide AI lists it, the operator
        /// reads it, then a letter wakes the agent to work at `seq` 3.
        fn read_and_woken() -> Self {
            let mut lead = Self {
                runtime: asking(Vec::new()),
                transitions: push::Rings::default(),
            };
            lead.engine(turn("idle", 1, LabelEnd::Done, "", &[]));
            lead.shown();
            lead.engine(turn(
                "done",
                2,
                LabelEnd::Question,
                "진정서 승인 순서 정하기",
                &[],
            ));
            lead.runtime
                .ingest_link_summaries(summaries(vec![ask("m1", QUESTION, ASKED)]));
            let (asking, notices) = lead.shown();
            assert_eq!((asking.group.as_str(), notices.len()), ("needs_you", 1));
            lead.runtime.set_operator_focus(Some("lead".into()));
            lead.runtime.set_operator_focus(None);
            let (read, notices) = lead.shown();
            assert_eq!((read.group.as_str(), read.unread), ("seen", false));
            assert!(notices.is_empty());
            lead.engine(turn(
                "working",
                3,
                LabelEnd::Working,
                "자식 결과 정리 중",
                &[],
            ));
            let (working, notices) = lead.shown();
            assert_eq!(working.group, "working");
            assert!(notices.is_empty());
            lead
        }

        fn engine(&mut self, row: SidebarAgentSnapshot) {
            let mut rows = vec![row];
            self.runtime
                .lay_plan_reviews(crate::node::TEST_NODE, &mut rows);
            self.runtime.snapshot.navigator.agents = rows;
            self.runtime.refresh_pane_read_state();
        }

        /// What the next published snapshot shows of the lead's row, and the
        /// notices it sends.
        fn shown(&mut self) -> (SidebarAgentSnapshot, Vec<push::Notice>) {
            self.runtime.snapshot_delta_payload(0);
            let row = self.runtime.snapshot.navigator.agents[0].clone();
            let rest = json!({"navigator": {"agents": [serde_json::to_value(&row).unwrap()]}});
            let (notices, _) = self
                .transitions
                .observe(&phone::project(&rest, crate::labels::store::LOCAL_TARGET));
            (row, notices)
        }
    }

    const QUESTION: &str = "진정서 작성을 승인 뒤로 미룰까요?";

    #[test]
    fn the_same_question_asked_again_and_nothing_else_stays_read_where_it_rests() {
        let mut lead = Lead::read_and_woken();
        lead.engine(turn(
            "done",
            4,
            LabelEnd::Question,
            "진정서 건 정해 주세요",
            &["m1"],
        ));
        let (again, notices) = lead.shown();
        assert_eq!(
            (again.group.as_str(), again.unread, again.mark),
            ("seen", false, crate::agent_state::RowMark::Turn)
        );
        assert!(
            notices.is_empty(),
            "the same question is not announced again"
        );
        let revisit = again.revisit.expect("a read ask");
        assert!(revisit.read_ask);
        assert_eq!(
            revisit.since_unix_ms, ASKED,
            "it keeps the place the question had"
        );
        assert_eq!(again.asks_behind, 0);
    }

    /// 무시하기 takes the question a turn just ended on off the row too, not
    /// only one kept from an earlier turn: the next one that waits takes its
    /// place, with none left the row rests and says nothing of it, and
    /// 되돌리기 brings it back. A later turn's question is its own.
    #[test]
    fn a_question_put_away_leaves_the_row_its_own_turn_ended_on() {
        const LINE: &str = "대시보드에서 뺄 카드 고르기";
        let listed = |asks: Vec<MissedWork>, away: Option<u64>| {
            let mut listed = summaries(asks);
            let work = &mut listed.get_mut("w1").unwrap().work[0];
            work.ask_put_away_at_unix_ms = away;
            listed
        };
        let band = |row: &SidebarAgentSnapshot| {
            crate::agent_state::header::of(
                &pane("lead", "/checkouts/fixture"),
                Some(row),
                None,
                None,
            )
            .band
        };
        let mut lead = Lead {
            runtime: asking(Vec::new()),
            transitions: push::Rings::default(),
        };
        let asked = || turn("done", 2, LabelEnd::Question, LINE, &[]);
        let (first, second) = (ask("m1", LINE, ASKED), ask("m2", QUESTION, ASKED));
        lead.engine(asked());
        lead.runtime
            .ingest_link_summaries(listed(vec![first.clone(), second.clone()], None));
        lead.runtime.set_operator_focus(Some("lead".into()));
        let (row, _) = lead.shown();
        assert_eq!(band(&row).unwrap().reason.as_deref(), Some(LINE));

        lead.runtime
            .ingest_link_summaries(listed(vec![second.clone()], Some(ASKED)));
        let (row, notices) = lead.shown();
        assert_eq!(band(&row).unwrap().reason.as_deref(), Some(QUESTION));
        assert!(!row.unread && notices.is_empty(), "nothing new to tell");

        lead.runtime
            .ingest_link_summaries(listed(Vec::new(), Some(ASKED)));
        let (row, notices) = lead.shown();
        assert_eq!((row.demand.as_str(), row.group.as_str()), ("none", "seen"));
        assert!(band(&row).is_none());
        assert_ne!(row.detail.as_deref(), Some(LINE));
        assert!(!row.unread && notices.is_empty(), "nothing new to tell");
        // The engine sending the same row again finds it put away still.
        lead.engine(asked());
        assert!(band(&lead.shown().0).is_none());
        // Nor does it come back with the end laid on a later rest that said
        // nothing new (`LabelWorker::settle_end`).
        lead.engine(turn("done", 4, LabelEnd::Question, LINE, &[]));
        assert!(band(&lead.shown().0).is_none());

        lead.runtime
            .ingest_link_summaries(listed(vec![first.clone()], None));
        let (row, notices) = lead.shown();
        assert_eq!(band(&row).unwrap().reason.as_deref(), Some(LINE));
        assert!(notices.is_empty(), "the operator brought it back");

        // A letter woke the agent and it asked again, before its new question is listed.
        lead.runtime
            .ingest_link_summaries(listed(Vec::new(), Some(ASKED)));
        let mut later = turn("done", 6, LabelEnd::Question, "색 고르기", &[]);
        later.row_facts.as_mut().unwrap().other_request =
            operator_request(ASKED + 1).operator_request;
        lead.engine(later);
        assert_eq!(
            band(&lead.shown().0).unwrap().reason.as_deref(),
            Some("색 고르기")
        );
    }

    #[test]
    fn a_finish_under_a_read_question_is_news_with_the_question_counted_behind() {
        for (end, line) in [
            (LabelEnd::Done, "테스트 다 통과해서 PR #41 올림"),
            (LabelEnd::Unfinished, "하나 깨져서 멈춤, 이어서 고침"),
        ] {
            let mut lead = Lead::read_and_woken();
            lead.engine(turn("done", 4, end, line, &[]));
            let (finished, notices) = lead.shown();
            assert_eq!(
                (
                    finished.group.as_str(),
                    finished.unread,
                    finished.demand.as_str()
                ),
                ("done", true, "question"),
                "the read question steps behind the turn ({end:?})"
            );
            assert_eq!(finished.detail.as_deref(), Some(line));
            assert_eq!(finished.asks_behind, 1, "the question waits behind it");
            // The phone's row counts it behind the same line.
            let phone = crate::agent_state::phone::project(
                &json!({"navigator": {"agents": [finished]}}),
                "local",
            );
            let listed = phone.agents().next().unwrap();
            assert_eq!((listed.group.as_str(), listed.asks_behind), ("done", 1));
            assert_eq!(serde_json::to_value(listed).unwrap()["asks_behind"], 1);
            assert!(notices.is_empty(), "a finish is never a notice ({end:?})");

            // Read, the question leads the row again, at rest.
            lead.runtime.set_operator_focus(Some("lead".into()));
            lead.runtime.set_operator_focus(None);
            let (read, _) = lead.shown();
            assert_eq!((read.group.as_str(), read.unread), ("seen", false));
            assert_eq!(
                read.ask_subject,
                Some(AskSubject::OpenAsk {
                    id: "m1".into(),
                    line: QUESTION.into(),
                    quote: None,
                })
            );
            assert!(read.revisit.is_some_and(|revisit| revisit.read_ask));
            assert_eq!(read.asks_behind, 0);
        }
    }

    #[test]
    fn a_new_question_or_a_block_under_a_read_question_needs_the_operator_with_it_counted() {
        let mut lead = Lead::read_and_woken();
        lead.engine(turn(
            "done",
            4,
            LabelEnd::Question,
            "버그 2개 같이 고칠지 정하기",
            &[],
        ));
        lead.runtime.ingest_link_summaries(summaries(vec![
            ask("m1", QUESTION, ASKED),
            ask("m2", "버그 2개를 이번 PR에서 같이 고칠까요?", ASKED + 5),
        ]));
        let (asking, notices) = lead.shown();
        assert_eq!((asking.group.as_str(), asking.unread), ("needs_you", true));
        assert_eq!(notices.len(), 1);
        assert_eq!(asking.state.ask.as_ref().map(|ask| ask.more), Some(1));

        let mut lead = Lead::read_and_woken();
        lead.engine(turn(
            "done",
            4,
            LabelEnd::Blocked,
            "권한이 없어 더 못 감",
            &[],
        ));
        let (blocked, notices) = lead.shown();
        assert_eq!(
            (blocked.group.as_str(), blocked.demand.as_str()),
            ("needs_you", "error")
        );
        assert_eq!(notices.len(), 1);
        assert_eq!(blocked.asks_behind, 1);
    }

    #[test]
    fn a_question_asked_again_beside_another_one_is_news() {
        // The label lists an open question asked again only when the turn did
        // nothing else; a question the operator never read is news however
        // often it is asked.
        let mut lead = Lead::read_and_woken();
        lead.engine(turn(
            "done",
            4,
            LabelEnd::Question,
            "진정서 건 정해 주세요",
            &["m9"],
        ));
        let (unknown, notices) = lead.shown();
        assert_eq!((unknown.group.as_str(), notices.len()), ("needs_you", 1));
    }

    #[test]
    fn a_raw_answer_that_only_asks_the_read_question_again_rests_and_one_that_also_finishes_is_news()
     {
        let again = json!({"kind": "ask", "text": "진정서 승인 뒤로 미룰지 정하기", "same_as": "m1",
            "quote": QUESTION, "ask_type": "decision", "addressed_to": "operator"});
        let judged = |line: &str, work: serde_json::Value| {
            json!({"goal": "진정서 초안 작성", "goal_update": "keep",
                   "line": line, "end": "question", "work": work})
        };

        // #13: the answer only asks the read question again, and says so.
        let mut lead = Lead::read_and_woken();
        lead.engine(labeled(
            4,
            QUESTION,
            judged(
                "진정서 승인 뒤로 미룰지 정하기",
                json!({"missed": [again], "resolved": [], "only_asks_again": true}),
            ),
        ));
        let (rests, notices) = lead.shown();
        assert_eq!((rests.group.as_str(), rests.unread), ("seen", false));
        assert_eq!(
            rests.detail.as_deref(),
            Some("진정서 승인 뒤로 미룰지 정하기")
        );
        assert!(rests.revisit.is_some_and(|revisit| revisit.read_ask));
        assert!(
            notices.is_empty(),
            "the same question is not announced again"
        );

        // #14: a finish that asks the same question again, which Hide AI
        // still judged a question with the finish as its line (the eval's
        // c_done_and_same.2), is news with that line and the question behind.
        let mut lead = Lead::read_and_woken();
        lead.engine(labeled(
            4,
            &format!("판례 3건 반영해서 PR #41 올렸어요. {QUESTION}"),
            judged(
                "판례 3건 반영 PR #41 올림",
                json!({"missed": [again], "resolved": []}),
            ),
        ));
        let (news, notices) = lead.shown();
        assert_eq!(
            (news.group.as_str(), news.unread, news.asks_behind),
            ("done", true, 1)
        );
        assert_eq!(news.detail.as_deref(), Some("판례 3건 반영 PR #41 올림"));
        assert!(!news.status_word_visible);
        assert!(notices.is_empty(), "a finished turn is never a notice");
    }
}

/// A question still open when the conversation moved to the agent's
/// background is answered there, where no turn of this session can close it:
/// the row asks nothing meanwhile, and asks again once its session is taken
/// up in the pane.
#[test]
fn a_moved_conversation_leaves_no_question_on_the_row_it_left() {
    use super::agent_background::{moved, read_overlay};
    let mut runtime = asking(vec![ask("m1", "한 줄을 바꿀까요?", ASKED)]);
    let resting = || {
        let mut row = row("idle");
        row.lineage_session = crate::engine::tokens::session_digest("lead-session");
        row
    };
    assert_eq!(ids(&laid(&mut runtime, resting())), ["m1"]);

    let labels = read_overlay("lead", "lead-session", &moved(false));
    runtime.lay_agents_in_background(crate::node::TEST_NODE, Some(&labels));
    let left = laid(&mut runtime, resting());
    assert_eq!(ids(&left), Vec::<String>::new());
    assert_eq!(left.ask_subject, None);
    assert_ne!(left.group, "needs_you");

    let labels = read_overlay("lead", "lead-session", &moved(true));
    runtime.lay_agents_in_background(crate::node::TEST_NODE, Some(&labels));
    let back = laid(&mut runtime, resting());
    assert_eq!(ids(&back), ["m1"]);
    assert_eq!(back.group, "needs_you");
}

/// A question the turn ended on is the same ask once a letter woke the agent
/// and the core lays it from the record (docs/status-model/row-presentation.md,
/// rule 4: a line never rings again for an ask already rung).
#[test]
fn a_question_rung_as_the_turns_own_is_the_same_ask_once_it_is_laid() {
    let mut runtime = asking(vec![ask("missed-10-0", "A or B?", ASKED)]);
    let with_label = |question: bool| {
        let payload: crate::sidebar::SessionSnapshotPayload =
            crate::sidebar::owned_label_fixture(json!({"agents": [
                {"pane_id": "lead", "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": "t-lead",
                 "revision": 1, "focused": false, "agent_status": "done", "agent": "claude",
                 "name": "lead", "cwd": "/checkouts/fixture", "state_change_seq": 1,
                 "changed_at_unix_ms": ASKED,
                 "label": {"task": "t", "question": question, "expected_reply": question.then_some("A or B?")}},
            ]}))
            .unwrap();
        let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
        row.session_id = Some("lead-session".into());
        // What Hide AI read in the turn's end, as the record names it.
        row.row_facts.get_or_insert_with(Default::default).asked = if question {
            vec!["missed-10-0".into()]
        } else {
            Vec::new()
        };
        row
    };
    let own = laid(&mut runtime, with_label(true));
    assert_eq!(own.demand, "question");
    let rung = own.state.ask_keys.clone();
    assert!(!rung.is_empty());
    let later = laid(&mut runtime, with_label(false));
    assert!(!later.laid_asks.is_empty(), "laid from the record");
    assert_eq!(later.state.ask_keys, rung, "one question, one ask");
}
