//! OpenCode's sessions, read from rows a real OpenCode wrote
//! (`tests/fixtures/adapters/opencode-2.6.7/README.md`). Each expected value is
//! what those rows say, read by eye, never the reader's output.

use std::path::{Path, PathBuf};

use hide_agent_adapter::{AccountKey, AccountPath, SessionFormat};
use hide_session::label_transcript::{
    LabelEventKind, LabelTranscript, LabelTranscriptRequest, read,
};
use hide_session::session_account::{self, SessionAccountRequest};
use hide_session::session_activity::{self, SessionActivity, SessionActivityRequest};
use hide_session::thread::{ThreadPage, read_thread, read_thread_from};
use hide_session::turns::{TurnEnded, Waiting};
use hide_session::usage;
use hide_session::{Accounts, Agent, ReadRefusal, SessionReadScope};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

/// The fixtures' checkout, replaced by a real folder when a sample is laid out.
const CHECKOUT: &str = "/work/app";
/// The session the scenes were played in, its last command refused.
const PLAYED: &str = "ses_d457da0fbffek7pxa5UADG54QC";
/// The subagent it started.
const CHILD: &str = "ses_d457cbac4ffehLcmKji2D9rC5u";
/// The conversation forked from it, compacted once in vain and once for good.
const FORKED: &str = "ses_d457bef49ffeA0k4QaX9MWbfkH";
/// The conversation whose question is still open (`asking.sql`).
const ASKING: &str = "ses_d4578a6f1ffep5LanZrQFv10Ip";
/// A pull request, a command left running and an undone message (`turns.sql`).
const TURNS: &str = "ses_d45306023ffexZUx6A9KLb0bfm";
/// OpenCode 1.19.6's conversation and its fork, moved by 2.6.7 (`moved.sql`).
const MOVED: &str = "ses_d457da370ffejrYTN83Erf2GWO";
const MOVED_FORK: &str = "ses_d457c00f9ffehMZtKL0shF2uGq";
/// OpenCode 2.1.0's, which has no table of parts.
const OLDEST: &str = "ses_d45305eeeffeffqXhkHYPEctEM";

/// Lays `sql` out as the database OpenCode keeps in `home`, written and at
/// rest, for the checkout `cwd`.
pub(crate) fn store(home: &Path, cwd: &Path, sql: &Path) -> PathBuf {
    let database = SessionFormat::OpenCode
        .adapter()
        .place_in(home, AccountPath::Sessions);
    std::fs::create_dir_all(database.parent().unwrap()).unwrap();
    let text = std::fs::read_to_string(sql).unwrap();
    let writer = Connection::open(&database).unwrap();
    writer.pragma_update(None, "journal_mode", "WAL").unwrap();
    writer
        .execute_batch(&text.replace(CHECKOUT, &hide_platform::path::to_wire(cwd).unwrap()))
        .unwrap();
    database
}

/// The one session a sample's database keeps.
pub(crate) fn only_session(database: &Path) -> String {
    Connection::open(database)
        .unwrap()
        .query_row("SELECT id FROM session_v2", [], |row| row.get(0))
        .unwrap()
}

struct Laid {
    _home: tempfile::TempDir,
    home: PathBuf,
    cwd: PathBuf,
    database: PathBuf,
}

impl Laid {
    fn new(sql: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(home.path()).unwrap();
        let cwd = root.join("app");
        std::fs::create_dir(&cwd).unwrap();
        let sql = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/adapters")
            .join(sql);
        let database = store(&root, &cwd, &sql);
        Self {
            _home: home,
            home: root,
            cwd,
            database,
        }
    }

    fn accounts(&self) -> Accounts {
        Accounts::new(&self.home)
    }

    /// OpenCode's own server, which keeps the database's WAL while it runs.
    fn server(&self) -> Connection {
        let connection = Connection::open(&self.database).unwrap();
        connection
            .pragma_update(None, "journal_mode", "WAL")
            .unwrap();
        connection
    }

    fn request(&self, id: &str) -> LabelTranscriptRequest {
        LabelTranscriptRequest {
            account: Default::default(),
            agent: Agent::OpenCode,
            reference_kind: "id".to_owned(),
            reference_value: id.to_owned(),
            cwd: Some(self.cwd.to_str().unwrap().to_owned()),
            checkpoint: None,
            subagents: Default::default(),
            turns: None,
            tools: None,
        }
    }

    fn label(&self, id: &str) -> Result<LabelTranscript, ReadRefusal> {
        read(&self.accounts(), &self.request(id))
    }

    /// The read that goes on from `answer`, as the label worker makes it.
    fn label_on(&self, id: &str, answer: &LabelTranscript) -> Result<LabelTranscript, ReadRefusal> {
        let saved = serde_json::to_string(&answer.checkpoint).unwrap();
        read(
            &self.accounts(),
            &LabelTranscriptRequest {
                checkpoint: Some(serde_json::from_str(&saved).unwrap()),
                turns: answer.turns.clone(),
                tools: answer.tools.clone(),
                ..self.request(id)
            },
        )
    }

