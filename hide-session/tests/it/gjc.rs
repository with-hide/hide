//! Gajae-Code's sessions (`gjc` 0.24.1): where they lie, a file that is
//! replaced with every record, and what is gjc's own in Pi's records
//! (`tests/fixtures/adapters/gjc-0.24.1/README.md`).

use std::fs;
use std::path::{Path, PathBuf};

use hide_session::label_transcript::{
    LabelEventKind, LabelTranscript, LabelTranscriptRequest, read,
};
use hide_session::thread::{read_thread, read_thread_from};
use hide_session::turns::TurnMark;
use hide_session::{Accounts, Agent, ConversationCursor, ReadRefusal, SessionReadScope, usage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub(crate) const ID: &str = "gjc-native-a";
/// The session of the shared task and of the one-word reply.
pub(crate) const TASK_ID: &str = "01a2bf6e-7ea2-7159-adc9-4f7617a6dcd6";

/// The folder gjc keeps the sessions of `cwd` in, by its own rule written
/// out apart from the reader's: `v2-` and the SHA-256 of the checkout's
/// identity as unpadded lowercase base32.
pub(crate) fn folder(home: &Path, cwd: &Path) -> PathBuf {
    let system = if cfg!(windows) { "win32" } else { "posix" };
    let path = hide_platform::fs::identity::volume_path(cwd).unwrap();
    let digest = Sha256::digest(format!(
        "gjc-managed-session-scope\0identity-v1\0{system}\0{}",
        path.to_str().unwrap()
    ));
    let bits: String = digest.iter().map(|byte| format!("{byte:08b}")).collect();
    let name: String = bits
        .as_bytes()
        .chunks(5)
        .map(|chunk| {
            let bits = format!("{:0<5}", std::str::from_utf8(chunk).unwrap());
            let at = usize::from_str_radix(&bits, 2).unwrap();
            char::from(b"abcdefghijklmnopqrstuvwxyz234567"[at])
        })
        .collect();
    home.join(".gjc/agent/sessions").join(format!("v2-{name}"))
}

pub(crate) struct Native {
    pub(crate) home: tempfile::TempDir,
    pub(crate) cwd: PathBuf,
    pub(crate) path: PathBuf,
    pub(crate) request: LabelTranscriptRequest,
}

impl Native {
    pub(crate) fn new() -> Self {
        Self::of("session.jsonl", ID)
    }

    fn of(fixture: &str, id: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let cwd = home.path().join("checkout");
        fs::create_dir(&cwd).unwrap();
        let cwd = hide_platform::fs::identity::canonical(cwd).unwrap();
        let path = folder(home.path(), &cwd).join("time_not-the-id.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = fs::read_to_string(crate::adapters::fixtures().join("gjc-0.24.1").join(fixture))
            .unwrap();
        let (header, rest) = text.split_once('\n').unwrap();
        let mut header: Value = serde_json::from_str(header).unwrap();
        header["cwd"] = json!(cwd);
        fs::write(&path, format!("{header}\n{rest}")).unwrap();
        let request = LabelTranscriptRequest {
            account: Default::default(),
            agent: Agent::Gjc,
            reference_kind: "id".to_owned(),
            reference_value: id.to_owned(),
            cwd: Some(cwd.display().to_string()),
            checkpoint: None,
            subagents: Default::default(),
            turns: None,
            tools: None,
        };
        Self {
            home,
            cwd,
            path,
            request,
        }
    }

    fn accounts(&self) -> Accounts {
        Accounts::new(self.home.path())
    }

    fn read(&self) -> Result<LabelTranscript, ReadRefusal> {
        read(&self.accounts(), &self.request)
    }

    /// Adds records as gjc does: a new file with all of them in the old
    /// one's place.
    fn add(&self, records: &[Value]) {
        let mut text = fs::read_to_string(&self.path).unwrap();
        for record in records {
            text.push_str(&format!("{record}\n"));
        }
        self.replace(&text);
    }

    fn replace(&self, text: &str) {
        let next = self.path.with_extension("next");
        fs::write(&next, text).unwrap();
        fs::rename(&next, &self.path).unwrap();
    }

    /// The thread's newest page, or the one from `place` on (`newer`) or
    /// before it.
    fn thread(
        &self,
        place: Option<&hide_session::thread::ThreadCursor>,
        newer: bool,
    ) -> Result<hide_session::thread::ThreadPage, ReadRefusal> {
        let accounts = self.accounts();
        let scope = SessionReadScope {
            id: ID.to_owned(),
            cwd: self.cwd.display().to_string(),
        };
        match (place, newer) {
            (Some(from), true) => {
                read_thread_from(&accounts, Agent::Gjc, Some(&self.path), &scope, from)
            }
            (place, _) => read_thread(&accounts, Agent::Gjc, Some(&self.path), &scope, place),
        }
    }
}

fn said(role: &str, text: &str, more: Value) -> Value {
    let mut record = json!({"type":"message","id":"b0000001","parentId":"a000000b",
        "timestamp":"2026-10-03T01:03:00.000Z",
        "message":{"role":role,"content":[{"type":"text","text":text}]}});
    for (key, value) in more.as_object().unwrap() {
        record["message"][key] = value.clone();
    }
    record
}

#[test]
fn a_gjc_session_holds_the_shared_conversation_and_the_operators_title() {
    let native = Native::new();
    let transcript = native.read().unwrap();
    assert_eq!(
        transcript.custom_title.as_deref(),
        Some("요청 보기 만들기"),
        "a later record names the title; the header's stays as it was"
    );
    let people: Vec<_> = transcript
        .events
        .iter()
        .filter(|event| event.kind == LabelEventKind::Human)
        .collect();
    assert_eq!(people.len(), 3);
    assert_eq!(people[0].text, "요청 보기를 만들어줘\n긴 요청의 둘째 줄");
    assert_eq!(people[1].sender.as_deref(), Some("ci-lead"));
    assert_eq!((people[2].text.as_str(), people[2].images), ("", 1));
    assert_eq!(transcript.confirmed.native_session_id.as_deref(), Some(ID));
    // Another checkout's folder, and a session of another id, prove nothing.
    let mut other = native.request.clone();
    let elsewhere = native.home.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    other.cwd = Some(elsewhere.display().to_string());
    assert!(read(&native.accounts(), &other).is_err());
    other = native.request.clone();
    other.reference_value = "not-the-id".to_owned();
    assert_eq!(
        read(&native.accounts(), &other).unwrap_err(),
        ReadRefusal::Refused("session_file_missing".into())
    );
}

/// gjc 0.24.1 on macOS gave its session file a new inode with every record
/// (four in one turn of two calls). Every reader goes on from where it was,
/// and a page asked before the change stays good.
#[test]
fn a_reader_goes_on_through_a_file_replaced_with_every_record() {
    let mut native = Native::new();
    let first = native.read().unwrap();
    let mut cursor = ConversationCursor::new();
    let before = cursor.read(Agent::Gjc, &native.path).unwrap().events.len();
    assert!(before > 0);
    let scope = SessionReadScope {
        id: ID.to_owned(),
        cwd: native.cwd.display().to_string(),
    };
    let accounts = native.accounts();
    let page = read_thread(&accounts, Agent::Gjc, Some(&native.path), &scope, None).unwrap();

    native.add(&[
        said("user", "one more thing", json!({"attribution":"user"})),
        said("assistant", "done", json!({"stopReason":"stop"})),
    ]);

    let more = cursor.read(Agent::Gjc, &native.path).unwrap();
    assert_eq!(more.events.len(), 2, "only what was added");
    assert_eq!(more.rescan_reason, None);
    let later =
        read_thread_from(&accounts, Agent::Gjc, Some(&native.path), &scope, &page.end).unwrap();
    assert_eq!(later.updates.len(), 2, "only what was added");

    native.request.checkpoint = Some(first.checkpoint);
    let next = native.read().unwrap();
    assert_eq!(next.rescanned, None);
    assert_eq!(
        next.events
            .iter()
            .filter(|event| event.kind == LabelEventKind::Human)
            .map(|event| event.text.as_str())
            .collect::<Vec<_>>(),
        ["one more thing"]
    );
}

/// A file written anew whole, by a moved session (another header) or with
/// other records under the same header, is read from its start.
#[test]
fn a_file_written_anew_is_read_from_its_start() {
    let native = Native::new();
    let text = fs::read_to_string(&native.path).unwrap();
    let whole = |cursor: &mut ConversationCursor| {
        let read = cursor.read(Agent::Gjc, &native.path).unwrap();
        (read.events.len(), read.rescan_reason.is_some())
    };
    let mut cursor = ConversationCursor::new();
    let (events, _) = whole(&mut cursor);
    native.replace(&text.replacen("the header's own", "a header's other", 1));
    assert_eq!(whole(&mut cursor), (events, true));
    let longer = text.replacen("요청 보기를 만들어줘", "요청 보기를 모두 다시 만들어줘", 1);
    native.replace(&longer.replacen("the header's own", "a header's other", 1));
    assert_eq!(whole(&mut cursor), (events, true));
}

/// What gjc asks of the model itself, a goal's next step or a subagent's
/// task, is written as a user's message of the agent's.
/// The file under its header is another's though every length and boundary is
/// the same: what stood before the reader's place tells it.
#[test]
fn a_file_rewritten_under_its_header_is_read_from_its_start() {
    let said_at = |text: &str| said("user", text, json!({"attribution":"user"}));
    let end = "the end".to_owned();
    // The text of the last record, what is there instead, and what is added.
    for (before, after, added) in [
        ("first words", "other words", Some("one more")),
        ("first words", "other words", None),
        // Cut short, then grown past where it was.
        (
            "first words",
            "x",
            Some("a much longer record than the one before it"),
        ),
    ] {
        let mut native = Native::new();
        let base = fs::read_to_string(&native.path).unwrap();
        native.add(&[said_at(before)]);
        let first = native.read().unwrap();
        let scope = SessionReadScope {
            id: ID.to_owned(),
            cwd: native.cwd.display().to_string(),
        };
        let page = |from: Option<&hide_session::thread::ThreadCursor>, newer: bool| {
            let accounts = native.accounts();
            match (from, newer) {
                (Some(from), true) => {
                    read_thread_from(&accounts, Agent::Gjc, Some(&native.path), &scope, from)
                }
                (from, _) => read_thread(&accounts, Agent::Gjc, Some(&native.path), &scope, from),
            }
        };
        let drawn = page(None, false).unwrap();
        let mut text = format!("{base}{}\n", said_at(after));
        if let Some(record) = added {
            text.push_str(&format!("{}\n", said_at(record)));
        }
        text.push_str(&format!("{}\n", said_at(&end)));
        native.replace(&text);

        assert_eq!(
            page(Some(&drawn.end), true).unwrap_err(),
            ReadRefusal::Refused("thread_cursor_stale".into())
        );
        assert_eq!(
            page(Some(&drawn.end), false).unwrap_err(),
            ReadRefusal::Refused("thread_cursor_stale".into())
        );

        native.request.checkpoint = Some(first.checkpoint);
        let again = native.read().unwrap();
        let words = format!("{:?}", again.events);
        assert!(again.rescanned.is_some(), "{before} -> {after}: {words}");
        assert!(words.contains(after) && words.contains(&end), "{words}");
    }
}

/// A new file in the old one's place may hold less than a reader has read:
/// its place is then past the file's end, or inside what is there now. Every
/// reader that kept a place reads the file anew, and none says the file
/// cannot be read: an open conversation follows it, and the newest page holds
/// only what is left.
#[test]
fn a_file_shorter_than_a_readers_place_is_read_anew_by_every_reader() {
    let first = said("user", "first words", json!({"attribution":"user"}));
    let second = said(
        "assistant",
        "second words",
        json!({"model":"native-model","usage":{"input":10,"output":20},"stopReason":"stop"}),
    );
    // What is put in the file's place, and whether the newest page then holds
    // the first of the two messages; the second is in none.
    type Shorter = fn(&str, &str) -> String;
    let shapes: [(&str, Shorter, bool); 3] = [
        (
            "its last message gone",
            |base, first| format!("{base}{first}\n"),
            true,
        ),
        (
            "cut inside a record",
            |base, first| format!("{base}{}", &first[..first.len() / 2]),
            false,
        ),
        (
            "its header alone",
            |base, _| base.split_inclusive('\n').next().unwrap().to_owned(),
            false,
        ),
    ];
    for (shape, shorter, keeps_first) in shapes {
        let mut native = Native::new();
        let base = fs::read_to_string(&native.path).unwrap();
        native.add(&[first.clone(), second.clone()]);
        let places = Places::of(&native);

        native.replace(&shorter(&base, &first.to_string()));

        for older in [false, true] {
            assert_eq!(
                places.page(&native, older).unwrap_err(),
                ReadRefusal::Refused("thread_cursor_stale".into()),
                "{shape}, older {older}"
            );
        }
        let page = places.newest(&native).unwrap();
        let words = format!("{:?}", page.updates);
        assert_eq!(
            (
                words.contains("first words"),
                words.contains("second words")
            ),
            (keeps_first, false),
            "{shape}: {words}"
        );
        // The page's own end is a place in the file that stands.
        let on = Places {
            drawn: page,
            ..places.clone()
        };
        assert!(on.page(&native, false).unwrap().updates.is_empty());

        let Places { cursor, usage, .. } = places.clone();
        let mut cursor = ConversationCursor::restore(cursor);
        let anew = cursor.read(Agent::Gjc, &native.path).unwrap();
        let whole = ConversationCursor::new()
            .read(Agent::Gjc, &native.path)
            .unwrap();
        assert!(anew.rescan_reason.is_some(), "{shape}");
        assert_eq!(anew.events, whole.events, "{shape}");

        native.request.checkpoint = Some(places.label.clone());
        let again = native.read().unwrap();
        assert!(again.rescanned.is_some(), "{shape}");
        assert!(!format!("{:?}", again.events).contains("second words"));

        let accounts = native.accounts();
        let recounted = usage::read(&accounts, Agent::Gjc, &native.path, Some(usage)).unwrap();
        let counted = usage::read(&accounts, Agent::Gjc, &native.path, None).unwrap();
        assert!(recounted.rescanned, "{shape}");
        assert_eq!(keys(&recounted), keys(&counted), "{shape}");
        assert!(keys(&counted).len() < places.calls, "{shape}");
    }
}

/// A file with no header left names no session. The pane's readers refuse it
/// as not that session's file before any place is asked, as they do a
/// stranger's file there, and a reader by path alone reads it anew.
#[test]
fn a_file_cut_to_nothing_is_no_file_of_the_session() {
    let native = Native::new();
    native.add(&[said(
        "assistant",
        "second words",
        json!({"model":"native-model","usage":{"input":10,"output":20},"stopReason":"stop"}),
    )]);
    let places = Places::of(&native);
    native.replace("");
    let unproven = ReadRefusal::Refused("label_session_metadata_unconfirmed".into());
    assert_eq!(places.page(&native, false).unwrap_err(), unproven);
    assert_eq!(places.page(&native, true).unwrap_err(), unproven);
    assert_eq!(places.newest(&native).unwrap_err(), unproven);
    let mut cursor = ConversationCursor::restore(places.cursor.clone());
    let anew = cursor.read(Agent::Gjc, &native.path).unwrap();
    assert!(anew.rescan_reason.is_some() && anew.events.is_empty());
    let recounted = usage::read(
        &native.accounts(),
        Agent::Gjc,
        &native.path,
        Some(places.usage.clone()),
    )
    .unwrap();
    assert!(recounted.rescanned && recounted.events.is_empty());
}

fn keys(step: &usage::Step) -> Vec<&str> {
    step.events.iter().map(|event| event.key.as_str()).collect()
}

/// The place each reader keeps of a session, taken at the end of its file.
#[derive(Clone)]
struct Places {
    /// The thread's newest page, whose `end` both directions are asked from.
    drawn: hide_session::thread::ThreadPage,
    cursor: hide_session::ConversationCheckpoint,
    label: hide_session::ConversationCheckpoint,
    usage: usage::Checkpoint,
    /// How many model calls the file held.
    calls: usize,
}

impl Places {
    fn of(native: &Native) -> Self {
        let mut cursor = ConversationCursor::new();
        cursor.read(Agent::Gjc, &native.path).unwrap();
        let counted = usage::read(&native.accounts(), Agent::Gjc, &native.path, None).unwrap();
        assert!(!counted.has_more && !counted.events.is_empty());
        Self {
            drawn: native.thread(None, false).unwrap(),
            cursor: cursor.checkpoint(),
            label: native.read().unwrap().checkpoint,
            calls: counted.events.len(),
            usage: counted.checkpoint,
        }
    }

    /// The page after the kept end, or with `older` the one before it.
    fn page(
        &self,
        native: &Native,
        older: bool,
    ) -> Result<hide_session::thread::ThreadPage, ReadRefusal> {
        native.thread(Some(&self.drawn.end), !older)
    }

    fn newest(&self, native: &Native) -> Result<hide_session::thread::ThreadPage, ReadRefusal> {
        native.thread(None, false)
    }
}

/// A record read before its newline came is held; its bytes count too.
#[test]
fn a_record_half_written_is_read_on_only_from_the_same_bytes() {
    let whole = said("user", "half of it", json!({"attribution":"user"})).to_string();
    let (half, rest) = whole.split_at(whole.len() / 2);
    let other = half.replace("b0000001", "b0000009");
    for (kept, same) in [(half, true), (other.as_str(), false)] {
        let native = Native::new();
        let base = fs::read_to_string(&native.path).unwrap();
        native.replace(&format!("{base}{half}"));
        let mut cursor = ConversationCursor::new();
        cursor.read(Agent::Gjc, &native.path).unwrap();
        native.replace(&format!("{base}{kept}{rest}\n"));
        let read = cursor.read(Agent::Gjc, &native.path).unwrap();
        assert_eq!(read.rescan_reason.is_none(), same, "{kept}");
    }
}

#[test]
fn a_prompt_of_the_programs_own_is_not_the_operators() {
    let native = Native::new();
    let people = |transcript: LabelTranscript| {
        transcript
            .events
            .iter()
            .filter(|event| event.kind == LabelEventKind::Human)
            .count()
    };
    let before = people(native.read().unwrap());
    native.add(&[said(
        "user",
        "Continue the goal.",
        json!({"attribution":"agent"}),
    )]);
    assert_eq!(people(native.read().unwrap()), before);
}

#[test]
fn a_cleared_context_is_a_reset_and_hides_message_is_what_the_model_was_given() {
    let native = Native::of("cleared.jsonl", "01a2bf4c-676b-7427-98bd-2182bda487f9");
    let parsed = hide_session::parse_events(Agent::Gjc, &fs::read_to_string(&native.path).unwrap());
    assert_eq!(
        parsed
            .events
            .iter()
            .filter(|event| event.context_reset)
            .count(),
        1
    );
    let given: Vec<_> = parsed
        .events
        .iter()
        .filter(|event| event.is_provider_injected())
        .collect();
    assert_eq!(given.len(), 1);
    assert_eq!(
        given[0].text,
        "<system-reminder>Hide guidance</system-reminder>"
    );
}

#[test]
fn a_rename_and_a_stopped_turn_read_as_gjc_wrote_them() {
    let of = |name: &str| {
        let path = crate::adapters::fixtures().join("gjc-0.24.1").join(name);
        hide_session::parse_events(Agent::Gjc, &fs::read_to_string(path).unwrap())
    };
    let renamed = of("renamed.jsonl");
    assert_eq!(
        renamed.custom_title.as_deref(),
        Some("Third longer name here for size")
    );
    assert_eq!(renamed.title.as_deref(), Some(""));
    let stopped = of("aborted.jsonl");
    assert_eq!(
        stopped.turn_marks.last().map(|(_, mark)| mark.clone()),
        Some(TurnMark::Interrupted)
    );
    let asked = of("question.jsonl");
    let marks: Vec<_> = asked
        .turn_marks
        .iter()
        .filter(|(_, mark)| matches!(mark, TurnMark::Tools(_)))
        .collect();
    // The question and its answer, beside the result of the call that turned
    // the tool on.
    assert_eq!(marks.len(), 3, "{marks:?}");
}

/// gjc's `ask` marks a question of several answers `multi`. Its dialog then
/// takes a choice as a toggle, so such a question is never answered by a pick.
#[test]
fn a_question_of_several_answers_is_not_one_pick() {
    for (multi, one_pick) in [(false, true), (true, false)] {
        let native = Native::new();
        native.add(&[
            said("user", "which?", json!({"attribution":"user"})),
            json!({"type":"message","id":"b0000002","parentId":"b0000001",
                "timestamp":"2026-10-03T01:03:01.000Z",
                "message":{"role":"assistant","stopReason":"toolUse","content":[
                    {"type":"toolCall","name":"ask","id":"q-1","arguments":{"questions":[
                        {"id":"c","question":"Which colors?","multi":multi,
                         "options":[{"label":"Red"},{"label":"Blue"}]}]}}]}}),
        ]);
        let turns = native.read().unwrap().turns.unwrap();
        let content = turns.user_turn().unwrap().content.unwrap();
        assert_eq!(content.choices(), ["Red", "Blue"]);
        assert_eq!(content.pick_one(), one_pick, "multi: {multi}");
    }
}

/// Two subagents of one `task` call, handed over in one message whose text
/// gjc writes as entities.
#[test]
fn gjc_draws_the_start_and_the_end_of_each_subagent() {
    let id = "01a2bf49-7641-771b-af8b-fd07eca9056d";
    let native = Native::of("subagents.jsonl", id);
    let scope = SessionReadScope {
        id: id.to_owned(),
        cwd: native.cwd.display().to_string(),
    };
    let page = read_thread(
        &native.accounts(),
        Agent::Gjc,
        Some(&native.path),
        &scope,
        None,
    )
    .unwrap();
    let marked = |mark: &str| -> Vec<Value> {
        page.updates
            .iter()
            .map(|update| serde_json::to_value(update).unwrap())
            .filter(|update| update["_meta"]["hide"].get(mark).is_some())
            .map(|update| json!([update["toolCallId"], update["_meta"]["hide"][mark]]))
            .collect()
    };
    let start = json!({"kind": "subagent", "call": "call_24_0"});
    assert_eq!(
        marked("background_start"),
        [json!(["bg:0-Alpha", start]), json!(["bg:1-Beta", start]),]
    );
    let end = |label: &str, ms: u64| json!({"kind": "subagent", "result": "ended", "duration_ms": ms, "description": label});
    assert_eq!(
        marked("background_end"),
        [
            json!(["bg:0-Alpha", end("0-Alpha", 3_088)]),
            json!(["bg:1-Beta", end("1-Beta", 3_094)]),
        ]
    );
}
