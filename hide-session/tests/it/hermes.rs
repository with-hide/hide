//! Hermes Agent's sessions, read from rows a real Hermes 1.1.1 wrote
//! (`tests/fixtures/adapters/hermes-1.1.1/README.md`). Each expected value is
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
use hide_session::{Accounts, Agent, ReadRefusal, SessionReadScope};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

/// The fixtures' checkout, replaced by a real folder when a sample is laid out.
const CHECKOUT: &str = "/work/app";
/// The session the scenes were played in.
const PLAYED: &str = "local-76373274fa44d7a99521157e03e17f30cadaf9ddd5be2a67e126a33cf74bf53d";
/// The subagent it delegated to.
const SUBAGENT: &str = "20261226_161648_48f6ea";
/// The conversation the operator branched from it, then undid a message of
/// and compacted.
const BRANCHED: &str = "local-e2f14f736a54e5d9a73b7843297068ecf7976aaab4c329cbb98579314138d38e";
/// The conversation `/new` opened in the same pane, which names no folder.
const NEW: &str = "local-2368a01d14ba0fa1cbc1e17c7285c0f99afcbcbae33107ec871c375f06ef2305";

fn fixture(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/adapters/hermes-1.1.1")
        .join(relative)
}

/// Lays `sql` out as the database Hermes keeps in `home`, written and at
/// rest, for the checkout `cwd`.
pub(crate) fn store(home: &Path, cwd: &Path, sql: &Path) -> PathBuf {
    let database = SessionFormat::Hermes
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

/// The newest session a database keeps.
pub(crate) fn newest_session(database: &Path) -> String {
    Connection::open(database)
        .unwrap()
        .query_row(
            "SELECT id FROM sessions ORDER BY started_at DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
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
        let database = store(&root, &cwd, &fixture(sql));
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

    /// Hermes's own connection, which keeps the database's WAL while it is
    /// open and removes it as the last one closes.
    fn gateway(&self) -> Connection {
        let connection = Connection::open(&self.database).unwrap();
        connection
            .pragma_update(None, "journal_mode", "WAL")
            .unwrap();
        connection
    }

    fn request(&self, id: &str) -> LabelTranscriptRequest {
        LabelTranscriptRequest {
            account: Default::default(),
            agent: Agent::Hermes,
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
            Agent::Hermes,
            Some(&self.database.join(id)),
            &self.scope(id),
            None,
        )
    }

    fn look(&self, id: &str) -> SessionActivity {
        session_activity::read(
            &self.accounts(),
            &SessionActivityRequest {
                agent: Agent::Hermes,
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
        .filter(|event| event.kind == kind)
        .map(|event| event.text.as_str())
        .collect()
}

/// One message as Hermes writes it, its display place left to Hermes's own
/// trigger (`messages_display_order_insert`): the row's id.
fn write(connection: &Connection, session: &str, role: &str, content: &str, extra: Value) -> i64 {
    let text = |key: &str| {
        extra[key]
            .as_str()
            .map(str::to_owned)
            .or_else(|| (!extra[key].is_null()).then(|| extra[key].to_string()))
    };
    connection
        .execute(
            "INSERT INTO messages (session_id, role, content, timestamp, tool_calls, tool_call_id, \
             tool_name, finish_reason, display_metadata, display_kind, api_content) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                session,
                role,
                content,
                1_798_270_000.5_f64,
                text("tool_calls"),
                text("tool_call_id"),
                text("tool_name"),
                text("finish_reason"),
                text("display_metadata")
                    .or_else(|| (role == "user").then(|| r#"{"presentation": "user"}"#.to_owned())),
                text("display_kind"),
                text("api_content"),
            ],
        )
        .unwrap();
    let id = connection.last_insert_rowid();
    connection
        .execute("UPDATE messages SET display_order = id WHERE id = ?1", [id])
        .unwrap();
    id
}

fn terminal(id: &str, command: &str) -> Value {
    json!([{"id": id, "type": "function", "function": {"name": "terminal",
        "arguments": json!({"command": command}).to_string()}}])
}

#[test]
fn a_session_reads_as_what_the_operator_and_the_agent_said_under_its_title() {
    let laid = Laid::new("state.sql");
    let read = laid.label(PLAYED).unwrap();
    assert_eq!(
        said(&read, LabelEventKind::Human),
        [
            "app.js의 함수 수를 세어 줘. 하위 에이전트를 써.",
            "빌드 폴더를 지워 줘",
            "버튼은 어느 색?",
            "다시, 버튼은 어느 색?",
            "뒤에서 돌려 줘",
            "오래 걸리는 일을 해 줘",
            // Typed while the agent worked, with no word of who typed it.
            "버튼 이름도 확인",
        ],
        "the notice of the subagent's end is Hermes's, not the operator's"
    );
    assert_eq!(
        said(&read, LabelEventKind::Assistant),
        [
            "함수는 greet와 total 두 개입니다.",
            "greet, total",
            "지우지 않았습니다.",
            "정한 색으로 하겠습니다.",
            "초록으로 하겠습니다.",
            "뒤에서 돌립니다.",
            "OK",
        ]
    );
    assert_eq!(read.title.as_deref(), Some("로그인 카드 만들기"));
    assert_eq!(read.custom_title.as_deref(), Some(""));
    assert_eq!(
        read.confirmed.native_session_id.as_deref(),
        Some(PLAYED),
        "the session's own id"
    );
    assert_eq!(read.confirmed.source_path, None, "no file is its own");
    assert_eq!(read.skipped_lines, 0);
    assert!(!read.has_more);
    let turns = read.turns.unwrap();
    assert_eq!(turns.waiting(), Some(Waiting::Nothing));
}

/// Hermes keeps what a hook gave the model apart from what the operator typed,
/// in the message as it was sent; a message with a picture has it as one more
/// part. Both read as the operator's words and as context the hook gave, whose
/// Memory receipt counts, and a receipt the operator types never does.
#[test]
fn what_a_hook_gave_the_model_is_its_context_and_never_the_operators_words() {
    let laid = Laid::new("state.sql");
    let gateway = laid.gateway();
    let receipt = |item: &str| {
        format!(r#"<hide-memory-receipt event="SessionStart" count="1" items="{item}" auth="a" />"#)
    };
    let reminder = |item: &str| {
        format!(
            "<system-reminder>\nLETTER\n{}\n</system-reminder>",
            receipt(item)
        )
    };
    let sent = |typed: &str, given: &str| json!({"api_content": format!("{typed}\n\n{given}")});
    write(
        &gateway,
        NEW,
        "user",
        "버튼을 고쳐 줘",
        sent("버튼을 고쳐 줘", &reminder("m1@1")),
    );
    let parts = json!([
        {"type": "text", "text": "이 그림대로"},
        {"type": "text", "text": reminder("m2@1")},
    ]);
    write(&gateway, NEW, "user", &format!("\0json:{parts}"), json!({}));
    write(&gateway, NEW, "user", &reminder("m3@1"), json!({}));

    let read = laid.label(NEW).unwrap();
    let typed = said(&read, LabelEventKind::Human);
    assert_eq!(typed[typed.len() - 2..], ["버튼을 고쳐 줘", "이 그림대로"]);
    let receipts: Vec<&str> = read
        .memory_receipts
        .iter()
        .map(|part| part.text.as_str())
        .collect();
    assert_eq!(receipts, [receipt("m1@1"), receipt("m2@1")]);
    let drawn = json!(laid.updates(NEW)).to_string();
    assert!(
        !drawn.contains("m1@1") && !drawn.contains("m2@1"),
        "{drawn}"
    );
}

/// `parent_session_id` names a parent for a subagent's session and a branched
/// one alike: only the subagent's is no conversation of the operator's.
#[test]
fn a_subagents_session_is_no_conversation_and_a_branched_one_is_its_own() {
    let laid = Laid::new("state.sql");
    assert_eq!(
        laid.label(SUBAGENT).unwrap_err(),
        ReadRefusal::from("label_session_not_root")
    );
    assert_eq!(
        laid.page(SUBAGENT).unwrap_err(),
        ReadRefusal::from("label_session_not_root")
    );
    let branched = laid.label(BRANCHED).unwrap();
    assert_eq!(branched.custom_title.as_deref(), Some("직접 지은 이름"));
    assert_eq!(branched.title.as_deref(), Some(""));
}

/// The branched session was undone by one message and compacted: Hermes
/// archived every message, wrote the ones it kept once more and put its
/// summary in a copy. Each message is read once, the one that was taken back
/// never, and the summary as the place the context was replaced.
#[test]
fn a_compacted_session_reads_each_message_once_and_none_that_was_taken_back() {
    let laid = Laid::new("state.sql");
    let read = laid.label(BRANCHED).unwrap();
    let mut expected = said(&laid.label(PLAYED).unwrap(), LabelEventKind::Human)
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    expected.push("OK라고만 답해. 갈라 연 대화".to_owned());
    assert_eq!(said(&read, LabelEventKind::Human), expected);
    let undone = 63;
    assert!(read.events.iter().all(|event| event.offset != undone));
    let resets = read
        .memory_receipts
        .iter()
        .filter(|receipt| receipt.context_reset)
        .map(|receipt| receipt.offset)
        .collect::<Vec<_>>();
    assert_eq!(resets, [70], "the copy that carries the summary");

    let updates = laid.updates(BRANCHED);
    let text = serde_json::to_string(&updates).unwrap();
    assert!(!text.contains("CONTEXT COMPACTION"), "no summary is drawn");
    let compacted = updates
        .iter()
        .filter(|update| update["_meta"]["hide"]["compaction"] == true)
        .map(|update| update["_meta"]["hide"]["at_ms"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        compacted,
        [1_798_269_520_666],
        "after the last message before it, not at the time of the one it is merged into"
    );
}

/// `/new` opens a conversation whose row names no folder (1.1.1): the id its
/// own pane reports is its proof. It proves a conversation another folder's
/// pane took over too, which Hermes opens from anywhere; one no pane reported
/// is proven by its folder alone.
#[test]
fn a_session_is_proven_by_the_id_its_pane_reports_and_else_by_its_folder() {
    let laid = Laid::new("state.sql");
    let opened = laid.label(NEW).unwrap();
    assert_eq!(
        said(&opened, LabelEventKind::Human),
        [
            "OK라고만 답해. 새 대화",
            "끝나면 알려 달라",
            "멈출 일을 해 줘"
        ]
    );
    assert_eq!(opened.turns.unwrap().ended(), Some(TurnEnded::Interrupted));

    let elsewhere = LabelTranscriptRequest {
        cwd: Some(laid.home.to_str().unwrap().to_owned()),
        ..laid.request(PLAYED)
    };
    let taken = read(&laid.accounts(), &elsewhere).unwrap();
    assert_eq!(taken.title, laid.label(PLAYED).unwrap().title);
    let unreported = |id: &str, cwd: &Path| {
        hide_session::confirm_session_file(
            &laid.accounts(),
            Agent::Hermes,
            &laid.database.join(id),
            None,
            cwd.to_str(),
        )
        .map(drop)
        .map_err(|error| error.to_string())
    };
    assert_eq!(unreported(PLAYED, &laid.cwd), Ok(()));
    assert_eq!(
        unreported(PLAYED, &laid.home),
        Err("label_session_cwd_mismatch".to_owned())
    );
    assert_eq!(
        unreported(NEW, &laid.cwd),
        Err("label_session_cwd_unconfirmed".to_owned())
    );
    assert_eq!(
        laid.label("local-none").unwrap_err(),
        ReadRefusal::from("session_file_missing")
    );
}

/// A listing of what changed names each session of the database that says its
/// folder, with a stamp its next message moves. A database Hermes is writing
/// is told apart, and the other agents' files are listed all the same.
#[test]
fn a_links_listing_names_hermess_sessions_and_a_busy_database_ends_nobody_elses() {
    let laid = Laid::new("state.sql");
    let listed = |since| hide_session::links::candidates(&laid.accounts(), since, None).unwrap();
    let first = listed(0);
    assert_eq!(first.refused, []);
    let mut paths: Vec<_> = first.files.iter().map(|file| file.path.as_str()).collect();
    paths.sort_unstable();
    let mut expected = [PLAYED, BRANCHED].map(|id| laid.database.join(id));
    expected.sort_unstable();
    assert_eq!(
        paths,
        expected.each_ref().map(|path| path.to_str().unwrap()),
        "neither the subagent's nor the one with no folder"
    );
    let answer = hide_session::links::read(
        &laid.accounts(),
        &[hide_session::links::ReadRequest {
            agent: Agent::Hermes,
            path: laid.database.join(PLAYED).to_str().unwrap().to_owned(),
            checkpoint: None,
        }],
    )
    .remove(0);
    assert_eq!(answer.error, None);
    assert_eq!(answer.facts.session_id.as_deref(), Some(PLAYED));

    let stamp = |listed: &hide_session::links::Candidates| {
        let played = laid.database.join(PLAYED);
        let file = listed
            .files
            .iter()
            .find(|file| Path::new(&file.path) == played);
        file.unwrap().stamp.clone()
    };
    let before = stamp(&first);
    let gateway = laid.gateway();
    write(&gateway, PLAYED, "user", "한 마디 더", json!({}));
    drop(gateway);
    assert_ne!(stamp(&listed(0)), before);

    let codex = laid.home.join(".codex/sessions/2026/12/27");
    std::fs::create_dir_all(&codex).unwrap();
    std::fs::write(codex.join("rollout-1.jsonl"), "{}\n").unwrap();
    let journal = laid.database.with_file_name("state.db-journal");
    std::fs::write(&journal, b"a write under way").unwrap();
    let busy = listed(5);
    assert_eq!(busy.files.len(), 1, "{busy:?}");
    assert_eq!(busy.files[0].agent, Agent::Codex);
    let refused = &busy.refused[0];
    assert_eq!(
        (
            refused.agent,
            refused.reason.as_str(),
            refused.modified_unix_ms
        ),
        (Agent::Hermes, "hermes_db_busy", 5)
    );
}

/// The gateway keeps a WAL while it runs and removes it as it quits: what was
/// written is read in both, and a read goes on from where it stopped.
#[test]
fn a_session_reads_on_while_the_gateway_writes_and_after_it_quits() {
    let laid = Laid::new("state.sql");
    let first = laid.label(PLAYED).unwrap();
    let gateway = laid.gateway();
    write(&gateway, PLAYED, "user", "쓰는 중의 말", json!({}));
    assert!(laid.database.with_file_name("state.db-wal").exists());
    let writing = laid.label_on(PLAYED, &first).unwrap();
    assert_eq!(said(&writing, LabelEventKind::Human), ["쓰는 중의 말"]);
    assert_eq!(writing.rescanned, None);

    // Another pane's conversation moves nothing of this one.
    write(&gateway, NEW, "user", "다른 창의 말", json!({}));
    let quiet = laid.label_on(PLAYED, &writing).unwrap();
    assert!(quiet.events.is_empty());

    write(
        &gateway,
        PLAYED,
        "assistant",
        "답",
        json!({"finish_reason": "stop"}),
    );
    drop(gateway);
    assert!(!laid.database.with_file_name("state.db-wal").exists());
    let rested = laid.label_on(PLAYED, &writing).unwrap();
    assert_eq!(said(&rested, LabelEventKind::Assistant), ["답"]);
    assert_eq!(rested.confirmed.owner, first.confirmed.owner);
    assert_eq!(rested.confirmed.incarnation, first.confirmed.incarnation);
}

/// A database its writer left in the middle of a write is met, not judged:
/// the refusal keeps what an earlier read proved, and the next read answers.
#[test]
fn a_read_that_meets_a_write_is_in_motion_and_the_next_one_answers() {
    let laid = Laid::new("state.sql");
    let journal = laid.database.with_file_name("state.db-journal");
    std::fs::write(&journal, b"a write under way").unwrap();
    let busy = ReadRefusal::InMotion("hermes_db_busy");
    assert_eq!(laid.label(PLAYED).unwrap_err(), busy);
    assert_eq!(laid.page(PLAYED).unwrap_err(), busy);
    std::fs::remove_file(&journal).unwrap();
    laid.label(PLAYED).unwrap();
    laid.page(PLAYED).unwrap();
}

/// `/undo` takes messages back: a reader that read them reads the session
/// from its start again, and a page's cursor from before is stale.
#[test]
fn messages_taken_back_start_the_read_over_and_make_an_old_cursor_stale() {
    let laid = Laid::new("state.sql");
    let first = laid.label(PLAYED).unwrap();
    let page = laid.page(PLAYED).unwrap();
    let gateway = laid.gateway();
    gateway
        .execute_batch(&format!(
            "UPDATE messages SET active = 0 WHERE session_id = '{PLAYED}' AND id >= 30; \
             UPDATE sessions SET rewind_count = rewind_count + 1 WHERE id = '{PLAYED}';"
        ))
        .unwrap();
    let again = laid.label_on(PLAYED, &first).unwrap();
    assert_eq!(again.rescanned.as_deref(), Some("replaced"));
    assert_eq!(said(&again, LabelEventKind::Human).len(), 5);
    let stale = read_thread_from(
        &laid.accounts(),
        Agent::Hermes,
        Some(&laid.database.join(PLAYED)),
        &laid.scope(PLAYED),
        &page.end,
    );
    assert_eq!(stale.unwrap_err(), ReadRefusal::from("thread_cursor_stale"));
}

/// How Hermes itself counts a change to a message it wrote (its schema,
/// `persistence/sqlite/_schema_ddl.py`, 1.1.1).
const REVISIONS: &str = "
CREATE TRIGGER messages_transcript_revision_update
AFTER UPDATE OF role, content, api_content, tool_calls, tool_call_id, tool_name, reasoning,
    reasoning_content, reasoning_details ON messages
BEGIN
    UPDATE sessions SET transcript_revision = transcript_revision + 1 WHERE id = new.session_id;
END;
CREATE TRIGGER messages_display_revision_update
AFTER UPDATE OF codex_reasoning_items, codex_message_items, display_kind, display_metadata ON messages
BEGIN
    UPDATE sessions SET transcript_revision = transcript_revision + 1 WHERE id = new.session_id;
END;";

/// Hermes changes a message a reader already read (`statement`, given the id
/// of the session's first request) and adds none: the next look moves without
/// saying that the agent wrote, the conversation is read from its start, and
/// a page's cursor is stale. `gone` says whether the first request went, and
/// `shown` is what the thread draws now.
fn read_again_after(statement: &str, gone: bool, shown: Option<&str>) {
    let laid = Laid::new("state.sql");
    let gateway = laid.gateway();
    gateway.execute_batch(REVISIONS).unwrap();
    let held = json!({"display_kind": "hidden"});
    write(&gateway, PLAYED, "assistant", "붙잡아 둔 답", held);
    let first: i64 = gateway
        .query_row(
            "SELECT min(id) FROM messages WHERE session_id = ?1 AND role = 'user'",
            [PLAYED],
            |row| row.get(0),
        )
        .unwrap();
    let read = laid.label(PLAYED).unwrap();
    let request = said(&read, LabelEventKind::Human)[0].to_owned();
    let page = laid.page(PLAYED).unwrap();
    let look = laid.look(PLAYED);
    assert_eq!(laid.label_on(PLAYED, &read).unwrap().rescanned, None);

    gateway.execute(statement, [first]).unwrap();
    let again = laid.label_on(PLAYED, &read).unwrap();
    assert_eq!(again.rescanned.as_deref(), Some("replaced"));
    let stale = read_thread_from(
        &laid.accounts(),
        Agent::Hermes,
        Some(&laid.database.join(PLAYED)),
        &laid.scope(PLAYED),
        &page.end,
    );
    assert_eq!(stale.unwrap_err(), ReadRefusal::from("thread_cursor_stale"));
    let drawn = serde_json::to_string(&laid.updates(PLAYED)).unwrap();
    let label = said(&again, LabelEventKind::Human).join("\n");
    assert_eq!(!label.contains(&request), gone, "{label}");
    assert_eq!(!drawn.contains(&request), gone, "{drawn}");
    assert!(shown.is_none_or(|shown| drawn.contains(shown)), "{drawn}");
    let after = laid.look(PLAYED);
    assert_ne!(after, look, "a reader that keeps a page reads it again");
    assert!(!after.wrote_since(look.mark()), "no message was added");
}

#[test]
fn a_message_rewritten_in_place_is_read_again() {
    read_again_after(
        "UPDATE messages SET content = '고쳐 쓴 말' WHERE id = ?1",
        true,
        Some("고쳐 쓴 말"),
    );
}

#[test]
fn a_reply_held_back_is_read_once_it_is_shown() {
    read_again_after(
        "UPDATE messages SET display_kind = NULL WHERE display_kind = 'hidden' AND id > ?1",
        false,
        Some("붙잡아 둔 답"),
    );
}

#[test]
fn a_message_withdrawn_alone_is_read_no_more() {
    read_again_after("UPDATE messages SET active = 0 WHERE id = ?1", true, None);
}

/// Hermes deletes every row and writes others, which moves no count of the
/// session's.
#[test]
fn a_conversation_written_anew_is_read_from_its_start() {
    let laid = Laid::new("state.sql");
    let read = laid.label(PLAYED).unwrap();
    let page = laid.page(PLAYED).unwrap();
    let gateway = laid.gateway();
    gateway
        .execute("DELETE FROM messages WHERE session_id = ?1", [PLAYED])
        .unwrap();
    write(&gateway, PLAYED, "user", "새로 쓴 대화", json!({}));
    let again = laid.label_on(PLAYED, &read).unwrap();
    assert_eq!(again.rescanned.as_deref(), Some("replaced"));
    assert_eq!(said(&again, LabelEventKind::Human), ["새로 쓴 대화"]);
    let stale = read_thread_from(
        &laid.accounts(),
        Agent::Hermes,
        Some(&laid.database.join(PLAYED)),
        &laid.scope(PLAYED),
        &page.end,
    );
    assert_eq!(stale.unwrap_err(), ReadRefusal::from("thread_cursor_stale"));
}

/// A conversation of 9 MiB: each read takes its share, the newest page comes
/// first, and the pages before it give every message once.
#[test]
fn a_long_session_is_cut_to_its_newest_page_and_reads_back_whole() {
    let laid = Laid::new("state.sql");
    let mut gateway = laid.gateway();
    let writing = gateway.transaction().unwrap();
    for at in 0..3_000 {
        let text = format!("말 {at} {}", "x".repeat(3_000));
        write(&writing, NEW, "user", &text, json!({}));
    }
    writing.commit().unwrap();
    drop(gateway);

    let number = |text: &str| -> Option<usize> {
        text.strip_prefix("말 ")?.split(' ').next()?.parse().ok()
    };
    let mut answer = laid.label(NEW).unwrap();
    let mut read = Vec::new();
    let mut reads = 1;
    loop {
        read.extend(
            said(&answer, LabelEventKind::Human)
                .into_iter()
                .filter_map(number),
        );
        if !answer.has_more {
            break;
        }
        answer = laid.label_on(NEW, &answer).unwrap();
        reads += 1;
    }
    assert!(reads > 5, "{reads} reads");
    assert_eq!(read, (0..3_000).collect::<Vec<_>>());

    let mut page = laid.page(NEW).unwrap();
    let mut pages = Vec::new();
    loop {
        let numbers = json_of(&page)
            .iter()
            .filter_map(|update| number(update["content"]["text"].as_str()?))
            .collect::<Vec<_>>();
        pages.push(numbers);
        let Some(before) = page.before.clone() else {
            break;
        };
        page = read_thread(
            &laid.accounts(),
            Agent::Hermes,
            Some(&laid.database.join(NEW)),
            &laid.scope(NEW),
            Some(&before),
        )
        .unwrap();
    }
    assert!(pages.len() > 1, "more than one page");
    assert_eq!(pages[0].last(), Some(&2_999), "the newest page is first");
    pages.reverse();
    assert_eq!(pages.concat(), (0..3_000).collect::<Vec<_>>());
}

/// A message too large for a reader, one whose calls are not JSON and one of
/// a kind this build does not know are each counted or passed by, and the
/// messages around them are read.
#[test]
fn a_message_that_cannot_be_read_is_counted_and_loses_no_other() {
    let laid = Laid::new("state.sql");
    let first = laid.label(PLAYED).unwrap();
    let gateway = laid.gateway();
    write(
        &gateway,
        PLAYED,
        "assistant",
        &"큰".repeat(200_000),
        json!({}),
    );
    write(
        &gateway,
        PLAYED,
        "assistant",
        "깨진 호출 앞의 말",
        json!({"tool_calls": "[{\"id\": \"call_1\", "}),
    );
    write(&gateway, PLAYED, "robot", "모르는 역할", json!({}));
    write(
        &gateway,
        PLAYED,
        "user",
        "\u{0}json:[{\"type\": ",
        json!({}),
    );
    write(&gateway, PLAYED, "user", "그 뒤의 말", json!({}));
    drop(gateway);
    let read = laid.label_on(PLAYED, &first).unwrap();
    assert_eq!(
        said(&read, LabelEventKind::Assistant),
        ["깨진 호출 앞의 말"]
    );
    assert_eq!(said(&read, LabelEventKind::Human), ["그 뒤의 말"]);
    assert_eq!(read.skipped_reasons["conversation_capacity"], 1);
    assert_eq!(read.skipped_reasons["malformed_record"], 3);

    let page = laid.page(PLAYED).unwrap();
    assert_eq!(page.skipped["hermes_record_malformed"], 2);
    assert_eq!(page.skipped["hermes_role_unknown"], 1);
    let text = serde_json::to_string(&json_of(&page)).unwrap();
    assert!(text.contains("그 뒤의 말") && text.contains("깨진 호출 앞의 말"));
    assert!(
        text.contains("\"truncated\":true"),
        "a page cuts what it can hold"
    );
}

/// Hermes raises its schema's number for changes of data alone and adds
/// columns without raising it, so the columns decide: a newer number with
/// them reads as before, and a database without one is refused by name.
#[test]
fn a_newer_schema_reads_while_it_keeps_the_columns_and_is_named_when_it_does_not() {
    let laid = Laid::new("state.sql");
    let gateway = laid.gateway();
    gateway
        .execute_batch(
            "UPDATE schema_version SET version = 99; \
             ALTER TABLE messages ADD COLUMN something_new TEXT; CREATE TABLE more (id INTEGER);",
        )
        .unwrap();
    assert_eq!(
        said(&laid.label(PLAYED).unwrap(), LabelEventKind::Human).len(),
        7
    );
    gateway
        .execute_batch("ALTER TABLE messages RENAME COLUMN tool_calls TO calls_v2;")
        .unwrap();
    let unknown = ReadRefusal::from(hide_session::hermes::SCHEMA_UNKNOWN);
    assert_eq!(laid.label(PLAYED).unwrap_err(), unknown);
    assert_eq!(laid.page(PLAYED).unwrap_err(), unknown);
    // No file to list again: the next listing meets the same columns.
    let listed = hide_session::links::candidates(&laid.accounts(), 0, None).unwrap();
    assert_eq!((listed.files.len(), listed.refused), (0, Vec::new()));
}

/// Hermes's question holds the agent until the operator answers in its
/// terminal; the record says so while it does.
#[test]
fn a_question_waits_until_its_answer_is_written() {
    let laid = Laid::new("state.sql");
    laid.gateway()
        .execute(
            "DELETE FROM messages WHERE session_id = ?1 AND id > 23",
            [PLAYED],
        )
        .unwrap();
    let asked = laid.label(PLAYED).unwrap();
    assert_eq!(
        asked.turns.as_ref().unwrap().waiting(),
        Some(Waiting::Question)
    );
    write(
        &laid.gateway(),
        PLAYED,
        "tool",
        r#"{"responses": []}"#,
        json!({"tool_call_id": "call_00340", "tool_name": "clarify"}),
    );
    let answered = laid.label_on(PLAYED, &asked).unwrap();
    assert_eq!(answered.turns.unwrap().waiting(), Some(Waiting::Nothing));
}

fn call<'a>(updates: &'a [Value], id: &str) -> (&'a Value, &'a Value) {
    let find = |kind: &str| {
        updates
            .iter()
            .rfind(|update| update["sessionUpdate"] == kind && update["toolCallId"] == id)
            .unwrap_or_else(|| panic!("no {kind} of {id}"))
    };
    (find("tool_call"), find("tool_call_update"))
}

#[test]
fn a_refused_command_a_question_and_a_delegation_are_drawn_as_their_rows_say() {
    let laid = Laid::new("state.sql");
    let updates = laid.updates(PLAYED);

    let (refused, result) = call(&updates, "call_00290");
    assert_eq!(refused["title"], "rm -rf ./build");
    assert_eq!(refused["kind"], "execute");
    assert_eq!(result["status"], "failed");
    let why = result["content"][0]["content"]["text"].as_str().unwrap();
    assert!(why.starts_with("BLOCKED: Command denied by user."), "{why}");

    let (asked, answer) = call(&updates, "call_00340");
    assert_eq!(
        asked["_meta"]["hide"]["question"],
        json!([{"text": "버튼은 어느 색으로 할까요?", "choices": ["파랑", "초록"]}])
    );
    assert_eq!(answer["_meta"]["hide"]["answers"], json!(["초록"]));

    let (delegated, _) = call(&updates, "call_00150");
    assert_eq!(
        delegated["title"],
        "Delegate: SUB app.js를 읽고 함수 이름을 적어라"
    );
    let text = serde_json::to_string(&updates).unwrap();
    assert!(
        !text.contains("ASYNC DELEGATION") && !text.contains("INTERNAL NOTIFICATION"),
        "what Hermes tells the model is not drawn"
    );
}

/// A notice Hermes writes names the work that ended by the id its start gave
/// (`submission_id`): a delegation with what its subagent handed back, a
/// command with its exit code. A command nobody asked to be told of has a
/// start and no end.
#[test]
fn background_work_ends_where_hermes_says_it_did() {
    let laid = Laid::new("state.sql");
    let marks = |id: &str, mark: &str| {
        laid.updates(id)
            .iter()
            .filter(|update| update["_meta"]["hide"].get(mark).is_some())
            .map(|update| {
                json!([
                    update["toolCallId"],
                    update["status"],
                    update["_meta"]["hide"][mark],
                    update["content"][0]["content"]["text"],
                ])
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        marks(PLAYED, "background_start"),
        [
            json!(["bg:deleg_9648ca35", null, {"kind": "subagent", "call": "call_00150"}, null]),
            json!(["bg:proc_be2b1e2c68f4", null, {"kind": "command", "call": "call_00360"}, null]),
        ]
    );
    assert_eq!(
        marks(PLAYED, "background_end"),
        [json!([
            "bg:deleg_9648ca35",
            "completed",
            {"kind": "subagent", "result": "ended",
             "description": "SUB app.js를 읽고 함수 이름을 적어라"},
            "greet, total"
        ])]
    );
    assert_eq!(
        marks(NEW, "background_end"),
        [json!([
            "bg:proc_08b5ec906bbf",
            "failed",
            {"kind": "command", "result": "failed", "exit_code": 3,
             "description": "sleep 5; echo built; exit 3"},
            null
        ])]
    );
}

/// The operator switched the model between two replies and the turn after
/// failed: Hermes counts its calls by model and names none beside a message,
/// so the session's model stands and no reply proves it.
#[test]
fn a_switched_model_is_named_and_not_proven_and_a_failed_turn_ends_in_an_error() {
    let laid = Laid::new("switched-and-failed.sql");
    let id = newest_session(&laid.database);
    let page = laid.page(&id).unwrap();
    assert_eq!(page.choice.model.as_deref(), Some("journey-model-2"));
    assert!(!page.replied.model.after);
    assert_eq!(page.choice.effort, None);
    let updates = json_of(&page);
    let last = updates.last().unwrap();
    assert_eq!(last["_meta"]["hide"]["turn_end"]["reason"], "error");
    let read = laid.label(&id).unwrap();
    assert_eq!(
        said(&read, LabelEventKind::Assistant),
        ["OK", "OK"],
        "the line Hermes wrote about the failure is not the agent's"
    );
}

/// A refusal for the account's money or a rate reads as a limit, by the words
/// Hermes keeps beside the turn, and any other as an error.
#[test]
fn a_turn_refused_for_a_limit_ends_in_one() {
    for (layer, code, reason) in [
        ("billing", "billing", "limit"),
        ("billing", "usage_window", "limit"),
        ("provider", "rate_limit", "limit"),
        ("provider", "overloaded", "error"),
    ] {
        let laid = Laid::new("state.sql");
        write(&laid.gateway(), PLAYED, "user", "해 줘", json!({}));
        write(
            &laid.gateway(),
            PLAYED,
            "assistant",
            "Your request was not processed.",
            json!({
                "display_kind": "failed_turn",
                "display_metadata": {"error": "HTTP 402", "error_surface": {"layer": layer, "code": code}},
            }),
        );
        let updates = json_of(&laid.page(PLAYED).unwrap());
        assert_eq!(
            updates.last().unwrap()["_meta"]["hide"]["turn_end"]["reason"],
            reason,
            "{code}"
        );
    }
}

/// What a session looks like to a screen that asks once a second.
#[test]
fn a_sessions_activity_moves_with_its_own_messages_alone() {
    let laid = Laid::new("state.sql");
    let look = |id: &str| laid.look(id);
    let before = look(PLAYED);
    assert_eq!(
        before.bytes, 36,
        "its newest message is 33, and Hermes changed one twice"
    );
    assert_eq!(before.modified_at_unix_ms, 1_798_269_484_996);
    let gateway = laid.gateway();
    write(&gateway, NEW, "user", "다른 창의 말", json!({}));
    assert_eq!(look(PLAYED), before);
    write(&gateway, PLAYED, "user", "이 창의 말", json!({}));
    assert!(look(PLAYED).wrote_since(before.mark()));
}

#[test]
fn a_pull_request_the_session_made_is_linked_to_it() {
    let laid = Laid::new("state.sql");
    let gateway = laid.gateway();
    write(
        &gateway,
        PLAYED,
        "assistant",
        "",
        json!({"tool_calls": terminal("call_pr", "gh pr create --fill")}),
    );
    write(
        &gateway,
        PLAYED,
        "tool",
        &json!({"output": "Creating pull request\n\nhttps://github.com/acme/app/pull/12",
            "exit_code": 0, "error": null})
        .to_string(),
        json!({"tool_call_id": "call_pr", "tool_name": "terminal"}),
    );
    drop(gateway);
    let answers = hide_session::links::read(
        &laid.accounts(),
        &[hide_session::links::ReadRequest {
            agent: Agent::Hermes,
            path: laid.database.join(PLAYED).to_str().unwrap().to_owned(),
            checkpoint: None,
        }],
    );
    let [answer] = answers.as_slice() else {
        panic!("one answer")
    };
    assert_eq!(answer.error, None);
    assert_eq!(answer.facts.session_id.as_deref(), Some(PLAYED));
    let [pull] = answer.facts.prs.as_slice() else {
        panic!("{:?}", answer.facts.prs)
    };
    assert_eq!((pull.repository.as_str(), pull.number), ("acme/app", 12));
    assert!(pull.made);
}

/// Hermes counts tokens as one running total per session and model: no
/// message holds a figure of its own, and nothing says which day a total's
/// parts fell on. That is why its calls are taken from its hook as they are
/// made (`usage::hermes`), and those made before are never counted.
#[test]
fn hermes_keeps_usage_as_totals_without_a_day() {
    let laid = Laid::new("state.sql");
    let database = laid.gateway();
    let counted: i64 = database
        .query_row(
            "SELECT count(*) FROM messages WHERE coalesce(token_count, 0) <> 0",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(counted, 0);
    let (rows, calls): (i64, i64) = database
        .query_row(
            "SELECT count(*), sum(api_call_count) FROM session_model_usage \
             WHERE session_id = ?1 AND task = ''",
            [PLAYED],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!((rows, calls), (1, 13), "thirteen calls in one row");
    let listed = hide_session::usage::list(&laid.accounts(), Agent::Hermes, 0).unwrap();
    assert!(listed.files.is_empty(), "{listed:?}");
}

#[test]
fn a_session_belongs_to_the_account_whose_database_keeps_it() {
    let laid = Laid::new("state.sql");
    let of = |id: &str| {
        session_account::read(
            &laid.accounts(),
            &SessionAccountRequest {
                agent: Agent::Hermes,
                reference_kind: "id".to_owned(),
                reference_value: id.to_owned(),
            },
        )
    };
    assert_eq!(of(PLAYED), Ok(AccountKey::Default));
    assert_eq!(
        of("local-none"),
        Err(ReadRefusal::from("session_file_missing"))
    );
}