    fn scope(&self, id: &str) -> SessionReadScope {
        SessionReadScope {
            id: id.to_owned(),
            cwd: self.cwd.to_str().unwrap().to_owned(),
        }
    }

    fn page(&self, id: &str) -> Result<ThreadPage, ReadRefusal> {
        read_thread(
            &self.accounts(),
            Agent::OpenCode,
            Some(&self.database.join(id)),
            &self.scope(id),
            None,
        )
    }

    fn page_on(
        &self,
        id: &str,
        from: &hide_session::thread::ThreadCursor,
    ) -> Result<ThreadPage, ReadRefusal> {
        read_thread_from(
            &self.accounts(),
            Agent::OpenCode,
            Some(&self.database.join(id)),
            &self.scope(id),
            from,
        )
    }

    fn look(&self, id: &str) -> SessionActivity {
        session_activity::read(
            &self.accounts(),
            &SessionActivityRequest {
                agent: Agent::OpenCode,
                reference_kind: "id".to_owned(),
                reference_value: id.to_owned(),
                cwd: Some(self.cwd.to_str().unwrap().to_owned()),
                exact_route: true,
                expected_id: Some(id.to_owned()),
                account: AccountKey::Default,
            },
        )
        .unwrap()
    }

    fn updates(&self, id: &str) -> Vec<Value> {
        json_of(&self.page(id).unwrap())
    }

    /// The model calls counted of every session, by session.
    fn spent(&self) -> Vec<usage::Event> {
        let listed = usage::list(&self.accounts(), Agent::OpenCode, 0).unwrap();
        assert_eq!((listed.capped, listed.skipped), (false, 0));
        listed
            .files
            .iter()
            .flat_map(|file| self.spent_on(Path::new(&file.path), None).0)
            .collect()
    }

    fn spent_on(
        &self,
        path: &Path,
        saved: Option<usage::Checkpoint>,
    ) -> (Vec<usage::Event>, usage::Checkpoint) {
        let step = usage::read(&self.accounts(), Agent::OpenCode, path, saved).unwrap();
        assert!(!step.has_more && step.checkpoint.is_finished(Agent::OpenCode));
        assert!(step.skipped.is_empty(), "{:?}", step.skipped);
        (step.events, step.checkpoint)
    }
}

fn json_of(page: &ThreadPage) -> Vec<Value> {
    page.updates
        .iter()
        .map(|update| serde_json::to_value(update).unwrap())
        .collect()
}

fn said(answer: &LabelTranscript, kind: LabelEventKind) -> Vec<&str> {
    answer
        .events
        .iter()
        .filter(|event| event.kind == kind && !event.begins_own_turn())
        .map(|event| event.text.as_str())
        .collect()
}

/// The title a call was drawn with, how it ended and the words of its result.
fn drawn<'a>(updates: &'a [Value], call: &str) -> (&'a str, &'a str, String) {
    let of = |kind: &str| {
        updates
            .iter()
            .rfind(|update| update["sessionUpdate"] == kind && update["toolCallId"] == call)
            .unwrap_or_else(|| panic!("no {kind} of {call}"))
    };
    let result = of("tool_call_update");
    let words = result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["content"]["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    (
        of("tool_call")["title"].as_str().unwrap(),
        result["status"].as_str().unwrap(),
        words,
    )
}

/// One message as OpenCode writes it, at the session's next place.
fn write(connection: &Connection, session: &str, kind: &str, data: Value) -> i64 {
    let seq: i64 = connection
        .query_row(
            "SELECT coalesce(max(seq), 3) + 1 FROM session_message WHERE session_id = ?1",
            [session],
            |row| row.get(0),
        )
        .unwrap();
    let at = 1_798_500_000_000_i64 + seq;
    let mut data = data;
    if data["time"].is_null() {
        data["time"] = json!({"created": at, "completed": at + 1});
    }
    connection
        .execute(
            "INSERT INTO session_message (id, session_id, type, seq, time_created, time_updated, data) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
            params![
                format!("msg_ffff{session}{seq}"),
                session,
                kind,
                seq,
                at,
                data.to_string()
            ],
        )
        .unwrap();
    seq
}

/// An item of the message at `seq`, in its row of its own.
fn part(connection: &Connection, session: &str, seq: i64, ordinal: i64, data: &Value) {
    connection
        .execute(
            "INSERT OR REPLACE INTO session_part \
             (message_id, session_id, ordinal, type, time_created, time_updated, data) \
             SELECT id, session_id, ?3, ?4, time_created, time_updated + 1 + ?3, ?5 \
             FROM session_message WHERE session_id = ?1 AND seq = ?2",
            params![
                session,
                seq,
                ordinal,
                data["type"].as_str().unwrap(),
                data.to_string()
            ],
        )
        .unwrap();
}

#[test]
fn a_session_reads_as_what_the_operator_and_the_agent_said_under_its_title() {
    let laid = Laid::new("opencode-2.6.7/opencode.sql");
    let read = laid.label(PLAYED).unwrap();
    assert_eq!(
        said(&read, LabelEventKind::Human),
        [
            "로그인 화면의 배경색을 알려줘",
            "로그인 화면을 만들어 줘",
            "바깥 파일 하나를 읽어 줘",
            "버튼 색을 물어봐 줘",
            "하위 에이전트로 로그인 파일을 살펴 줘",
            "이어서 할 일을 적어 줘",
            "바깥 파일 하나를 읽어 줘",
        ],
        "the notice of the subagent's end is OpenCode's, not the operator's"
    );
    let own = read.events.iter().filter(|event| event.begins_own_turn());
    assert_eq!(own.count(), 1, "that notice woke the agent for one turn");
    assert_eq!(
        said(&read, LabelEventKind::Assistant),
        [
            "배경색은 **연한 회색**입니다.\n\n- 카드: 흰색\n- 글자: 진한 회색",
            "먼저 파일을 만들게요.",
            "로그인 화면을 만들고 제목을 고쳤습니다.",
            "바깥 파일은 읽지 않았습니다.",
            "고른 색으로 하겠습니다.",
            "하위 에이전트가 제목을 찾았습니다.",
            "OK",
            "할 일을 적었습니다.",
        ],
        "what it thought is not what it said"
    );
    assert_eq!(read.title.as_deref(), Some("로그인 화면 배경색 안내"));
    assert_eq!(
        read.confirmed.native_session_id.as_deref(),
        Some(PLAYED),
        "the session's own id"
    );
    assert_eq!(read.confirmed.source_path, None, "no file is its own");
    assert_eq!((read.skipped_lines, read.has_more), (0, false));
    let turns = read.turns.unwrap();
    assert_eq!(turns.waiting(), Some(Waiting::Nothing));
    assert_eq!(turns.ended(), Some(TurnEnded::Interrupted), "its last word");
    let failed: Vec<&str> = read
        .failed_tools
        .iter()
        .map(|tool| tool.head.as_str())
        .collect();
    assert_eq!(failed, ["todowrite"], "a tool OpenCode 2 has not");
}

/// A subagent's session is no conversation of the operator's, and a forked one
/// is its own: it holds the messages it was forked with, and the compaction
/// that failed replaced nothing.
#[test]
fn a_subagents_session_is_no_conversation_and_a_forked_one_is_its_own() {
    let laid = Laid::new("opencode-2.6.7/opencode.sql");
    for refused in [laid.label(CHILD).err(), laid.page(CHILD).err()] {
        assert_eq!(refused, Some(ReadRefusal::from("label_session_not_root")));
    }
    let forked = laid.label(FORKED).unwrap();
    let typed = said(&forked, LabelEventKind::Human);
    assert_eq!(typed.len(), 9);
    assert_eq!(
        typed[7..],
        [
            "갈라진 대화에서 로그인 화면의 배경색을 알려줘",
            "압축한 뒤에 로그인 화면의 배경색을 알려줘"
        ]
    );
    let resets: Vec<u64> = forked
        .memory_receipts
        .iter()
        .filter(|receipt| receipt.context_reset)
        .map(|receipt| receipt.offset)
        .collect();
    assert_eq!(resets, [190], "not the one at 181 that failed");
    assert_eq!(forked.turns.unwrap().ended(), Some(TurnEnded::Completed));

    let updates = laid.updates(FORKED);
    let compacted = updates
        .iter()
        .filter(|update| update["_meta"]["hide"]["compaction"] == true)
        .count();
    assert_eq!(compacted, 1);
    let text = serde_json::to_string(&updates).unwrap();
    assert!(!text.contains("## Objective"), "no summary is drawn");
    assert!(
        !text.contains("fork-notice"),
        "nor what OpenCode told the model"
    );
}

/// The two forms OpenCode 2 has kept an answer in read alike: in the message
/// itself (2.1.0, and a conversation of OpenCode 1 that 2 moved), and in rows
/// beside it. A tool of OpenCode 1 is drawn as the one it became.
#[test]
fn the_older_forms_of_a_record_read_as_todays() {
    let oldest = Laid::new("opencode-2.1.0/opencode.sql");
    let read = oldest.label(OLDEST).unwrap();
    assert_eq!(
        said(&read, LabelEventKind::Assistant),
        ["먼저 읽습니다.", "고쳤습니다."]
    );
    assert_eq!(read.turns.unwrap().ended(), Some(TurnEnded::Completed));
    let updates = oldest.updates(OLDEST);
    let (title, status, words) = drawn(&updates, "call_00021");
    assert_eq!((title, status), ("ls", "completed"));
    assert_eq!(words, "README.md\napp.js\nmock.png\n");

    let moved = Laid::new("opencode-2.6.7/moved.sql");
    let read = moved.label(MOVED).unwrap();
    assert_eq!(said(&read, LabelEventKind::Human).len(), 6);
    assert_eq!(said(&read, LabelEventKind::Assistant).len(), 6);
    let updates = moved.updates(MOVED);
    let (title, status, words) = drawn(&updates, "call_00060");
    assert_eq!((title, status), ("ls && wc -l login.html", "completed"));
    assert!(words.starts_with("README.md\napp.js"), "{words}");
    let (title, status, _) = drawn(&updates, "call_00110");
    assert_eq!((title, status), ("로그인 파일 살피기", "completed"));
    let plan = updates
        .iter()
        .find(|update| update["sessionUpdate"] == "plan")
        .expect("OpenCode 1's list of steps");
    assert_eq!(plan["entries"][1]["content"], "버튼 넣기");
    assert_eq!(plan["entries"][1]["status"], "in_progress");
}

#[test]
fn a_call_is_drawn_with_its_result_and_a_refused_one_says_why() {
    let laid = Laid::new("opencode-2.6.7/opencode.sql");
    let updates = laid.updates(PLAYED);
    assert_eq!(
        drawn(&updates, "call_00190"),
        (
            "cat /etc/shells",
            "failed",
            "The user declined this tool call".to_owned()
        )
    );
    let edited = updates
        .iter()
        .find(|update| update["toolCallId"] == "call_00050")
        .unwrap();
    let diff = &edited["content"][0];
    assert_eq!(
        (&diff["type"], &diff["oldText"], &diff["newText"]),
        (&json!("diff"), &json!("로그인"), &json!("다시 오셨네요"))
    );
    assert_eq!(
        diff["path"],
        hide_platform::path::to_wire(&laid.cwd.join("login.html")).unwrap()
    );
    let answered = updates
        .iter()
        .rfind(|update| update["toolCallId"] == "call_00100")
        .unwrap();
    assert_eq!(answered["_meta"]["hide"]["answers"], json!(["초록"]));

    let task = format!("bg:{CHILD}");
    let of_task: Vec<&Value> = updates
        .iter()
        .filter(|update| update["toolCallId"] == task.as_str())
        .map(|update| &update["_meta"]["hide"])
        .collect();
    let [started, ended] = of_task.as_slice() else {
        panic!("{of_task:?}")
    };
    assert_eq!(started["background_start"]["call"], "call_00120");
    let text = ended.to_string();
    assert!(text.contains("로그인 파일 살피기"), "its name: {text}");
    let cut = updates
        .iter()
        .filter(|update| update["_meta"]["hide"]["turn_end"]["reason"] == "interrupted")
        .count();
    assert_eq!(cut, 1);
}

/// A turn the provider refused for the account's quota or its rate ends in a
/// limit, and any other failure in an error (the words 2.6.7 wrote for a 402,
/// a 429 and a 401).
#[test]
fn a_turn_refused_for_a_limit_ends_in_one() {
    let laid = Laid::new("opencode-2.6.7/turns.sql");
    for (error, reason) in [
        ("provider.quota", "limit"),
        ("provider.rate-limit", "limit"),
        ("provider.auth", "error"),
    ] {
        let written = laid
            .server()
            .execute(
                "UPDATE session_message SET data = json_set(data, '$.outcome', 'failed', \
                 '$.error', json_object('type', ?2, 'message', 'refused')) WHERE rowid = \
                 (SELECT rowid FROM session_message WHERE session_id = ?1 AND type = 'idle' \
                 ORDER BY seq DESC LIMIT 1)",
                params![TURNS, error],
            )
            .unwrap();
        assert_eq!(written, 1);
        let updates = laid.updates(TURNS);
        let end = updates
            .iter()
            .rfind(|update| !update["_meta"]["hide"]["turn_end"].is_null())
            .unwrap();
        assert_eq!(
            end["_meta"]["hide"]["turn_end"]["reason"], reason,
            "{error}"
        );
    }
}

/// A command left running ends in a notice of OpenCode's own, with its exit
/// code, and a message taken back is not in the conversation any more.
#[test]
fn a_command_left_running_ends_where_its_notice_says() {
    let laid = Laid::new("opencode-2.6.7/turns.sql");
    let updates = laid.updates(TURNS);
    let ends: Vec<String> = updates
        .iter()
        .filter(|update| {
            update["toolCallId"]
                .as_str()
                .is_some_and(|id| id.starts_with("bg:sh_"))
        })
        .map(|update| update["_meta"]["hide"].to_string())
        .collect();
    assert_eq!(ends.len(), 2, "its start and its end: {ends:?}");
    assert!(
        ends[1].contains("failed") && ends[1].contains("sleep 2; echo built; exit 3"),
        "{}",
        ends[1]
    );
    let text = serde_json::to_string(&updates).unwrap();
    assert!(!text.contains("취소할 말"));
}

#[test]
fn a_pull_request_the_session_made_is_linked_to_it() {
    let laid = Laid::new("opencode-2.6.7/turns.sql");
    let answers = hide_session::links::read(
        &laid.accounts(),
        &[hide_session::links::ReadRequest {
            agent: Agent::OpenCode,
            path: laid.database.join(TURNS).to_str().unwrap().to_owned(),
            checkpoint: None,
        }],
    );
    let [answer] = answers.as_slice() else {
        panic!("one answer")
    };
    assert_eq!(answer.error, None);
    assert_eq!(answer.facts.session_id.as_deref(), Some(TURNS));
    let [pull] = answer.facts.prs.as_slice() else {
        panic!("{:?}", answer.facts.prs)
    };
    assert_eq!((pull.repository.as_str(), pull.number), ("example/app", 7));
    assert!(pull.made);
}

/// OpenCode keeps a question's call in the message it is still writing. The
/// question waits while that message does, whatever the reads in between, and
/// the message is read once, whole, when it ends.
#[test]
fn a_question_waits_in_the_message_still_being_written_until_it_is_answered() {
    let laid = Laid::new("opencode-2.6.7/asking.sql");
    let first = laid.label(ASKING).unwrap();
    assert_eq!(first.events.len(), 1, "the request alone");
    let again = laid.label_on(ASKING, &first).unwrap();
    assert!(again.events.is_empty() && again.rescanned.is_none());
    for read in [&first, &again] {
        let turns = read.turns.as_ref().unwrap();
        assert_eq!(turns.waiting(), Some(Waiting::Question));
        let asked = json!(turns.user_turn().unwrap()).to_string();
        assert!(asked.contains("버튼을 무슨 색으로 할까요?"), "{asked}");
    }
    let page = laid.page(ASKING).unwrap();
    assert!(
        json_of(&page)
            .iter()
            .any(|update| update["toolCallId"] == "call_04070"),
        "drawn while it waits"
    );

    let server = laid.server();
    server
        .execute_batch(
            "UPDATE session_part SET data = json_set(data, '$.state.status', 'completed', \
             '$.state.content', json('[{\"type\":\"text\",\"text\":\"초록\"}]')); \
             UPDATE session_message SET data = json_set(data, '$.time.completed', 1798425770000) \
             WHERE type = 'assistant';",
        )
        .unwrap();
    write(
        &server,
        ASKING,
        "assistant",
        json!({"content": [{"type": "text", "text": "초록으로 합니다."}]}),
    );
    let answered = laid.label_on(ASKING, &again).unwrap();
    assert_eq!(
        said(&answered, LabelEventKind::Assistant),
        ["초록으로 합니다."]
    );
    assert_eq!(answered.turns.unwrap().waiting(), Some(Waiting::Nothing));
    let next = json_of(&laid.page_on(ASKING, &page.end).unwrap());
    assert_eq!(
        next.iter()
            .filter(|update| update["sessionUpdate"] == "tool_call")
            .count(),
        1,
        "the page ended before the message under way"
    );
}

/// What an answer says so far is drawn and no reader of the conversation takes
/// it yet; the message left behind by a program that died is read once another
/// follows it.
#[test]
fn an_answer_is_read_once_it_is_whole() {
    let laid = Laid::new("opencode-2.6.7/turns.sql");
    let first = laid.label(TURNS).unwrap();
    let page = laid.page(TURNS).unwrap();
    let before = laid.look(TURNS);
    let server = laid.server();
    write(&server, TURNS, "user", json!({"text": "이어서 말해 줘"}));
    let seq = write(
        &server,
        TURNS,
        "assistant",
        json!({"content": [], "time": {"created": 1_798_500_000_100_u64}}),
    );
    let text = |words: &str| json!({"type": "text", "text": words});
    part(&server, TURNS, seq, 0, &text("이어"));
    // The person's own `!ls` beside it ends no answer.
    write(
        &server,
        TURNS,
        "shell",
        json!({"shellID": "sh_1", "command": "ls", "status": "exited"}),
    );
    let writing = laid.label_on(TURNS, &first).unwrap();
    assert_eq!(said(&writing, LabelEventKind::Human), ["이어서 말해 줘"]);
    assert!(said(&writing, LabelEventKind::Assistant).is_empty());
    let shown = laid.page_on(TURNS, &page.end).unwrap();
    assert!(json!(json_of(&shown)).to_string().contains("이어"));
    let looked = laid.look(TURNS);
    assert!(looked.wrote_since(before.mark()));
    part(&server, TURNS, seq, 1, &text("서 말합니다."));
    assert!(
        laid.look(TURNS).wrote_since(looked.mark()),
        "an item alone moves the look"
    );

    write(&server, TURNS, "user", json!({"text": "듣고 있어?"}));
    let left = laid.label_on(TURNS, &writing).unwrap();
    assert_eq!(
        said(&left, LabelEventKind::Assistant),
        ["이어\n\n서 말합니다."]
    );
    assert!(left.rescanned.is_none());
}

/// `/undo` takes the last messages away: a reader that read them reads the
/// session from its start again, and a page's cursor from before is stale. The
/// ones OpenCode writes after them stand where none stood before.
#[test]
fn messages_taken_back_start_the_read_over_and_make_an_old_cursor_stale() {
    let laid = Laid::new("opencode-2.6.7/opencode.sql");
    let first = laid.label(PLAYED).unwrap();
    let page = laid.page(PLAYED).unwrap();
    let server = laid.server();
    server
        .execute(
            "DELETE FROM session_message WHERE session_id = ?1 AND seq >= 153",
            [PLAYED],
        )
        .unwrap();
    // The session's sequence goes on past what was taken away.
    server
        .execute(
            "INSERT INTO session_message SELECT 'msg_fffe', session_id, type, 170, time_created, \
             time_updated, json_set(data, '$.text', '되돌린 뒤의 말') FROM session_message \
             WHERE session_id = ?1 AND seq = 4",
            [PLAYED],
        )
        .unwrap();
    let again = laid.label_on(PLAYED, &first).unwrap();
    assert_eq!(again.rescanned.as_deref(), Some("replaced"));
    let typed = said(&again, LabelEventKind::Human);
    assert_eq!((typed.len(), typed[6]), (7, "되돌린 뒤의 말"));
    assert_eq!(
        laid.page_on(PLAYED, &page.end).unwrap_err(),
        ReadRefusal::from("thread_cursor_stale")
    );
}

/// OpenCode's server keeps the database in its WAL while it runs, a new one's
/// main file nearly empty beside it, and a copy that is written now is met,
/// not judged.
#[test]
fn a_session_reads_while_the_server_writes_and_a_write_in_the_middle_is_in_motion() {
    let laid = Laid::new("opencode-2.6.7/opencode.sql");
    let first = laid.label(PLAYED).unwrap();
    let server = laid.server();
    server.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    write(&server, PLAYED, "user", json!({"text": "쓰는 중의 말"}));
    write(&server, FORKED, "user", json!({"text": "다른 창의 말"}));
    assert!(laid.database.with_file_name("opencode.db-wal").exists());
    let writing = laid.label_on(PLAYED, &first).unwrap();
    assert_eq!(said(&writing, LabelEventKind::Human), ["쓰는 중의 말"]);
    assert_eq!(writing.confirmed.owner, first.confirmed.owner);
    drop(server);

    let journal = laid.database.with_file_name("opencode.db-journal");
    std::fs::write(&journal, b"a write under way").unwrap();
    let busy = ReadRefusal::InMotion("opencode_db_busy");
    assert_eq!(laid.label(PLAYED).unwrap_err(), busy);
    assert_eq!(laid.page(PLAYED).unwrap_err(), busy);
    let listed = usage::list(&laid.accounts(), Agent::OpenCode, 0).unwrap();
    assert_eq!((listed.files.len(), listed.skipped), (0, 1));
    std::fs::remove_file(&journal).unwrap();
    laid.label(PLAYED).unwrap();
}

/// A database whose tables a read does not know is refused by name, and so is
/// one only OpenCode 1 wrote; a listing finds no session in the second, which
/// is no failure to tell.
#[test]
fn a_database_of_another_form_is_refused_by_its_name() {
    for (change, reason) in [
        (
            "ALTER TABLE session_message RENAME COLUMN seq TO place",
            hide_session::opencode::SCHEMA_UNKNOWN,
        ),
        (
            "ALTER TABLE session_part RENAME COLUMN ordinal TO place",
            hide_session::opencode::SCHEMA_UNKNOWN,
        ),
        (
            "ALTER TABLE session_v2 RENAME TO session_v3",
            hide_session::opencode::SCHEMA_UNKNOWN,
        ),
    ] {
        let laid = Laid::new("opencode-2.6.7/asking.sql");
        laid.server().execute_batch(change).unwrap();
        for refused in [laid.label(ASKING).err(), laid.page(ASKING).err()] {
            assert_eq!(refused, Some(ReadRefusal::from(reason)), "{change}");
        }
        let listed = usage::list(&laid.accounts(), Agent::OpenCode, 0).unwrap();
        assert_eq!(listed.skipped, 1, "{change}");
        // No file to list again: the next listing meets the same form.
        let linked = hide_session::links::candidates(&laid.accounts(), 0, None).unwrap();
        assert_eq!((linked.files.len(), linked.refused), (0, Vec::new()));
    }
    let laid = Laid::new("opencode-2.6.7/asking.sql");
    laid.server()
        .execute_batch(
            "DROP TABLE session_part; DROP TABLE session_message; DROP TABLE session_v2; \
             CREATE TABLE session (id text); CREATE TABLE message (id text); \
             CREATE TABLE part (id text);",
        )
        .unwrap();
    assert_eq!(
        laid.label(ASKING).unwrap_err(),
        ReadRefusal::from(hide_session::opencode::ONE_ONLY)
    );
    let listed = usage::list(&laid.accounts(), Agent::OpenCode, 0).unwrap();
    assert_eq!((listed.files.len(), listed.skipped), (0, 0));
}

/// An item or a message over a record's limit is left out and counted, and
/// what is beside it is read; one that is not JSON costs itself alone.
#[test]
fn a_part_too_long_or_broken_costs_itself_alone() {
    let laid = Laid::new("opencode-2.6.7/turns.sql");
    let first = laid.label(TURNS).unwrap();
    let server = laid.server();
    let long = "x".repeat(300 * 1024);
    write(
        &server,
        TURNS,
        "user",
        json!({"text": "그림을 봐 줘", "files": [{"mime": "image/png", "name": "a.png", "data": long}]}),
    );
    let seq = write(&server, TURNS, "assistant", json!({"content": []}));
    let shell = json!({"type": "tool", "id": "call_long", "name": "shell",
        "state": {"status": "completed", "input": {"command": "cat big.txt"},
            "content": [{"type": "text", "text": long}], "metadata": {"exit": 0}}});
    part(&server, TURNS, seq, 0, &shell);
    part(
        &server,
        TURNS,
        seq,
        1,
        &json!({"type": "text", "text": "읽었습니다."}),
    );
    // The form of a message whose items were never split, over the limit whole.
    write(
        &server,
        TURNS,
        "assistant",
        json!({"content": [shell, {"type": "text", "text": "다시 읽었습니다."}]}),
    );
    let broken = write(&server, TURNS, "assistant", json!({"content": []}));
    server
        .execute(
            "UPDATE session_message SET data = '{' WHERE session_id = ?1 AND seq = ?2",
            params![TURNS, broken],
        )
        .unwrap();
    write(&server, TURNS, "user", json!({"text": "마지막 말"}));

    let read = laid.label_on(TURNS, &first).unwrap();
    assert_eq!(
        said(&read, LabelEventKind::Human),
        ["그림을 봐 줘", "마지막 말"]
    );
    assert_eq!(read.events[0].images, 1);
    assert_eq!(
        said(&read, LabelEventKind::Assistant),
        ["읽었습니다.", "다시 읽었습니다."]
    );
    assert_eq!(
        read.skipped_reasons,
        [("malformed_record".to_owned(), 1)].into()
    );
}

/// A long conversation is read over several reads and pages, each message once.
#[test]
fn a_very_long_conversation_is_read_whole_in_pieces() {
    const TOLD: usize = 3_000;
    let laid = Laid::new("opencode-2.6.7/asking.sql");
    let mut server = laid.server();
    let telling = server.transaction().unwrap();
    telling
        .execute("DELETE FROM session_message WHERE type = 'assistant'", [])
        .unwrap();
    for number in 0..TOLD {
        write(
            &telling,
            ASKING,
            if number % 2 == 0 { "user" } else { "assistant" },
            if number % 2 == 0 {
                json!({"text": format!("말 {number} {}", "가".repeat(200))})
            } else {
                json!({"content": [{"type": "text", "text": format!("답 {number}")}]})
            },
        );
    }
    telling.commit().unwrap();
    let mut read = laid.label(ASKING).unwrap();
    let mut told = read.events.len();
    let mut reads = 1;
    while read.has_more {
        read = laid.label_on(ASKING, &read).unwrap();
        told += read.events.len();
        reads += 1;
    }
    assert_eq!(told, TOLD + 1);
    assert!((2..20).contains(&reads), "{reads}");
}

/// A session with more calls than one step of the ledger's takes is counted over
/// several, each call once.
#[test]
fn a_session_of_very_many_calls_is_counted_whole_in_steps() {
    const CALLS: usize = 2_100;
    let laid = Laid::new("opencode-2.6.7/turns.sql");
    let path = laid.database.join(TURNS);
    let (_, saved) = laid.spent_on(&path, None);
    let mut server = laid.server();
    let calling = server.transaction().unwrap();
    for _ in 0..CALLS {
        let tokens = json!({"input": 1, "output": 1, "cache": {"read": 0, "write": 0}});
        write(
            &calling,
            TURNS,
            "assistant",
            json!({"model": {"id": "m"}, "content": [], "tokens": tokens}),
        );
    }
    calling.commit().unwrap();
    let (mut saved, mut steps) = (Some(saved), 0);
    let mut keys = std::collections::BTreeSet::new();
    loop {
        let step = usage::read(&laid.accounts(), Agent::OpenCode, &path, saved).unwrap();
        keys.extend(step.events.into_iter().map(|event| event.key));
        steps += 1;
        assert_ne!(step.has_more, step.checkpoint.is_finished(Agent::OpenCode));
        if !step.has_more {
            break;
        }
        saved = Some(step.checkpoint);
    }
    assert_eq!((keys.len(), steps), (CALLS, 3));
}

/// OpenCode opens a conversation from any folder, so the id its pane reports
/// proves it alone; one no pane reported is proven by its folder.
#[test]
fn a_session_is_proven_by_the_id_its_pane_reports_and_else_by_its_folder() {
    let laid = Laid::new("opencode-2.6.7/opencode.sql");
    let elsewhere = LabelTranscriptRequest {
        cwd: Some(laid.home.to_str().unwrap().to_owned()),
        ..laid.request(PLAYED)
    };
    assert!(read(&laid.accounts(), &elsewhere).is_ok());
    let unreported = |cwd: &Path| {
        hide_session::confirm_session_file(
            &laid.accounts(),
            Agent::OpenCode,
            &laid.database.join(PLAYED),
            None,
            cwd.to_str(),
        )
        .map(drop)
        .map_err(|error| error.to_string())
    };
    assert_eq!(unreported(&laid.cwd), Ok(()));
    assert_eq!(
        unreported(&laid.home),
        Err("label_session_cwd_mismatch".to_owned())
    );
    assert_eq!(
        laid.label("ses_none").unwrap_err(),
        ReadRefusal::from("session_file_missing"),
        "OpenCode would make a new one under it"
    );
    let of = |id: &str| {
        session_account::read(
            &laid.accounts(),
            &SessionAccountRequest {
                agent: Agent::OpenCode,
                reference_kind: "id".to_owned(),
                reference_value: id.to_owned(),
            },
        )
    };
    assert_eq!(of(PLAYED), Ok(AccountKey::Default));
    assert_eq!(
        of("ses_none"),
        Err(ReadRefusal::from("session_file_missing"))
    );
}

/// Each step is one call, a subagent's and a compaction's among them, and a
/// fork counts what was spent in it alone: 16 of the 20 calls its record holds
/// were made before it. Read again from where a read ended, a session gives
/// only what was written since.
pub(crate) fn usage_of_every_step() {
    let laid = Laid::new("opencode-2.6.7/opencode.sql");
    let spent = laid.spent();
    let of = |session: &str| {
        let own: Vec<&usage::Event> = spent
            .iter()
            .filter(|event| event.session == session)
            .collect();
        let input: u64 = own.iter().map(|event| event.tokens.input).sum();
        (own.len(), input)
    };
    assert_eq!(of(PLAYED), (16, 12_800));
    assert_eq!(of(CHILD), (2, 1_600));
    assert_eq!(of(FORKED), (4, 4_000), "two of them compactions");
    let keys: std::collections::BTreeSet<&str> =
        spent.iter().map(|event| event.key.as_str()).collect();
    assert_eq!(keys.len(), spent.len());
    let first = spent
        .iter()
        .find(|event| event.at_ms == 1_798_425_435_950)
        .unwrap();
    assert_eq!(first.session, PLAYED);
    assert_eq!(
        (first.model.as_str(), first.provider.as_deref()),
        ("journey-model", Some("journey"))
    );
    // OpenCode writes a folder with `/` on Windows too.
    let checkout = hide_platform::path::to_wire(&laid.cwd).unwrap();
    assert_eq!(first.cwd, Some(checkout));
    assert_eq!(
        first.tokens,
        usage::Tokens {
            input: 800,
            output: 50,
            cache_read: 200,
            reasoning: Some(10),
            ..Default::default()
        }
    );
    assert_eq!(first.recorded_cost_micro_usd, None, "zero is no price");

    // OpenCode 1 left no mark on a fork, and the move wrote its messages'
    // ends anew.
    let moved = Laid::new("opencode-2.6.7/moved.sql");
    let spent = moved.spent();
    let of = |session: &str| {
        spent
            .iter()
            .filter(|event| event.session == session)
            .count()
    };
    assert_eq!((of(MOVED), of(MOVED_FORK), spent.len()), (13, 2, 18));

    let path = laid.database.join(PLAYED);
    let (_, saved) = laid.spent_on(&path, None);
    let server = laid.server();
    let answer = |tokens: Value, time: Value| {
        json!({"model": {"id": "m", "providerID": "p"}, "content": [], "cost": 0.25,
            "tokens": tokens, "time": time})
    };
    let tokens = json!({"input": 5, "output": 6, "reasoning": 0, "cache": {"read": 0, "write": 7}});
    write(
        &server,
        PLAYED,
        "assistant",
        answer(tokens.clone(), Value::Null),
    );
    write(
        &server,
        PLAYED,
        "assistant",
        answer(Value::Null, json!({"created": 1_798_500_000_200_u64})),
    );
    let (added, saved) = laid.spent_on(&path, Some(saved));
    let [added] = added.as_slice() else {
        panic!("{added:?}")
    };
    assert_eq!(added.recorded_cost_micro_usd, Some(250_000));
    assert_eq!((added.tokens.input, added.tokens.cache_write), (5, 7));
    // The step under way counts once it ends.
    server
        .execute(
            "UPDATE session_message SET data = json_set(data, '$.tokens', json(?2), \
             '$.time.completed', 1798500000300) WHERE session_id = ?1 \
             AND json_extract(data, '$.time.created') = 1798500000200",
            params![PLAYED, tokens.to_string()],
        )
        .unwrap();
    let (ended, saved) = laid.spent_on(&path, Some(saved));
    assert_eq!(ended.len(), 1);
    assert!(laid.spent_on(&path, Some(saved)).0.is_empty());
}
