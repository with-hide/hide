use super::*;
use crate::model::{DeskReplyState, DeskTurnLine};

fn user(id: u64, text: &str, at_ms: u64) -> DeskItem {
    DeskItem::User {
        id,
        text: text.into(),
        at_ms,
        mentions: Vec::new(),
        attachments: Vec::new(),
        author: Default::default(),
        intent: None,
        spoken: false,
        call: None,
    }
}

#[test]
fn local_program_authors_survive_saved_posts_answers_and_queued_replies() {
    let writer = ThreadOpener::Operator {
        from: Some("Muse".into()),
    };
    let expected = serde_json::json!({"kind": "operator", "from": "Muse"});
    let mut post = user(1, "post", 1);
    let DeskItem::User { author, .. } = &mut post else {
        unreachable!()
    };
    *author = writer.clone();
    let mut waiting = queued(2, "reply");
    waiting.author = writer.clone();
    let answer = crate::model::DeskAskAnswer {
        choice: None,
        text: "yes".into(),
        at_ms: 2,
        message: 2,
        author: writer.clone(),
    };
    for item in [
        serde_json::to_value(post).unwrap(),
        serde_json::to_value(waiting).unwrap(),
        serde_json::to_value(answer).unwrap(),
    ] {
        assert_eq!(item["author"], expected);
        assert_eq!(
            serde_json::from_value::<ThreadOpener>(item["author"].clone()).unwrap(),
            writer
        );
    }
    let plain = serde_json::to_value(user(3, "plain", 3)).unwrap();
    assert!(plain.get("author").is_none());
    assert!(writer.is_operator());
    assert!(!writer.same_writer(&ThreadOpener::default()));
}

fn reply(id: u64, text: &str, lines: Vec<DeskTurnLine>) -> DeskItem {
    DeskItem::Reply {
        end: None,
        id,
        agent: AdapterId::CODEX,
        text: text.into(),
        at_ms: 100 + id,
        state: DeskReplyState::Done,
        thought_ms: None,
        lines,
        lines_cut: 0,
        compactions: Vec::new(),
        wake: false,
        steps: crate::model::OldSteps,
        mentions: Vec::new(),
        missions: Vec::new(),
        automations: Vec::new(),
        files: Vec::new(),
        automation_drafts: Vec::new(),
        told_threads: Vec::new(),
        changed_automations: Vec::new(),
        bot: None,
    }
}

fn queued(id: u64, text: &str) -> DeskQueuedMessage {
    DeskQueuedMessage {
        id,
        text: text.into(),
        at_ms: 500,
        mentions: Vec::new(),
        attachments: Vec::new(),
        once: false,
        to_agent: None,
        author: Default::default(),
        intent: None,
        hotkey: None,
        turn: None,
        spoken: false,
        call: None,
        placed: false,
        handing: false,
    }
}

/// A state folder whose `desk.json` an earlier Desk wrote: one
/// conversation of two turns and a session card, one message waiting, and
/// the agent switch Desk then kept (D-21), with the old store's raw bytes.
fn earlier_desk(root: &Path) -> (PathBuf, PathBuf, Vec<u8>) {
    let desk = root.join("desk");
    std::fs::create_dir_all(&desk).unwrap();
    let mut stored = Stored::default();
    stored.selection.agent = Some(AdapterId::CLAUDE);
    stored.settings.enabled = true;
    stored.settings.threads_cap = Some(3);
    for item in [
        user(1, "로그인 폴더 정리해줘", 10),
        reply(
            2,
            "세션을 띄웠어요",
            vec![DeskTurnLine::Item { at: 0, id: 3 }],
        ),
        DeskItem::Job {
            id: 3,
            job_id: "intent-a".into(),
        },
        user(4, "고마워", 20),
        reply(5, "", vec![DeskTurnLine::Item { at: 0, id: 3 }]),
    ] {
        stored.conversation.items.push(item);
    }
    stored.conversation.next_id = 6;
    stored.conversation.generation = 2;
    stored.queued.push(queued(6, "하나 더"));
    stored.queued_paused = true;
    stored
        .sessions
        .push((AdapterId::CLAUDE, "acp-session-1".into()));
    let mut value: serde_json::Value =
        serde_json::from_slice(&super::super::encode(&stored).unwrap()).unwrap();
    value["conversation"]["items"]
        .as_array_mut()
        .unwrap()
        .insert(
            2,
            serde_json::json!({"kind": "switch", "id": 9, "from": null, "to": "claude", "carried": "all"}),
        );
    let bytes = serde_json::to_vec(&value).unwrap();
    let file = desk.join("desk.json");
    std::fs::write(&file, &bytes).unwrap();
    (desk.join("threads"), file, bytes)
}

fn start(threads: &Path, file: &Path) -> (ThreadsRestored, Stored) {
    let mut stored = super::super::DeskStore::new(file.to_owned()).restore();
    let restored = restore(
        threads,
        file,
        &backup_of(file),
        &mut stored,
        None,
        &mut LeftRooms::default(),
    );
    (restored, stored)
}

fn backup_of(file: &Path) -> PathBuf {
    file.with_file_name("desk.json.pre-threads.bak")
}

#[test]
fn an_earlier_conversation_becomes_thread_1_with_one_owner_only_copy_and_its_mark() {
    let root = tempfile::tempdir().unwrap();
    let (threads, file, before) = earlier_desk(root.path());
    let (restored, stored) = start(&threads, &file);

    assert!(restored.unreadable.is_none());
    let index = &restored.index;
    assert_eq!(index.next_number, 2, "the next post is thread 2");
    assert_eq!(index.lines.len(), 1);
    let line = &index.lines[0];
    assert_eq!((line.number, line.text.as_str()), (1, EARLIER_TITLE));
    assert_eq!(line.agent, Some(AdapterId::CLAUDE), "the agent Desk chose");
    assert_eq!(line.session.as_deref(), Some("acp-session-1"));
    assert_eq!(line.replies, 4, "every message and reply is a reply");
    assert_eq!(line.last_reply, Some(5));
    assert!(!line.unread(), "an upgrade lights no dot");
    assert_eq!((line.queued, line.paused), (1, true));
    assert_eq!(
        line.spawned
            .iter()
            .map(|spawned| spawned.intent.as_str())
            .collect::<Vec<_>>(),
        ["intent-a"],
        "its session card stays a tab"
    );
    assert_eq!(
        line.preview,
        Some(ThreadPreview::Job {
            job_id: "intent-a".into()
        }),
        "a reply with no words previews its session card"
    );

    // Its body waits on a message, so it is in memory; the switch is gone.
    let body = &restored.bodies[&1];
    let ids: Vec<u64> = body.conversation.items.iter().map(DeskItem::id).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5], "the agent switch is read and dropped");
    assert_eq!(body.queued.len(), 1);
    assert_eq!(read_body(&threads, 1).unwrap().as_ref(), Some(body));

    // desk.json keeps its settings and loses only what moved.
    assert!(stored.conversation.items.is_empty() && stored.queued.is_empty());
    assert_eq!(stored.settings.threads_cap, Some(3));
    let written = super::super::DeskStore::new(file.clone()).restore();
    assert_eq!(written.settings, stored.settings);
    assert!(written.conversation.items.is_empty() && written.sessions.is_empty());

    // The copy is the file as the earlier Desk left it, the owner's alone.
    let backup = backup_of(&file);
    assert_eq!(std::fs::read(&backup).unwrap(), before);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&backup).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "only its owner reads the copy");
    }
}

#[test]
fn a_second_start_moves_nothing_again_and_keeps_the_first_copy() {
    let root = tempfile::tempdir().unwrap();
    let (threads, file, before) = earlier_desk(root.path());
    let (first, _) = start(&threads, &file);
    let (second, _) = start(&threads, &file);
    assert_eq!(second.index, first.index, "one 이전 대화, as it was");
    assert_eq!(std::fs::read(backup_of(&file)).unwrap(), before);
}

#[test]
fn a_start_that_ended_before_desk_json_was_written_moves_nothing_twice() {
    let root = tempfile::tempdir().unwrap();
    let (threads, file, before) = earlier_desk(root.path());
    let (first, _) = start(&threads, &file);
    // The process ended after the index's write and before desk.json's.
    std::fs::write(&file, &before).unwrap();
    let (second, stored) = start(&threads, &file);
    assert_eq!(second.index, first.index, "no second thread");
    assert!(
        stored.conversation.items.is_empty(),
        "desk.json is written again"
    );
    let written = super::super::DeskStore::new(file.clone()).restore();
    assert!(written.conversation.items.is_empty());
}

#[test]
fn what_an_older_hide_wrote_after_a_downgrade_becomes_one_more_thread() {
    let root = tempfile::tempdir().unwrap();
    let (threads, file, _) = earlier_desk(root.path());
    start(&threads, &file);

    // An older Hide reads the new desk.json, talks, and saves it again.
    let mut older = super::super::DeskStore::new(file.clone()).restore();
    older
        .conversation
        .items
        .push(user(1, "옛 Hide에서 한 말", 900));
    older.conversation.next_id = 1;
    std::fs::write(&file, super::super::encode(&older).unwrap()).unwrap();

    let (upgraded, stored) = start(&threads, &file);
    let numbers: Vec<u64> = upgraded
        .index
        .lines
        .iter()
        .map(|line| line.number)
        .collect();
    assert_eq!(
        numbers,
        [1, 2],
        "thread 1 stays one, the new words are thread 2"
    );
    assert_eq!(upgraded.index.next_number, 3);
    let body = read_body(&threads, 2).unwrap().unwrap();
    assert_eq!(body.conversation.items.len(), 1);
    assert!(stored.conversation.items.is_empty());
    let (again, _) = start(&threads, &file);
    assert_eq!(again.index, upgraded.index, "and moves nothing twice");
}

/// Review round 2, O2: a conversation an older Hide wrote after a
/// downgrade with the same size and ids as the one that moved, but newer
/// words, is one more thread, not taken for the moved one and wiped; a mark
/// written before the mark kept the time still reads.
#[test]
fn a_same_size_conversation_with_newer_words_is_one_more_thread() {
    let root = tempfile::tempdir().unwrap();
    let (threads, file, before) = earlier_desk(root.path());
    start(&threads, &file);
    let mut older: serde_json::Value = serde_json::from_slice(&before).unwrap();
    older["conversation"]["items"][0]["text"] = "옛 Hide에서 다시 한 말".into();
    older["conversation"]["items"][0]["at_ms"] = 5000.into();
    std::fs::write(&file, serde_json::to_vec(&older).unwrap()).unwrap();

    let (upgraded, _) = start(&threads, &file);
    let numbers: Vec<u64> = upgraded
        .index
        .lines
        .iter()
        .map(|line| line.number)
        .collect();
    assert_eq!(numbers, [1, 2]);
    let mark: ThreadsMigrated = serde_json::from_value(serde_json::json!({
        "generation": 2, "next_id": 6, "items": 5, "queued": [6],
    }))
    .unwrap();
    assert_eq!(mark.newest_item_ms, 0);
}

#[test]
fn an_older_hide_reads_the_desk_json_this_build_writes() {
    // The fields Desk before threads requires, with no default of theirs.
    #[derive(Deserialize)]
    #[allow(dead_code)]
    struct OlderConversation {
        generation: u64,
        items: Vec<serde_json::Value>,
        dropped: u64,
        next_id: u64,
    }
    // Its settings: both caps required, 1..8 (mission-135).
    #[derive(Deserialize)]
    #[allow(dead_code)]
    struct OlderSettings {
        #[serde(default)]
        enabled: bool,
        default_agent: Option<AdapterId>,
        location: crate::model::DeskLocation,
        cap: u8,
        threads_cap: u8,
    }
    #[derive(Deserialize)]
    #[allow(dead_code)]
    struct OlderStored {
        schema_version: u32,
        selection: crate::model::DeskSelection,
        settings: OlderSettings,
        conversation: OlderConversation,
        sessions: Vec<(AdapterId, String)>,
        choices: Vec<serde_json::Value>,
    }
    let root = tempfile::tempdir().unwrap();
    let (threads, file, _) = earlier_desk(root.path());
    start(&threads, &file);
    let older: OlderStored = serde_json::from_slice(&std::fs::read(&file).unwrap())
        .expect("an older Hide reads the store and its settings");
    assert_eq!((older.settings.cap, older.settings.threads_cap), (8, 3));
    assert!(older.settings.enabled);
}

#[test]
fn an_index_this_build_cannot_read_moves_nothing_and_writes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let (threads, file, before) = earlier_desk(root.path());
    std::fs::create_dir_all(&threads).unwrap();
    let index = hide_kit::layout::desk_threads_index(&threads);
    std::fs::write(&index, br#"{"schema_version": 2, "next_number": 9}"#).unwrap();
    let (restored, stored) = start(&threads, &file);
    assert!(restored.unreadable.is_some(), "posts are refused");
    assert!(restored.index.lines.is_empty());
    assert_eq!(stored.conversation.items.len(), 5, "nothing moved");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert!(!backup_of(&file).exists());
}

/// mission-164: a thread's agent is a definition file's id, read after this
/// index and maybe gone by the next start. A line naming a kind this build
/// lists no agent for reads beside the others and is written back naming
/// it, where one kind this build did not know used to fail the whole index.
#[test]
fn a_line_naming_a_kind_no_agent_is_listed_for_reads_and_writes_back_as_written() {
    let goose = AdapterId::named("goose").expect("a well-formed kind");
    assert!(!goose.listed());
    let mut index = ThreadIndex::default();
    for (number, text) in [(1, "kept"), (2, "theirs")] {
        let mut line = ThreadLine::new(number, Some(AdapterId::CLAUDE), text, &[]);
        line.number = number;
        index.lines.push(line);
    }
    index.next_number = 3;
    let mut value: serde_json::Value =
        serde_json::from_slice(&encode(&ThreadFile::index(index)).unwrap()).unwrap();
    value["lines"][1]["agent"] = "goose".into();

    let read: ThreadIndex = decode(&serde_json::to_vec(&value).unwrap()).expect("the index reads");
    let agents: Vec<_> = read.lines.iter().map(|line| line.agent).collect();
    assert_eq!(agents, [Some(AdapterId::CLAUDE), Some(goose)]);

    let written: serde_json::Value =
        serde_json::from_slice(&encode(&ThreadFile::index(read)).unwrap()).unwrap();
    assert_eq!(written["lines"][0]["agent"], "claude");
    assert_eq!(written["lines"][1]["agent"], "goose");
}

/// Review round 1 of mission-164: a text that is no kind at all (a later
/// build's rule for an id, a hand edit) costs a line only its agent, where
/// read as a kind it failed the whole index and every thread with it.
#[test]
fn a_line_naming_a_text_that_is_no_kind_keeps_everything_but_its_agent() {
    assert!(AdapterId::named("Open Code!").is_none());
    let mut index = ThreadIndex::default();
    for (number, text) in [(1, "kept"), (2, "theirs")] {
        let mut line = ThreadLine::new(number, Some(AdapterId::CLAUDE), text, &[]);
        line.number = number;
        index.lines.push(line);
    }
    index.next_number = 3;
    let mut value: serde_json::Value =
        serde_json::from_slice(&encode(&ThreadFile::index(index)).unwrap()).unwrap();
    value["lines"][1]["agent"] = "Open Code!".into();

    let read: ThreadIndex = decode(&serde_json::to_vec(&value).unwrap()).expect("the index reads");
    let lines: Vec<_> = read
        .lines
        .iter()
        .map(|line| (line.number, line.agent))
        .collect();
    assert_eq!(lines, [(1, Some(AdapterId::CLAUDE)), (2, None)]);
}

#[test]
fn a_thread_file_no_line_names_is_removed_at_the_start() {
    let root = tempfile::tempdir().unwrap();
    let (threads, file, _) = earlier_desk(root.path());
    start(&threads, &file);
    let orphan = hide_kit::layout::desk_thread_file(&threads, 7);
    std::fs::copy(hide_kit::layout::desk_thread_file(&threads, 1), &orphan).unwrap();
    let restored = crate::desk::restore(root.path());
    assert!(restored.threads_restored.unreadable.is_none());
    assert!(!orphan.exists());
    assert!(hide_kit::layout::desk_thread_file(&threads, 1).exists());
}

#[test]
fn a_new_folder_with_no_conversation_is_empty_and_writes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let threads = root.path().join("desk/threads");
    let file = root.path().join("desk/desk.json");
    let mut stored = Stored::default();
    let restored = restore(
        &threads,
        &file,
        &backup_of(&file),
        &mut stored,
        None,
        &mut LeftRooms::default(),
    );
    assert_eq!(restored.index, ThreadIndex::default());
    assert!(!threads.exists() && !file.exists());
}

/// Review O6, D-28: a thread keeps at most [`MAX_SPAWNED`] sessions; past
/// it the oldest that holds no place leaves, and while every one still
/// holds one none does.
#[test]
fn past_the_spawned_cap_the_oldest_session_without_a_place_leaves() {
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "글", &[]);
    for at in 0..MAX_SPAWNED as u64 {
        line.add_spawned(&format!("i{at}"), at, |_| true);
    }
    line.add_spawned("i0", 99, |_| false);
    assert_eq!(line.spawned.len(), MAX_SPAWNED, "a session joins once");

    line.add_spawned("busy", 100, |_| true);
    assert_eq!(
        line.spawned.len(),
        MAX_SPAWNED + 1,
        "every one holds a place"
    );

    line.add_spawned("next", 101, |intent| intent != "i1");
    assert_eq!(line.spawned.len(), MAX_SPAWNED + 1);
    let intents: Vec<&str> = line
        .spawned
        .iter()
        .map(|spawned| spawned.intent.as_str())
        .collect();
    assert_eq!(
        &intents[..2],
        ["i0", "i2"],
        "the oldest without a place left"
    );
    assert_eq!(intents.last(), Some(&"next"));
}

/// Review m9: a file past the cap its read takes is never written, so the
/// index on disk is always one the next start reads.
#[test]
fn a_file_past_its_read_cap_is_not_written_and_the_one_before_stays() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("index.json");
    let index = |text: String| {
        let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "글", &[]);
        line.text = text;
        ThreadFile::index(ThreadIndex {
            next_number: 2,
            migrated: None,
            bots: true,
            lines: vec![line],
        })
    };
    write(&path, &index("글".into())).unwrap();
    let before = std::fs::read(&path).unwrap();
    let past = "x".repeat(INDEX_READ_CAP as usize);
    assert!(write(&path, &index(past)).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// D-11, D-30: a verdict an earlier build wrote held only questions, so one
/// without `question` reads as a question; a verdict about the last reply
/// with words is the row's summary, and none about an older reply is.
#[test]
fn an_older_files_verdict_reads_as_a_question_and_the_summary_is_the_last_replys() {
    let line: ThreadLine = serde_json::from_value(serde_json::json!({
        "number": 1, "at_ms": 1, "last_at_ms": 2, "agent": "claude", "text": "글",
        "preview": {"kind": "text", "text": "어느 쪽?"}, "last_reply": 2,
        "verdict": {"reply": 2, "line": "A와 B 중 고르기"},
    }))
    .unwrap();
    assert!(line.asks());
    assert_eq!(line.summary(), Some("A와 B 중 고르기"));
    assert_eq!(line.last_reply_at_ms, None);
    assert!(line.attachments.is_empty());

    let mut newer = line.clone();
    newer.last_reply = Some(5);
    assert_eq!(newer.summary(), None, "a newer reply shows its first line");
    let mut handed = line;
    handed.preview = Some(ThreadPreview::Job { job_id: "j".into() });
    assert_eq!(handed.summary(), None, "a session card stays as it is");
}

/// D-31: a post's line counts every file and keeps the first three for its
/// row, and a line written without them reads with none.
#[test]
fn a_posts_line_counts_its_files_and_keeps_the_first_three_for_its_row() {
    let files: Vec<DeskAttachment> = (0..5)
        .map(|at| DeskAttachment {
            name: format!("{at}.png"),
            bytes: at,
            path: format!("/state/desk-attachments/{at}.png"),
        })
        .collect();
    let line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "", &files);
    assert_eq!(line.files, 5);
    assert_eq!(line.attachments, files[..ROW_ATTACHMENTS]);
    let read: ThreadLine = serde_json::from_value(serde_json::to_value(&line).unwrap()).unwrap();
    assert_eq!(read, line);
}

#[test]
fn a_line_kept_before_rows_showed_files_takes_them_from_its_body() {
    let files: Vec<DeskAttachment> = (0..4)
        .map(|at| DeskAttachment {
            name: format!("{at}.png"),
            bytes: at,
            path: format!("/state/desk-attachments/{at}.png"),
        })
        .collect();
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "", &[]);
    line.summarize(&ThreadBody {
        number: 1,
        bot: None,
        head: ThreadHead {
            item: 1,
            text: String::new(),
            mentions: Vec::new(),
            attachments: files.clone(),
            at_ms: 1,
        },
        conversation: Conversation::default(),
        queued: Vec::new(),
        settled_ask: 0,
        heard: Vec::new(),
        turn: None,
        given: Default::default(),
    });
    assert_eq!(line.files, 4);
    assert_eq!(line.attachments, files[..ROW_ATTACHMENTS]);
}

#[test]
fn a_reply_preview_keeps_its_time_after_a_newer_operator_message() {
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "Check the logs", &[]);
    let mut body = ThreadBody {
        number: 1,
        bot: None,
        head: ThreadHead {
            item: 1,
            text: "Check the logs".into(),
            mentions: Vec::new(),
            attachments: Vec::new(),
            at_ms: 1,
        },
        conversation: Conversation {
            items: vec![
                user(1, "Check the logs", 1),
                reply(2, "The logs are clear.", Vec::new()),
                user(3, "Check the other server too", 103),
            ],
            ..Conversation::default()
        },
        queued: Vec::new(),
        settled_ask: 0,
        heard: Vec::new(),
        turn: None,
        given: Default::default(),
    };
    line.last_at_ms = 1;
    line.summarize(&body);
    let saved = serde_json::to_value(&line).unwrap();
    assert_eq!(saved["last_at_ms"], 103);
    assert_eq!(saved["last_reply_at_ms"], 102);
    assert_eq!(saved["preview"]["text"], "The logs are clear.");

    body.conversation
        .items
        .push(reply(4, "That server is clear too.", Vec::new()));
    line.summarize(&body);
    let saved = serde_json::to_value(&line).unwrap();
    assert_eq!(saved["last_at_ms"], 104);
    assert_eq!(saved["last_reply_at_ms"], 104);
    assert_eq!(saved["preview"]["text"], "That server is clear too.");
}

#[test]
fn a_reply_opening_with_a_code_fence_previews_the_words_past_it() {
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "", &[]);
    let conversation = Conversation {
        items: vec![
            user(1, "show me", 1),
            reply(2, "\n```rust\nlet x = 1;\n```\nThat binds x.", Vec::new()),
        ],
        ..Conversation::default()
    };
    line.summarize(&ThreadBody {
        number: 1,
        bot: None,
        head: ThreadHead {
            item: 1,
            text: "show me".into(),
            mentions: Vec::new(),
            attachments: Vec::new(),
            at_ms: 1,
        },
        conversation,
        queued: Vec::new(),
        settled_ask: 0,
        heard: Vec::new(),
        turn: None,
        given: Default::default(),
    });
    assert_eq!(
        line.preview,
        Some(ThreadPreview::Text {
            text: "```rust\nlet x = 1;\n```\nThat binds x.".into()
        })
    );
    let long = "가".repeat(PREVIEW_CHARS + 10);
    line.summarize(&ThreadBody {
        number: 1,
        bot: None,
        head: ThreadHead {
            item: 1,
            text: "show me".into(),
            mentions: Vec::new(),
            attachments: Vec::new(),
            at_ms: 1,
        },
        conversation: Conversation {
            items: vec![user(1, "show me", 1), reply(2, &long, Vec::new())],
            ..Conversation::default()
        },
        queued: Vec::new(),
        settled_ask: 0,
        heard: Vec::new(),
        turn: None,
        given: Default::default(),
    });
    assert_eq!(
        line.preview,
        Some(ThreadPreview::Text {
            text: "가".repeat(PREVIEW_CHARS)
        })
    );
}

/// Review round 2, S3 (B18, B46): a question stands once its index is on
/// disk, and its answer once its body is; whatever a stop or a failed write
/// cut between the two files, reading the body settles them to the last
/// whole step, at the start or later.
#[test]
fn a_question_and_its_answer_settle_from_their_two_files_whatever_a_stop_cut() {
    use crate::model::DeskAskAnswer;
    let root = tempfile::tempdir().unwrap();
    let threads = root.path().join("desk/threads");
    let file = root.path().join("desk/desk.json");
    std::fs::create_dir_all(&threads).unwrap();
    let question = |item: u64| format!("Merge {item}?");
    let card = |item: u64, answered: bool, replaced: bool| DeskItem::Ask {
        id: item,
        question: question(item),
        choices: vec!["Merge".into()],
        session: None,
        at_ms: 7,
        answer: answered.then(|| DeskAskAnswer {
            choice: Some(0),
            text: "Merge".into(),
            at_ms: 9,
            message: 99,
            author: Default::default(),
        }),
        replaced,
        screen: None,
        bot: None,
        lost: None,
        no_result: false,
    };
    let line_asking = |asked: Option<u64>| {
        let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "글", &[]);
        line.number = 1;
        line.ask = asked.and_then(|item| ThreadAsk::of(&card(item, false, false)));
        line
    };
    let body_of = |items: Vec<DeskItem>, settled_ask: u64| {
        let mut conversation = Conversation::default();
        for item in items {
            conversation.next_id = conversation.next_id.max(item.id());
            conversation.items.push(item);
        }
        ThreadBody {
            number: 1,
            bot: None,
            head: ThreadHead {
                item: 0,
                text: "글".into(),
                mentions: Vec::new(),
                attachments: Vec::new(),
                at_ms: 1,
            },
            conversation,
            queued: Vec::new(),
            settled_ask,
            heard: Vec::new(),
            turn: None,
            given: Default::default(),
        }
    };
    // Thread 1's index and body as a stop left them, read at a start.
    let started = |asked: Option<u64>, items: Vec<DeskItem>, settled: u64| {
        write(
            &hide_kit::layout::desk_thread_file(&threads, 1),
            &ThreadFile::Body(Box::new(body_of(items, settled))),
        )
        .unwrap();
        write(
            &hide_kit::layout::desk_threads_index(&threads),
            &ThreadFile::index(ThreadIndex {
                next_number: 2,
                migrated: None,
                bots: true,
                lines: vec![line_asking(asked)],
            }),
        )
        .unwrap();
        let mut stored = Stored::default();
        let restored = restore(
            &threads,
            &file,
            &backup_of(&file),
            &mut stored,
            None,
            &mut LeftRooms::default(),
        );
        let line = restored.index.lines[0].clone();
        let body = restored.bodies.get(&1).cloned();
        (line, body, restored.rebuilt)
    };
    let waiting = |body: &ThreadBody| {
        body.conversation
            .items
            .iter()
            .filter(|item| item.waits_for_answer())
            .map(DeskItem::id)
            .collect::<Vec<_>>()
    };

    // Asked, both files written: it waits, and nothing is written again.
    let (line, body, rebuilt) = started(Some(3), vec![card(3, false, false)], 0);
    assert_eq!(line.ask.map(|ask| ask.item), Some(3));
    assert_eq!(waiting(&body.unwrap()), [3]);
    assert!(rebuilt.is_empty());

    // Asked, its index written and the body's write lost: the card is made
    // again from the line, and no later item takes its id.
    let (line, body, rebuilt) = started(Some(3), Vec::new(), 0);
    let mut body = body.unwrap();
    assert_eq!(line.ask.map(|ask| ask.item), Some(3));
    assert_eq!(waiting(&body), [3]);
    assert!(
        matches!(&body.conversation.items[0], DeskItem::Ask { question: asked, .. } if *asked == question(3))
    );
    assert!(body.conversation.next_id() > 3);
    assert_eq!(rebuilt, [1], "saved again once the store is in place");

    // Answered, its body written and the index not: the question waits no
    // more, so Needs You drops it and a second answer finds none.
    let (line, body, rebuilt) = started(Some(3), vec![card(3, true, false)], 3);
    assert!(line.ask.is_none());
    assert!(waiting(&body.unwrap()).is_empty());
    assert_eq!(rebuilt, [1]);
    // The same, its card cut by the conversation's cap since.
    let (line, body, _) = started(Some(3), vec![user(4, "고마워", 10)], 3);
    assert!(line.ask.is_none());
    assert!(
        waiting(&body.unwrap()).is_empty(),
        "no answered card comes back"
    );

    // Replaced, its body written and the index not: the newer question was
    // never told to its agent, so the one the index holds waits again.
    let (line, body, _) = started(
        Some(3),
        vec![card(3, false, true), card(4, false, false)],
        0,
    );
    assert_eq!(line.ask.map(|ask| ask.item), Some(3));
    assert_eq!(waiting(&body.unwrap()), [3]);

    // Asked, its body written and the index not: the agent was never told
    // it asked, a resting line reads no body at the start, and the card is
    // closed when the body is read later.
    let (mut line, body, _) = started(None, vec![card(4, false, false)], 0);
    assert!(body.is_none(), "a resting line reads no body at the start");
    let mut body = body_of(vec![card(4, false, false)], 0);
    assert!(line.settle_ask(&mut body));
    assert!(line.ask.is_none() && waiting(&body).is_empty());

    // Asked, its index written and its body file gone (review round 3,
    // S3): the body made again holds the card, so the thread shows the
    // question Needs You asks.
    let _ = started(Some(3), Vec::new(), 0);
    std::fs::remove_file(hide_kit::layout::desk_thread_file(&threads, 1)).unwrap();
    let mut stored = Stored::default();
    let restored = restore(
        &threads,
        &file,
        &backup_of(&file),
        &mut stored,
        None,
        &mut LeftRooms::default(),
    );
    assert_eq!(
        restored.index.lines[0].ask.as_ref().map(|ask| ask.item),
        Some(3)
    );
    let mut body = restored.bodies.get(&1).cloned().unwrap();
    assert_eq!(waiting(&body), [3]);
    assert!(body.conversation.next_id() > 3);
    assert_eq!(restored.rebuilt, [1]);
}

/// A question belongs to the automation whose run the thread worked for as it
/// was asked, though the thread works for another's since; a call to the one
/// it names, and one asked before any run or by Hide about lost work to none
/// (with-hide/hide#4436).
#[test]
fn a_question_belongs_to_the_automation_whose_run_asked_it() {
    let ask = |item: u64| ThreadAsk {
        item,
        at_ms: item,
        question: format!("Question {item}?"),
        choices: Vec::new(),
        session: None,
        screen: None,
        screen_host: None,
        call: None,
        by: None,
        lost: None,
        automation: None,
    };
    let works_for = |automation: &str, item: u64| {
        Some(ThreadRun {
            automation: automation.into(),
            item,
            ended: None,
        })
    };
    let mut line = ThreadLine::new(1, None, "watch", &[]);
    line.hold_ask(ask(1));
    line.run = works_for("a", 2);
    line.hold_ask(ThreadAsk {
        lost: Some(crate::model::DeskLostWork { at_unix_ms: 3 }),
        ..ask(3)
    });
    line.hold_ask(ask(4));
    line.run = works_for("b", 5);
    line.hold_ask(ThreadAsk {
        call: Some("c".into()),
        ..ask(6)
    });
    let of = |id: &str| line.open_ask_of(id).map(|ask| ask.item);
    assert_eq!((of("a"), of("b"), of("c")), (Some(4), None, Some(6)));
    assert_eq!(line.open_ask().map(|ask| ask.item), Some(1));
}

/// The main conversation's several questions: each settles by its own card,
/// so whatever a stop cut of a newer one leaves an older waiting, and a body
/// that went gets every card back.
#[test]
fn each_of_several_questions_settles_by_its_own_card() {
    use crate::model::DeskAskAnswer;
    let card = |item: u64, answered: bool| DeskItem::Ask {
        id: item,
        question: format!("Question {item}?"),
        choices: Vec::new(),
        session: None,
        at_ms: item,
        answer: answered.then(|| DeskAskAnswer {
            choice: None,
            text: "yes".into(),
            at_ms: 20,
            message: 20,
            author: Default::default(),
        }),
        replaced: false,
        screen: None,
        bot: None,
        lost: None,
        no_result: false,
    };
    let asking = |items: &[u64]| {
        let mut line = ThreadLine::new(1, None, "talk", &[]);
        for item in items {
            line.hold_ask(ThreadAsk::of(&card(*item, false)).unwrap());
        }
        line
    };
    let body_of = |items: Vec<DeskItem>| {
        let mut body = ThreadBody::centre(&asking(&[]));
        for item in items {
            body.conversation.keep(item);
        }
        body
    };
    let waits = |line: &ThreadLine, body: &ThreadBody| {
        let cards: Vec<u64> = body
            .conversation
            .items
            .iter()
            .filter(|item| item.waits_for_answer())
            .map(DeskItem::id)
            .collect();
        let asks: Vec<u64> = line.waiting_asks().map(|ask| ask.item).collect();
        assert_eq!(asks, cards, "the line and the cards agree");
        asks
    };

    // Both files whole: nothing changes.
    let mut line = asking(&[3, 5, 9]);
    let mut body = body_of(vec![card(3, false), card(5, false), card(9, false)]);
    assert!(!line.settle_ask(&mut body));
    assert_eq!(waits(&line, &body), [3, 5, 9]);

    // The newest or a middle one answered, the index not written since.
    for gone in [9, 5] {
        let mut line = asking(&[3, 5, 9]);
        let cards = [3, 5, 9].map(|item| card(item, item == gone));
        let mut body = body_of(cards.to_vec());
        assert!(line.settle_ask(&mut body));
        let left: Vec<u64> = [3, 5, 9].into_iter().filter(|one| *one != gone).collect();
        assert_eq!(waits(&line, &body), left);
    }

    // The newest answered, both files written, then the body gone: the
    // number it was settled by passes no question that still waits.
    let mut line = asking(&[3, 5, 9]);
    let mut kept = body_of(vec![card(3, false), card(5, false), card(9, false)]);
    line.take_ask(&mut kept, 9).unwrap();
    let mut body = body_of(Vec::new());
    body.settled_ask = kept.settled_ask;
    assert!(line.settle_ask(&mut body));
    assert_eq!(waits(&line, &body), [3, 5]);
    // Then the older two: an index that still holds one lets it go.
    let stale = line.clone();
    line.take_ask(&mut kept, 3).unwrap();
    line.take_ask(&mut kept, 5).unwrap();
    assert!(line.ask.is_none() && line.earlier_asks.is_empty());
    let mut line = stale;
    let mut body = body_of(Vec::new());
    body.settled_ask = kept.settled_ask;
    assert!(line.settle_ask(&mut body));
    assert!(waits(&line, &body).is_empty());

    // The body gone with every question: each card is made again.
    let mut line = asking(&[3, 5, 9]);
    let body = ThreadBody::lost(&mut line);
    assert_eq!(waits(&line, &body), [3, 5, 9]);
    assert!(body.conversation.next_id >= 9);

    // An ask cut before its index was never told to its agent.
    let mut line = asking(&[3]);
    let mut body = body_of(vec![card(3, false), card(5, false)]);
    assert!(line.settle_ask(&mut body));
    assert_eq!(waits(&line, &body), [3]);
}

/// A line an older Hide wrote holds one question, which reads as it is and
/// is written the same again.
#[test]
fn a_line_with_one_question_reads_and_writes_as_before() {
    let mut line = ThreadLine::new(1, None, "talk", &[]);
    line.ask = Some(
        serde_json::from_value(
            serde_json::json!({"item": 3, "at_ms": 7, "question": "Which day?"}),
        )
        .unwrap(),
    );
    let written = serde_json::to_value(&line).unwrap();
    assert!(written.get("earlier_asks").is_none());
    let read: ThreadLine = serde_json::from_value(written).unwrap();
    assert_eq!(read, line);
    assert_eq!(read.waiting_asks().count(), 1);
}

/// A thread's file as this build writes it, its line naming `bot`.
fn written_body(threads: &Path, number: u64, bot: Option<&str>) {
    let mut line = ThreadLine::new(number * 1000, Some(AdapterId::CLAUDE), "글", &[]);
    line.number = number;
    line.bot = bot.map(str::to_owned);
    write(
        &hide_kit::layout::desk_thread_file(threads, number),
        &ThreadFile::Body(Box::new(ThreadBody::lost(&mut line))),
    )
    .unwrap();
}

/// The index exactly as the build installed when many bots came
/// (`1.3.0-main.e0cd7134`, the shape of `ThreadIndex` and `ThreadLine` at
/// that commit) writes it after a downgrade: it read the lines without
/// their bot and saved them without it, and with no `bots` mark.
const OLDER_INDEX: &str = r#"{"schema_version":1,"next_number":4,"lines":[
{"number":1,"opener":{"kind":"operator"},"at_ms":1000,"last_at_ms":1000,"agent":"claude","text":"Hide's","text_cut":false,"files":0,"replies":0,"seen":0,"queued":0,"paused":false},
{"number":2,"opener":{"kind":"operator"},"at_ms":2000,"last_at_ms":2000,"agent":"claude","text":"the made bot's","text_cut":false,"files":0,"replies":0,"seen":0,"queued":0,"paused":false},
{"number":3,"opener":{"kind":"operator"},"at_ms":3000,"last_at_ms":3000,"agent":"codex","model":"gpt-5","text":"made after the downgrade","text_cut":false,"files":0,"replies":1,"seen":0,"queued":0,"paused":false}
]}"#;

/// PRD Hide Bot 2 B30 and its downgrade rule: after a downgrade and an
/// upgrade, a thread a made bot opened is that bot's again, read back from
/// its own file, which the older build did not write; a thread the older
/// build made, and every thread from before the first bot, is Hide's; the
/// index is written once with the mark that it keeps each line's bot.
#[test]
fn an_index_an_older_hide_wrote_gets_each_made_bot_s_line_back_from_its_file() {
    let root = tempfile::tempdir().unwrap();
    let threads = root.path().join("desk/threads");
    let file = root.path().join("desk/desk.json");
    std::fs::create_dir_all(&threads).unwrap();
    written_body(&threads, 1, None);
    written_body(&threads, 2, Some("b1"));
    written_body(&threads, 3, None);
    std::fs::write(hide_kit::layout::desk_threads_index(&threads), OLDER_INDEX).unwrap();
    let mut stored = Stored::default();

    // The first bot was made when thread 2 was next.
    let restored = restore(
        &threads,
        &file,
        &backup_of(&file),
        &mut stored,
        Some(2),
        &mut LeftRooms::default(),
    );
    let bots: Vec<(u64, Option<&str>)> = restored
        .index
        .lines
        .iter()
        .map(|line| (line.number, line.bot.as_deref()))
        .collect();
    assert_eq!(bots, [(1, None), (2, Some("b1")), (3, None)]);
    assert!(restored.marked && restored.index.bots);
    // Nothing else of a line moved, its number above all (B30).
    assert_eq!(restored.index.lines[2].model.as_deref(), Some("gpt-5"));
    assert_eq!(restored.index.next_number, 4);

    // Before any bot was made, every line is Hide's and no file is asked.
    std::fs::remove_file(hide_kit::layout::desk_thread_file(&threads, 2)).unwrap();
    std::fs::write(hide_kit::layout::desk_threads_index(&threads), OLDER_INDEX).unwrap();
    let restored = restore(
        &threads,
        &file,
        &backup_of(&file),
        &mut stored,
        None,
        &mut LeftRooms::default(),
    );
    assert!(restored.index.lines.iter().all(|line| line.bot.is_none()));
    assert!(restored.marked);
}

/// An index this build wrote keeps each line's bot as written, and a line
/// names none for the default bot, so the bytes an older Hide reads are
/// the ones it wrote itself.
#[test]
fn this_build_s_index_keeps_each_line_s_bot_and_says_so() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("index.json");
    let mut mine = ThreadLine::new(1, Some(AdapterId::CLAUDE), "글", &[]);
    mine.number = 1;
    let mut made = mine.clone();
    made.number = 2;
    made.bot = Some("b1".into());
    write(
        &path,
        &ThreadFile::index(ThreadIndex {
            next_number: 3,
            migrated: None,
            bots: true,
            lines: vec![mine, made],
        }),
    )
    .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("\"bot\"").count(), 1, "{text}");
    let read: ThreadIndex = decode(text.as_bytes()).unwrap();
    assert!(read.bots);
    assert_eq!(read.lines[1].bot.as_deref(), Some("b1"));
}

fn project(id: &str, label: &str) -> ThreadProject {
    ThreadProject {
        id: id.into(),
        label: label.into(),
    }
}

/// Operator decision 2026-12-04: a thread's projects are one record on its
/// line, each project once in the order it came, kept across the index's
/// write and read, and an index this build wrote with none carries no
/// field for it.
#[test]
fn a_line_records_each_project_once_and_keeps_them_across_the_index() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("index.json");
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "글", &[]);
    line.number = 1;
    let listed = |_: &str| false;
    assert_eq!(
        line.record_project(project("ws-creator", "creator"), listed),
        Recorded::Added
    );
    assert_eq!(
        line.record_project(project("ws-hide-app", "hide-app"), listed),
        Recorded::Added
    );
    assert_eq!(
        line.record_project(project("ws-creator", "creator renamed"), listed),
        Recorded::Already,
        "a project is recorded once"
    );
    let mut none = ThreadLine::new(2, Some(AdapterId::CLAUDE), "글", &[]);
    none.number = 2;
    write(
        &path,
        &ThreadFile::index(ThreadIndex {
            next_number: 3,
            migrated: None,
            bots: true,
            lines: vec![line, none],
        }),
    )
    .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("\"projects\"").count(), 1, "{text}");
    let read: ThreadIndex = decode(text.as_bytes()).unwrap();
    assert_eq!(
        read.lines[0].projects,
        [
            project("ws-creator", "creator"),
            project("ws-hide-app", "hide-app")
        ]
    );
    assert!(read.lines[1].projects.is_empty());
}

/// A line of `count` projects `ws-0`.. in that order.
fn full_line(count: usize) -> ThreadLine {
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "글", &[]);
    line.number = 1;
    line.projects = (0..count)
        .map(|at| project(&format!("ws-{at}"), &format!("p{at}")))
        .collect();
    line
}

/// Writes `line` alone as the index and reads it back.
fn written(line: ThreadLine) -> ThreadLine {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("index.json");
    let index = ThreadIndex {
        next_number: 2,
        migrated: None,
        bots: true,
        lines: vec![line],
    };
    write(&path, &ThreadFile::index(index)).unwrap();
    let read: ThreadIndex = decode(std::fs::read_to_string(&path).unwrap().as_bytes()).unwrap();
    read.lines.into_iter().next().unwrap()
}

/// Review round 1, O1 (accepted by the mission lead, letter-56930): at
/// [`MAX_THREAD_PROJECTS`] a new project takes the place of the oldest one
/// Hide knows is gone, the ones still listed stay, and the line says from
/// then on that its record is not whole, kept across the index and through
/// later records.
#[test]
fn a_full_line_makes_room_only_in_place_of_a_project_hide_knows_is_gone() {
    let mut line = full_line(MAX_THREAD_PROJECTS);
    let gone = |id: &str| id == "ws-5" || id == "ws-9";
    assert_eq!(
        line.record_project(project("ws-new", "new"), gone),
        Recorded::Replaced {
            dropped: project("ws-5", "p5")
        },
        "the oldest gone one goes"
    );
    assert_eq!(line.projects.len(), MAX_THREAD_PROJECTS);
    assert!(
        line.holds_project("ws-new") && line.holds_project("ws-9") && line.holds_project("ws-0")
    );
    assert!(!line.holds_project("ws-5"));
    assert!(line.projects_cut);
    assert_eq!(
        line.record_project(project("ws-new", "new"), gone),
        Recorded::Already
    );
    let read = written(line);
    assert!(read.projects_cut, "the cut is kept with the line");
    assert_eq!(read.projects.last(), Some(&project("ws-new", "new")));
}

/// Review round 1, O1: a line full of projects not known to be gone leaves
/// a new one out and says so once, a later one changes nothing more, and a
/// project it holds is no loss: a full line that lost nothing stays whole.
#[test]
fn a_line_full_of_listed_projects_leaves_a_new_one_out_and_says_its_record_is_cut() {
    let listed = |_: &str| false;
    let mut whole = full_line(MAX_THREAD_PROJECTS);
    assert_eq!(
        whole.record_project(project("ws-3", "p3"), listed),
        Recorded::Already
    );
    assert!(!whole.projects_cut, "a repeat at the cap loses nothing");
    let mut line = full_line(MAX_THREAD_PROJECTS);
    let before = line.projects.clone();
    assert_eq!(
        line.record_project(project("ws-new", "new"), listed),
        Recorded::Full { first: true }
    );
    assert!(Recorded::Full { first: true }.moved() && !Recorded::Full { first: false }.moved());
    assert_eq!(
        line.record_project(project("ws-other", "other"), listed),
        Recorded::Full { first: false }
    );
    assert_eq!(
        line.record_project(project("ws-1", "p1"), listed),
        Recorded::Already
    );
    assert_eq!(line.projects, before, "nothing recorded is dropped");
    let read = written(line);
    assert!(read.projects_cut);
    assert_eq!(read.projects, before);
    let text = serde_json::to_string(&full_line(1)).unwrap();
    assert!(
        !text.contains("projects_cut"),
        "a whole line carries no mark: {text}"
    );
}

/// Review round 1, O1: a line an uncapped build wrote with more than
/// [`MAX_THREAD_PROJECTS`] keeps every one it holds, and takes a new one
/// only in a gone one's place.
#[test]
fn a_line_read_past_the_cap_keeps_every_project_and_takes_a_new_one_only_for_a_gone_one() {
    let mut line = written(full_line(MAX_THREAD_PROJECTS + 6));
    assert_eq!(
        line.projects.len(),
        MAX_THREAD_PROJECTS + 6,
        "nothing is cut on read"
    );
    assert_eq!(
        line.record_project(project("ws-new", "new"), |_| false),
        Recorded::Full { first: true }
    );
    assert_eq!(line.projects.len(), MAX_THREAD_PROJECTS + 6);
    assert_eq!(
        line.record_project(project("ws-new", "new"), |id| id == "ws-2"),
        Recorded::Replaced {
            dropped: project("ws-2", "p2")
        }
    );
    assert_eq!(line.projects.len(), MAX_THREAD_PROJECTS + 6);
}

/// The index an older build wrote kept the project each started session
/// went to on that session (`spawned[].project`): a start reads them into
/// the line's record in the order the sessions started, each once, and the
/// next write leaves the older field out.
const OLDER_SPAWNED_INDEX: &str = r#"{"schema_version":1,"next_number":2,"bots":true,"lines":[
{"number":1,"opener":{"kind":"operator"},"at_ms":1000,"last_at_ms":1000,"agent":"claude","text":"Hide's","text_cut":false,"files":0,"replies":0,"seen":0,"queued":0,"paused":false,
 "spawned":[
  {"intent":"i-1","at_ms":1,"project":{"id":"ws-hide-app","label":"hide-app"}},
  {"intent":"i-2","at_ms":2},
  {"intent":"i-3","at_ms":3,"project":{"id":"ws-creator","label":"creator"}},
  {"intent":"i-4","at_ms":4,"project":{"id":"ws-hide-app","label":"hide-app"}}
 ]}
]}"#;

#[test]
fn an_older_index_s_session_projects_become_the_line_s_record_once() {
    let root = tempfile::tempdir().unwrap();
    let threads = root.path().join("desk/threads");
    let file = root.path().join("desk/desk.json");
    std::fs::create_dir_all(&threads).unwrap();
    std::fs::write(
        hide_kit::layout::desk_threads_index(&threads),
        OLDER_SPAWNED_INDEX,
    )
    .unwrap();
    let mut stored = Stored::default();
    let restored = restore(
        &threads,
        &file,
        &backup_of(&file),
        &mut stored,
        None,
        &mut LeftRooms::default(),
    );
    let line = &restored.index.lines[0];
    assert_eq!(
        line.projects,
        [
            project("ws-hide-app", "hide-app"),
            project("ws-creator", "creator")
        ]
    );
    assert_eq!(line.spawned.len(), 4, "every session stays");

    let path = root.path().join("written.json");
    write(&path, &ThreadFile::index(restored.index.clone())).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        text.matches("\"project\"").count(),
        0,
        "the older field is not written again: {text}"
    );
    let read: ThreadIndex = decode(text.as_bytes()).unwrap();
    assert_eq!(read.lines[0].projects, line.projects);
}

/// Review round 1, O1: an older line's sessions, at most [`MAX_SPAWNED`] of
/// them each in its own project, fold into the record whole and uncut.
#[test]
fn an_older_line_with_a_project_on_each_of_its_most_sessions_folds_every_one() {
    let spawned: Vec<String> = (0..MAX_SPAWNED)
        .map(|at| {
            format!(
                r#"{{"intent":"i-{at}","at_ms":{at},"project":{{"id":"ws-{at}","label":"p{at}"}}}}"#
            )
        })
        .collect();
    let index = format!(
        r#"{{"schema_version":1,"next_number":2,"bots":true,"lines":[{{"number":1,"opener":{{"kind":"operator"}},"at_ms":1000,"last_at_ms":1000,"agent":"claude","text":"t","text_cut":false,"files":0,"replies":0,"seen":0,"queued":0,"paused":false,"spawned":[{}]}}]}}"#,
        spawned.join(",")
    );
    let root = tempfile::tempdir().unwrap();
    let threads = root.path().join("desk/threads");
    let file = root.path().join("desk/desk.json");
    std::fs::create_dir_all(&threads).unwrap();
    std::fs::write(hide_kit::layout::desk_threads_index(&threads), index).unwrap();
    let mut stored = Stored::default();
    let restored = restore(
        &threads,
        &file,
        &backup_of(&file),
        &mut stored,
        None,
        &mut LeftRooms::default(),
    );
    let line = &restored.index.lines[0];
    assert_eq!(line.projects.len(), MAX_SPAWNED);
    assert_eq!(
        line.projects[MAX_SPAWNED - 1],
        project(
            &format!("ws-{}", MAX_SPAWNED - 1),
            &format!("p{}", MAX_SPAWNED - 1)
        )
    );
    assert!(!line.projects_cut);
}

/// #3553 review round 3, 9: an older line's session projects fold through
/// the one record ([`ThreadLine::record_project`]), so the cap holds there
/// too: a line that already records its most projects takes none more from
/// its sessions and says its record is no longer whole.
#[test]
fn an_older_line_s_session_projects_fold_through_the_one_record_and_its_cap() {
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "t", &[]);
    line.projects = (1..MAX_THREAD_PROJECTS)
        .map(|at| project(&format!("ws-{at}"), "p"))
        .collect();
    line.spawned = ["ws-1", "ws-a", "ws-b"]
        .iter()
        .enumerate()
        .map(|(at, id)| ThreadSpawned {
            intent: format!("i-{at}"),
            at_ms: 1,
            session: None,
            project: Some(project(id, "s")),
        })
        .collect();
    line.fold_projects();
    assert_eq!(line.projects.len(), MAX_THREAD_PROJECTS);
    assert_eq!(line.projects.last(), Some(&project("ws-a", "s")));
    assert!(
        !line.holds_project("ws-b"),
        "past the cap with nothing gone"
    );
    assert!(line.projects_cut);
    assert!(line.spawned.iter().all(|spawned| spawned.project.is_none()));
}

/// Review round 1, O3: at the cap a fold makes room by the oldest fold
/// whose question was answered or replaced, and only while every one still
/// stands by the oldest, whose question then comes back to be seen.
#[test]
fn a_fold_past_the_cap_lets_go_of_a_finished_one_first_then_the_oldest() {
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "글", &[]);
    let every = |_: u64| true;
    for item in 1..=FOLDED_ASKS as u64 {
        assert!(line.fold(item, false, every));
    }
    assert!(!line.fold(3, false, every), "folded already");
    assert!(line.fold(100, false, |item| item != 3 && item != 5));
    assert!(!line.folds(3) && line.folds(5) && line.folds(1));
    assert!(line.fold(101, false, every));
    assert!(!line.folds(1), "every one stands: the oldest goes");
    assert_eq!(line.folded.len(), FOLDED_ASKS);
    assert!(line.fold(5, true, every) && !line.folds(5));
    line.unfold(100);
    assert!(!line.folds(100));
}

/// mission-147: a mission the line records that closed makes the thread
/// unread, kept in the written index so a restart keeps it to read, once
/// each; a window's read takes it away, and a mission the line does not
/// record is none of its.
#[test]
fn a_closed_mission_stays_unread_across_the_index_until_read() {
    let mut line = full_line(1);
    line.last_reply = None;
    line.seen = 0;
    assert_eq!(line.record_mission("m-1", |_| false), Ok(true));
    assert!(!line.unread());
    assert!(!line.note_mission_ended("m-other"), "not its mission");
    assert!(line.note_mission_ended("m-1"));
    assert!(!line.note_mission_ended("m-1"), "once");
    let mut read = written(line);
    assert_eq!(read.ended_missions, ["m-1"]);
    assert!(read.unread() && !read.reply_unread());
    assert!(read.read_mission_ends());
    assert!(!read.unread());
    assert!(!read.read_mission_ends());
}

/// with-hide/hide#3802: a line records each mission its sessions conduct
/// once and keeps them in the written index, so a thread still names its
/// missions after Hide starts again; at [`MAX_THREAD_MISSIONS`] the oldest
/// finished one makes room, and with none finished a new one is left out.
#[test]
fn a_line_keeps_its_missions_across_the_index_and_drops_the_oldest_finished_at_the_cap() {
    let mut line = full_line(1);
    let running = |_: &str| false;
    assert_eq!(line.record_mission("m-1", running), Ok(true));
    assert_eq!(line.record_mission("m-1", running), Ok(false));
    assert_eq!(line.record_mission("m-2", running), Ok(true));
    let read = written(line);
    assert_eq!(read.missions, ["m-1", "m-2"]);

    let mut full = read;
    full.missions = (0..MAX_THREAD_MISSIONS).map(|n| format!("m-{n}")).collect();
    assert_eq!(
        full.record_mission("m-new", running),
        Err(MAX_THREAD_MISSIONS),
        "nothing finished, nothing dropped"
    );
    assert_eq!(full.missions.len(), MAX_THREAD_MISSIONS);
    let finished = |id: &str| id == "m-4" || id == "m-9";
    assert_eq!(full.record_mission("m-new", finished), Ok(true));
    assert_eq!(full.missions.len(), MAX_THREAD_MISSIONS);
    assert!(
        !full.missions.iter().any(|id| id == "m-4"),
        "the oldest finished goes"
    );
    assert!(full.missions.iter().any(|id| id == "m-9"));
    assert_eq!(full.missions.last().map(String::as_str), Some("m-new"));
}

fn answer_to_draw(mission: &str, answer: &str, at_ms: u64) -> MissionAnswerToDraw {
    MissionAnswerToDraw {
        mission: mission.into(),
        question: "어떻게 할까요?".into(),
        answer: answer.into(),
        option: Some(1),
        key: 1,
        node: None,
        at_ms,
    }
}

/// mission-149: an answer waiting for its body is kept with the index, the
/// oldest going past the cap.
#[test]
fn a_line_holds_its_missions_answers_to_draw_with_the_index_up_to_its_cap() {
    let mut line = full_line(1);
    assert!(!line.hold_answer(answer_to_draw("m-1", "first", 1)));
    let read = written(line.clone());
    assert_eq!(read.answers_to_draw, [answer_to_draw("m-1", "first", 1)]);
    for at in 2..=ANSWERS_TO_DRAW as u64 {
        assert!(!line.hold_answer(answer_to_draw("m-1", "more", at)));
    }
    assert!(line.hold_answer(answer_to_draw("m-1", "newest", 99)));
    assert_eq!(line.answers_to_draw.len(), ANSWERS_TO_DRAW);
    assert_eq!(line.answers_to_draw[0].at_ms, 2, "the oldest went");
    assert_eq!(line.answers_to_draw.last().unwrap().answer, "newest");
}

/// mission-149, transition: an index an older Hide wrote, which kept each
/// mission's last answer on the line (`mission_answers`), still loads; those
/// answers are read past, not folded into the conversation, and not written
/// again.
#[test]
fn an_older_index_s_mission_answers_load_and_are_read_past() {
    let older = r#"{"schema_version":1,"next_number":2,"bots":true,"lines":[
 {"number":1,"opener":{"kind":"operator"},"at_ms":1,"last_at_ms":1,"agent":"claude","text":"글",
  "missions":["mission-7"],
  "mission_answers":[{"mission":"mission-7","text":"계속 진행","at_ms":5}]}
]}"#;
    let read: ThreadIndex = decode(older.as_bytes()).unwrap();
    let line = &read.lines[0];
    assert_eq!(line.missions, ["mission-7"]);
    assert!(line.answers_to_draw.is_empty());
    let again = written(line.clone());
    assert!(again.answers_to_draw.is_empty());
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("index.json");
    write(&path, &ThreadFile::index(read)).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("mission_answers"), "{text}");
}

fn archive_body(dir: &Path) -> ThreadBody {
    written_body(dir, 1, None);
    let mut body = read_body(dir, 1).unwrap().unwrap();
    for id in 1..=900 {
        body.conversation.push(user(id, &format!("post {id}"), id));
    }
    body.conversation.next_id = 901;
    body
}

fn read_history(dir: &Path, body: &ThreadBody) -> Vec<DeskItem> {
    let mut request = crate::model::DeskThreadRead::default();
    let mut read = Vec::new();
    loop {
        let page = body
            .window(Some(dir), &request, crate::model::DESK_THREAD_PAGE_BYTES)
            .unwrap();
        assert!(page.items.len() <= 100);
        request.before = page.items.first().map(DeskItem::id);
        read.extend(page.items.into_iter().rev());
        if !page.more {
            break;
        }
        assert!(request.before.is_some() && read.len() <= 2000);
    }
    read.reverse();
    read
}

#[test]
fn parts_are_readable_before_save_and_a_stop_before_the_body_does_not_duplicate_them() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    let body = archive_body(dir);
    let expected: Vec<_> = (1..=900)
        .map(|id| user(id, &format!("post {id}"), id))
        .collect();
    assert_eq!(read_history(dir, &body), expected);
    let file = ThreadFile::Body(Box::new(body));
    archive::companions(&path, Some(&file)).unwrap();
    let old = read_body(dir, 1).unwrap().unwrap();
    assert!(old.conversation.archive.empty());
    assert!(read_history(dir, &old).is_empty());
    // Replay the uncommitted batch from an older reader's version-one body.
    let mut replay = old;
    for item in &expected {
        replay.conversation.push(item.clone());
    }
    write(&path, &ThreadFile::Body(Box::new(replay))).unwrap();
    assert!(
        decode::<ThreadBody>(&std::fs::read(&path).unwrap()).is_err(),
        "schema-one readers refuse this body"
    );
    let saved = read_body(dir, 1).unwrap().unwrap();
    assert_eq!(read_history(dir, &saved), expected);
    let folder = dir.join("1.parts");
    std::fs::write(folder.join("ids-0.json"), b"{").unwrap();
    assert_eq!(
        read_history(dir, &saved),
        expected,
        "the other cursor copy works"
    );
    let store = ThreadStore::new(dir.into(), dir.join("bots.json"));
    store
        .remove_body_written(1)
        .wait(std::time::Duration::from_secs(10))
        .unwrap();
    assert!(!path.exists() && !folder.exists());
}

#[test]
fn missing_and_unreadable_parts_have_pageable_gaps_between_the_readable_ones() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    let body = archive_body(dir);
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    let folder = dir.join("1.parts");
    std::fs::remove_file(folder.join("2.json")).unwrap();
    std::fs::write(folder.join("3.json"), b"{").unwrap();
    std::fs::remove_file(folder.join("4.json")).unwrap();
    std::fs::create_dir(folder.join("4.json")).unwrap();
    let mut body = read_body(dir, 1).unwrap().unwrap();
    let items = read_history(dir, &body);
    assert_eq!(items.len(), 603);
    assert_eq!(items[99].id(), 100);
    for gap in &items[100..103] {
        assert!(matches!(
            gap,
            DeskItem::Notice {
                notice: crate::model::DeskNotice::HistoryGap,
                ..
            }
        ));
    }
    assert_eq!(items[103].id(), 401);
    let read = crate::model::DeskThreadRead {
        after: Some(150),
        ..Default::default()
    };
    body.conversation.push(reply(901, "a later reply", vec![]));
    let continued = body.window(Some(dir), &read, 65536).unwrap();
    assert_eq!(continued.items[0], items[100]);
    assert!(continued.has_reply);
    let through = crate::model::DeskThreadRead {
        through: Some(150),
        ..Default::default()
    };
    let found = body.window(Some(dir), &through, 65536).unwrap();
    assert!(found.more && found.newer);
    assert_eq!(found.items[0], items[100]);
    let read = crate::model::DeskThreadRead {
        after: Some(items[102].id()),
        ..Default::default()
    };
    assert_eq!(
        body.window(Some(dir), &read, 65536).unwrap().items[0].id(),
        401
    );
    body.conversation.push(user(902, "still writable", 902));
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    assert_eq!(std::fs::read(folder.join("3.json")).unwrap(), b"{");
    sweep_orphans(
        dir,
        &ThreadIndex::default(),
        &crate::desk::bots::BotList::of(&Default::default()),
    )
    .unwrap();
    assert!(!folder.exists());
}

#[test]
fn a_failed_part_save_leaves_the_last_body_and_the_pending_conversation_until_retry() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    let mut body = archive_body(dir);
    let before = std::fs::read(&path).unwrap();
    let folder = dir.join("1.parts");
    let blocked = folder;
    std::fs::write(&blocked, b"unreadable").unwrap();
    let store = ThreadStore::new(dir.into(), dir.join("bots.json"));
    let wait = || {
        store
            .files
            .written(path.clone())
            .wait(std::time::Duration::from_secs(10))
    };
    store.save_body(body.clone());
    assert!(wait().is_err());
    assert!(store.body_pending(1));
    assert_eq!(std::fs::read(&blocked).unwrap(), b"unreadable");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    body.conversation.trim();
    assert_eq!(read_history(dir, &body).len(), 900);
    std::fs::remove_file(&blocked).unwrap();
    store.save_body(body);
    wait().unwrap();
    let restored = read_body(dir, 1).unwrap().unwrap();
    assert_eq!(read_history(dir, &restored).len(), 900);
}

#[test]
fn an_open_question_stays_answerable_in_place_across_parts_and_a_restart() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    written_body(dir, 1, None);
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    let mut body = read_body(dir, 1).unwrap().unwrap();
    body.conversation.push(user(600, "late id placed first", 1));
    body.conversation.push(DeskItem::Ask {
        id: 2,
        question: "Shall we?".into(),
        choices: vec![],
        session: None,
        at_ms: 2,
        answer: None,
        replaced: false,
        screen: None,
        bot: None,
        lost: None,
        no_result: false,
    });
    for id in 3..=599 {
        body.conversation.push(user(id, "next", id));
    }
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    let mut body = read_body(dir, 1).unwrap().unwrap();
    let DeskItem::Ask { answer, .. } = &mut body.conversation.items[0] else {
        panic!("pending card missing")
    };
    *answer = Some(crate::model::DeskAskAnswer {
        choice: None,
        text: "Yes".into(),
        at_ms: 700,
        message: 701,
        author: Default::default(),
    });
    body.conversation.trim();
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    let body = read_body(dir, 1).unwrap().unwrap();
    let items = read_history(dir, &body);
    assert_eq!(items.len(), 599);
    assert_eq!(items[0].id(), 600);
    assert!(matches!(&items[1],DeskItem::Ask{id:2,answer:Some(answer),..} if answer.text=="Yes"));
    let read = crate::model::DeskThreadRead {
        after: Some(600),
        ..Default::default()
    };
    assert_eq!(
        body.window(Some(dir), &read, 65536).unwrap().items[..2],
        items[1..3]
    );
}

#[test]
fn a_letter_an_end_and_a_reply_keep_their_places_past_two_mib_and_a_restart() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    written_body(dir, 1, None);
    let mut body = read_body(dir, 1).unwrap().unwrap();
    let mut expected = vec![
        DeskItem::Letter {
            thread: None,
            id: 1,
            agent_id: "agent-1".into(),
            pane_id: "pane".into(),
            name: "sender".into(),
            letter_kind: "report".into(),
            line: "summary".into(),
            body: "편지 원문".into(),
            letter_id: "letter-1".into(),
            at_ms: 1,
            agent_kind: None,
            mark: None,
        },
        DeskItem::SessionEnd {
            id: 2,
            agent_id: "agent-1".into(),
            pane_id: "pane".into(),
            name: "sender".into(),
            end: crate::model::SessionEnd::Done,
            turn: 1,
            at_ms: 2,
        },
        reply(
            3,
            "answer",
            vec![DeskTurnLine::Tool {
                at: 0,
                call: serde_json::json!({"title":"read"}),
            }],
        ),
    ];
    expected.extend((4..=44).map(|id| user(id, &"x".repeat(64 * 1024), id)));
    for item in &expected {
        body.conversation.push(item.clone());
    }
    body.conversation.next_id = 45;
    assert!(!body.conversation.items.iter().any(|item| item.id() == 1));
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    let saved = read_body(dir, 1).unwrap().unwrap();
    assert_eq!(read_history(dir, &saved), expected);
    let read = crate::model::DeskThreadRead {
        through: Some(2),
        ..Default::default()
    };
    let page = saved.window(Some(dir), &read, 1024).unwrap();
    assert_eq!(page.items, expected[1..3]);
    assert!(page.more && page.newer);
}

#[test]
fn missing_body_recovers_the_head_and_parts_and_never_reuses_their_ids() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    let mut body = archive_body(dir);
    body.head.text = "원문".repeat(1024);
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    std::fs::remove_file(&path).unwrap();
    let mut body = read_body(dir, 1).unwrap().unwrap();
    assert_eq!(body.head.text, "원문".repeat(1024));
    let before = read_history(dir, &body);
    assert_eq!(before.len(), 401);
    assert!(matches!(
        &before[400],
        DeskItem::Notice {
            notice: crate::model::DeskNotice::HistoryGap,
            ..
        }
    ));
    for _ in 0..600 {
        let id = body.conversation.next_id();
        assert!(id > 901);
        body.conversation.push(user(id, "later", id));
    }
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    let body = read_body(dir, 1).unwrap().unwrap();
    let items = read_history(dir, &body);
    assert_eq!(&items[..401], before);
    assert_eq!(items.len(), 1001);
    for (id, item) in (1..=400).zip(items) {
        assert_eq!(item, user(id, &format!("post {id}"), id));
    }
}

#[test]
fn a_bad_cursor_and_an_interrupted_part_cannot_block_the_next_body_and_index() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    write(&path, &ThreadFile::Body(Box::new(archive_body(dir)))).unwrap();
    let folder = dir.join("1.parts");
    for name in ["ids-0.json", "5.json", "recovery.json"] {
        std::fs::write(folder.join(name), b"{").unwrap();
    }
    let mut body = read_body(dir, 1).unwrap().unwrap();
    body.conversation.keep(user(902, "next", 902));
    let store = ThreadStore::new(dir.into(), dir.join("bots.json"));
    store.save_body(body);
    written_body(dir, 2, None);
    let mut other = read_body(dir, 2).unwrap().unwrap();
    other.conversation.keep(user(1, "other", 1));
    store.save_body(other);
    let index = ThreadIndex {
        next_number: 3,
        ..Default::default()
    };
    store
        .save_index_then(index.clone(), vec![])
        .wait(std::time::Duration::from_secs(10))
        .unwrap();
    assert_eq!(
        decode::<ThreadIndex>(&std::fs::read(hide_kit::layout::desk_threads_index(dir)).unwrap())
            .unwrap(),
        index
    );
    assert_eq!(
        read_history(dir, &read_body(dir, 2).unwrap().unwrap()),
        [user(1, "other", 1)]
    );
    let saved = read_body(dir, 1).unwrap().unwrap();
    assert_eq!(read_history(dir, &saved).len(), 901);
    let kept = std::fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".unreadable-"))
        .collect::<Vec<_>>();
    assert_eq!(kept.len(), 3);
    for file in kept {
        assert_eq!(std::fs::read(file.path()).unwrap(), b"{");
    }
    // One unknown kind cannot hide its 99 neighbours.
    let path = folder.join("1.json");
    let mut part: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    part["items"][8]["kind"] = "future".into();
    std::fs::write(&path, serde_json::to_vec(&part).unwrap()).unwrap();
    let items = read_history(dir, &saved);
    assert_eq!(items.len(), 900);
    assert_eq!((items[7].id(), items[8].id()), (8, 10));
}

#[test]
fn a_failed_body_replacement_keeps_written_parts_in_memory_until_commit() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    let mut body = archive_body(dir);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let store = ThreadStore::new(dir.into(), dir.join("bots.json"));
    let save = |body| {
        store.save_body(body);
        store
            .files
            .written(path.clone())
            .wait(std::time::Duration::from_secs(10))
    };
    assert!(save(body.clone()).is_err());
    assert!(dir.join("1.parts/1.json").is_file());
    body.conversation.trim();
    assert_eq!(body.history_part(None, 1)[0], user(1, "post 1", 1));
    std::fs::remove_dir(&path).unwrap();
    save(body).unwrap();
    assert_eq!(
        read_history(dir, &read_body(dir, 1).unwrap().unwrap()).len(),
        900
    );
    assert!(
        !std::fs::read_dir(dir.join("1.parts"))
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().contains("unreadable"))
    );
}

#[test]
fn a_page_stops_at_six_ranges_and_can_resume_in_both_directions() {
    use crate::model::DeskThreadRead;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let mut body = archive_body(dir);
    for id in 901..=1300 {
        body.conversation.keep(user(id, "next", id));
    }
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    for number in 1..=8 {
        std::fs::remove_file(dir.join(format!("1.parts/{number}.json"))).unwrap();
    }
    let saved = read_body(dir, 1).unwrap().unwrap();
    let page = |read| saved.window(Some(dir), &read, 65536).unwrap();
    let older = page(DeskThreadRead {
        before: Some(801),
        ..Default::default()
    });
    assert_eq!((older.items.len(), older.more), (5, true));
    let first = page(DeskThreadRead {
        before: Some(older.items[0].id()),
        ..Default::default()
    });
    assert_eq!((first.items.len(), first.more), (3, false));
    let newer = page(DeskThreadRead {
        after: Some(1),
        ..Default::default()
    });
    assert_eq!((newer.items.len(), newer.newer), (6, true));
    let next = page(DeskThreadRead {
        after: Some(newer.items[5].id()),
        ..Default::default()
    });
    assert_eq!(next.items[2].id(), 801);
}

#[test]
fn a_stale_index_cannot_restore_a_replaced_question_already_in_a_part() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    written_body(dir, 1, None);
    let mut body = read_body(dir, 1).unwrap().unwrap();
    let mut line = ThreadLine::new(1, None, "post", &[]);
    let card = DeskItem::Ask {
        id: 1,
        question: "old".into(),
        choices: vec![],
        session: None,
        at_ms: 1,
        answer: None,
        replaced: true,
        screen: None,
        bot: None,
        lost: None,
        no_result: false,
    };
    line.ask = ThreadAsk::of(&card);
    body.conversation.keep(card);
    for id in 2..=501 {
        body.conversation.keep(user(id, "next", id));
    }
    write(
        &hide_kit::layout::desk_thread_file(dir, 1),
        &ThreadFile::Body(Box::new(body)),
    )
    .unwrap();
    let mut body = read_body(dir, 1).unwrap().unwrap();
    assert!(line.settle_ask(&mut body));
    assert!(line.ask.is_none());
    assert_eq!(
        read_history(dir, &body)
            .iter()
            .filter(|item| item.id() == 1)
            .count(),
        1
    );
}

#[test]
fn two_bad_cursor_copies_still_let_new_placements_commit() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    write(&path, &ThreadFile::Body(Box::new(archive_body(dir)))).unwrap();
    for name in ["ids-0.json", "copy-0.json"] {
        std::fs::write(dir.join("1.parts").join(name), b"{").unwrap();
    }
    let mut body = read_body(dir, 1).unwrap().unwrap();
    body.conversation.keep(user(902, "next", 902));
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    let saved = read_body(dir, 1).unwrap().unwrap();
    let read = crate::model::DeskThreadRead {
        after: Some(401),
        ..Default::default()
    };
    assert_eq!(
        saved.window(Some(dir), &read, 65536).unwrap().items[0].id(),
        402
    );
    assert_eq!(saved.history_part(Some(dir), 1)[0], user(1, "post 1", 1));
}

#[test]
fn a_branch_reads_the_topic_and_summary_at_its_placement_even_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    written_body(dir.path(), 1, None);
    let body = read_body(dir.path(), 1).unwrap().unwrap();
    let mut disk = serde_json::to_value(body).unwrap();
    disk["conversation"]["items"] = serde_json::json!([
        user(1,"old topic",1), {"kind":"topic","id":2,"at_ms":2},
        user(3,"draft only",3), reply(6,"acknowledged",vec![]),
        user(4,"correction",4), user(5,"later",5)
    ]);
    disk["conversation"]["summary"] = serde_json::json!({
        "topic":2,"cover":6,"text":"#1:3 draft only"
    });
    let body: ThreadBody = serde_json::from_value(disk.clone()).unwrap();
    let through = |id| {
        body.initial(Some(id), false)(Some(dir.path()))
            .unwrap()
            .carried
            .unwrap()
    };
    assert!(through(1).contains("old topic"));
    assert!(!through(3).contains("old topic"));
    assert!(!through(3).contains("Earlier messages"));
    assert!(!through(3).contains("No summary") && !through(3).contains("hide thread read"));
    assert!(!through(3).contains("acknowledged"));
    let text = through(4);
    assert!(
        text.contains("#1:3 draft only") && text.contains("correction"),
        "{text}"
    );
    assert!(!text.contains("later") && !text.contains("acknowledged"));
    assert_eq!(text.matches("draft only").count(), 1);
    // Read the cited source on the earlier page. Item 6 was placed
    // before item 4 and belongs on this page as well.
    let page = body
        .window(
            Some(dir.path()),
            &crate::model::DeskThreadRead {
                before: Some(4),
                ..Default::default()
            },
            65536,
        )
        .unwrap();
    assert!(
        page.items
            .iter()
            .any(|item| matches!(item, DeskItem::User { id: 3, text, .. } if text == "draft only"))
    );
    assert_eq!(page.items.last().unwrap().id(), 6);
    disk["conversation"]["summary"] = serde_json::json!({"cover":"unreadable"});
    let body: ThreadBody = serde_json::from_value(disk).unwrap();
    let raw = body.initial(Some(4), false)(None).unwrap().carried.unwrap();
    assert!(raw.contains("acknowledged") && !raw.contains("old topic"));
}

#[test]
fn a_checkpoint_and_topic_in_older_parts_survive_a_disk_round_trip() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    written_body(dir, 1, None);
    let mut body = read_body(dir, 1).unwrap().unwrap();
    let record = &mut body.conversation;
    record.items.clear();
    record.push(user(1, "private past", 1));
    record.push(DeskItem::Topic { id: 2, at_ms: 2 });
    record.push(user(3, "draft only", 3));
    record.push(user(6, "covered words", 4));
    record.summary = Some(crate::desk::Summary {
        topic: Some(2),
        cover: 6,
        seen: Some(4),
        text: "#1:3 draft only".into(),
    });
    record.push(user(4, "later correction", 5));
    record.summary_retry = Some(crate::desk::carry::Retry {
        through: 4,
        at_ms: 765,
    });
    for id in 7..=760 {
        record.push(user(id, "newer", id));
    }
    record.next_id = 760;
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    let body = read_body(dir, 1).unwrap().unwrap();
    assert_eq!(body.conversation.archive.topic, Some(2));
    assert_eq!(body.conversation.summary.as_ref().unwrap().seen, Some(4));
    let retry = body.conversation.summary_retry.as_ref().unwrap();
    assert_eq!((retry.through, retry.at_ms), (4, 765));
    let through = |end| {
        body.initial(end, false)(Some(dir))
            .unwrap()
            .carried
            .unwrap()
    };
    assert!(through(Some(1)).contains("private past"));
    let draft = through(Some(3));
    assert!(
        draft.contains("draft only") && !draft.contains("private past") && !draft.contains("#1:3")
    );
    for text in [through(Some(4)), through(None)] {
        assert!(text.contains("#1:3 draft only") && text.contains("later correction"));
        assert!(!text.contains("private past") && !text.contains("covered words"));
        assert_eq!(text.matches("draft only").count(), 1);
    }
}

#[test]
fn a_misquoted_hold_survives_other_valid_lines_a_restart_and_the_next_update() {
    use serde_json::json;

    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    written_body(dir, 1, None);
    let mut body = read_body(dir, 1).unwrap().unwrap();
    let record = &mut body.conversation;
    record.items.clear();
    record.push(user(2, "Never send to me@example.com.", 2));
    record.push(user(4, "Hold the draft.\nWait for permission.", 3));
    record.push(user(3, "Workshop", 4));
    record.push(user(5, &"x".repeat(33000), 5));
    record.push(user(6, "blue cover", 6));
    record.next_id = 6;
    let mut carry = record.carry();
    carry.read_delta(&record.items);
    record.summary = Some(
        carry
            .summarize(1, None, |_, _, _| {
                Ok(json!({"lines":[
                    {"item":"2","text":"invented","quote":"Never deliver"},
                    {"item":"4","text":"draft","quote":"Hold the draft."},
                    {"item":"4","text":"invented","quote":"Wait for approval."},
                    {"item":"3","text":"title","quote":"Workshop"}
                ]}))
            })
            .unwrap(),
    );
    let check = |text: &str| {
        assert!(text.contains("#1:2 ") && text.contains("Never send to [redacted-personal]."));
        assert!(text.contains("#1:4 ") && text.contains("Hold the draft.\nWait for permission."));
        assert!(!text.contains("me@example.com") && !text.contains("invented"));
        assert_eq!(text.matches("Hold the draft.").count(), 1);
        assert_eq!(text.matches("Wait for permission.").count(), 1);
    };
    let path = hide_kit::layout::desk_thread_file(dir, 1);
    write(&path, &ThreadFile::Body(Box::new(body))).unwrap();
    let mut body = read_body(dir, 1).unwrap().unwrap();
    let first = body.initial(None, false)(Some(dir))
        .unwrap()
        .carried
        .unwrap();
    check(&first);
    assert!(first.contains("#1:3 title") && first.contains("blue cover"));
    let record = &mut body.conversation;
    record.push(user(7, &"z".repeat(33000), 7));
    record.push(user(8, "newest correction", 8));
    let mut carry = record.carry();
    carry.read_delta(&record.items);
    // Only a verbatim prior quote can count as verified on its own.
    for (quote, valid) in [
        ("Hold the draft.\nWait for permission.", true),
        ("Hold the draft. Wait for permission.", false),
    ] {
        let updated = carry.summarize(1, None, |_, _, _| {
            Ok(json!({"lines":[{"item":"4","text":"hold","quote":quote}]}))
        });
        assert_eq!(updated.is_ok(), valid);
    }
    for quote in [
        "Hold the draft.\nWait for permission.",
        "Hold the draft. Wait for permission.",
    ] {
        let next = carry
            .summarize(1, None, |input, _, _| {
                assert!(!input.contains("me@example.com"));
                Ok(json!({"lines":[
                    {"item":"4","text":"hold","quote":quote},
                    {"item":"6","text":"color","quote":"blue cover"}
                ]}))
            })
            .unwrap();
        record.summary = Some(next);
        let text = record.carried().unwrap();
        check(&text);
        assert!(text.contains("#1:6 color") && text.contains("newest correction"));
    }
}

#[test]
fn one_good_citation_cannot_cover_an_unidentifiable_source() {
    use serde_json::json;

    let mut carry = crate::desk::Carry::default();
    carry.read_delta(&[
        user(2, "on hold", 2),
        user(3, "Workshop", 3),
        user(4, &"x".repeat(33000), 4),
        user(5, "recent", 5),
    ]);
    for invalid in [
        json!({"item":"99","text":"unrelated","quote":"on hold"}),
        json!({"item":"?","text":"unknown","quote":"on hold"}),
        json!({"quote":"on hold"}),
    ] {
        let result = carry.summarize(1, None, |_, _, _| {
            Ok(json!({"lines":[invalid, {"item":"3","text":"title","quote":"Workshop"}]}))
        });
        assert!(result.is_err());
    }
}

#[test]
fn a_single_long_reply_cannot_block_the_next_update_or_join_unrelated_quotes() {
    let large = format!(
        "keep this{}middle{}draft only",
        "한".repeat(14000),
        "글".repeat(14000)
    );
    let mut carry = crate::desk::Carry::default();
    carry.read_delta(&[reply(7, &large, vec![]), user(5, "latest correction", 8)]);
    let summary = carry
        .summarize(1, None, |input, _, cover| {
            assert_eq!(cover, 7);
            let request: serde_json::Value = serde_json::from_str(&input).unwrap();
            let rows = request["messages"].as_array().unwrap();
            assert_eq!(rows.len(), 2);
            let start = rows[0]["words"].as_str().unwrap();
            let end = rows[1]["words"].as_str().unwrap();
            assert!(start.starts_with("keep this") && end.ends_with("draft only"));
            assert!(start.len() + end.len() <= 65536);
            assert!(!input.contains("middle") && !input.contains("latest correction"));
            Ok(serde_json::json!({"lines":[{"item":"7","text":"wait","quote":"draft only"}]}))
        })
        .unwrap();
    assert_eq!(summary.text, "#1:7 wait “draft only”");
    // An excerpt cannot stand in for a misquoted whole message.
    let spliced = carry.summarize(1, None, |_, _, _| {
        Ok(serde_json::json!({"lines":[
            {"item":"7","text":"reject the splice","quote":"한글"},
            {"item":"7","text":"wait","quote":"draft only"}
        ]}))
    });
    assert!(spliced.is_err());
}

/// PRD bot-to-bot-talk 5 (옛 Hide가 새 스레드 파일을 읽음): a line an older
/// Hide wrote names no lead, guest, host or talk, so it is its room bot's
/// thread, run by that bot's seat, with no talk; and a line with none of
/// them writes none of their keys, so the bytes an older Hide reads of every
/// thread no bot called in stay the ones it wrote.
#[test]
fn an_older_line_is_its_room_bot_s_thread_and_a_plain_line_writes_no_talk() {
    let read: ThreadIndex = decode(OLDER_INDEX.as_bytes()).unwrap();
    for line in &read.lines {
        assert_eq!(line.lead, None);
        assert_eq!(line.guest, None);
        assert_eq!(line.host, None);
        assert_eq!(line.talk, None);
        assert!(line.away.is_empty() && line.asked.is_none());
        assert_eq!(line.seat_bot(), line.bot.as_deref());
        assert!(!line.is_guest_seat());
    }
    let mut plain = ThreadLine::new(1, Some(AdapterId::CLAUDE), "글", &[]);
    plain.number = 1;
    plain.bot = Some("b1".into());
    let text = serde_json::to_string(&plain).unwrap();
    for key in [
        "\"lead\"",
        "\"guest\"",
        "\"host\"",
        "\"talk\"",
        "\"away\"",
        "\"asked\"",
    ] {
        assert!(!text.contains(key), "{key} in {text}");
    }
}

/// Mission-194, M8: an older Hide reads a thread of several guests as one of
/// its first guest, and the index it writes names that one alone; the others
/// take part again once this Hide reads it, each in its own seat.
#[test]
fn a_thread_s_guests_come_back_from_an_index_an_older_hide_wrote() {
    let root = tempfile::tempdir().unwrap();
    let threads = root.path().join("desk/threads");
    let file = root.path().join("desk/desk.json");
    std::fs::create_dir_all(&threads).unwrap();
    let plain = |number: u64| {
        let mut line = ThreadLine::new(number, Some(AdapterId::CLAUDE), "", &[]);
        line.number = number;
        line
    };
    let mut host = plain(1);
    let mut lines = Vec::new();
    for (bot, seat) in [("b1", 2), ("b2", 3), ("b3", 4)] {
        let mut line = plain(seat);
        line.lead = Some(bot.into());
        line.host = Some(1);
        lines.push(line);
        host.add_guest(super::talk::ThreadGuest {
            bot: bot.into(),
            line: seat,
            read: 9,
            owed: Vec::new(),
        });
    }
    // One more works on another device, where its seat is.
    let build = super::away::away_id("mini", "b1");
    host.away = vec![super::away::AwayBot {
        id: build.clone(),
        device: "맥미니".into(),
        name: "빌드".into(),
        look: None,
        seat: Some(super::away::AwaySeat {
            key: "a1".repeat(32),
            seat: "1.1".into(),
            read: 9,
            handed: 1,
            said: Vec::new(),
            state: None,
            agent: None,
            model: None,
            effort: None,
            cards: Vec::new(),
            stop: None,
            told: None,
        }),
    }];
    host.add_guest(super::talk::ThreadGuest {
        bot: build.clone(),
        line: super::away::ELSEWHERE,
        read: 9,
        owed: Vec::new(),
    });
    assert_eq!(written(host.clone()), host);
    lines.insert(0, host);
    let index = ThreadIndex {
        next_number: 5,
        migrated: None,
        bots: true,
        lines,
    };
    let bytes = encode(&ThreadFile::index(index)).unwrap();
    let mut older: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let line = older["lines"][0].as_object_mut().unwrap();
    assert_eq!(line["guest"]["bot"], "b1", "the one an older Hide reads");
    assert!(line.remove("more_guests").is_some());
    std::fs::write(
        hide_kit::layout::desk_threads_index(&threads),
        older.to_string(),
    )
    .unwrap();

    let restored = restore(
        &threads,
        &file,
        &backup_of(&file),
        &mut Stored::default(),
        None,
        &mut LeftRooms::default(),
    );
    let seats: Vec<(&str, u64, u64)> = restored.index.lines[0]
        .guests()
        .map(|guest| (guest.bot.as_str(), guest.line, guest.read))
        .collect();
    let back = (build.as_str(), super::away::ELSEWHERE, 0);
    assert_eq!(seats, [("b1", 2, 9), ("b2", 3, 0), ("b3", 4, 0), back]);
}

/// PRD bot-other-device 4 (옛 형식): a thread with a bot of another device and
/// the hidden seat of one, each across its file; and what a Hide from before
/// them reads of both: a lead that is no bot of its own machine, which it
/// shows as the room's, a guest with no seat here, and a seat of no thread it
/// has, which it lists nowhere.
#[test]
fn a_thread_with_a_bot_of_another_device_is_kept_and_an_older_hide_reads_past_it() {
    use super::away::{
        AskedEnd, AskedSaid, AskedSeat, AwayBot, AwaySaid, AwaySeat, ELSEWHERE, away_id,
    };
    let mut line = ThreadLine::new(1, None, "글", &[]);
    line.number = 7;
    line.lead = Some(away_id("mini", "b1"));
    line.away = vec![
        AwayBot {
            id: away_id("mini", "b1"),
            device: "맥미니".into(),
            name: "빌드".into(),
            look: None,
            seat: Some(AwaySeat {
                key: "a1".repeat(32),
                seat: "7.1".into(),
                read: 2,
                handed: 1,
                said: vec![AwaySaid {
                    id: "7.1/2".into(),
                    item: 2,
                    since: 0,
                    taken: true,
                    called: false,
                    lost: Some(crate::model::DeskLostWork { at_unix_ms: 12 }),
                }],
                state: Some(hide_peer_protocol::bots::SeatState::Thinking),
                agent: Some("claude".into()),
                model: Some("Sonnet 5.5".into()),
                effort: None,
                cards: vec![super::away::AwayCard {
                    id: "5.12".into(),
                    item: 6,
                    since_ms: 12,
                    answer: Some((
                        "7.1/answer/6".into(),
                        hide_peer_protocol::bots::Answer {
                            to: "5.12".into(),
                            option: Some("allow".into()),
                            text: None,
                        },
                    )),
                }],
                stop: None,
                told: None,
            }),
        },
        AwayBot {
            id: away_id("pc", "b1"),
            device: "PC".into(),
            name: "시험".into(),
            look: None,
            seat: None,
        },
    ];
    assert_eq!(written(line.clone()), line);

    let mut seat = ThreadLine::new(1, Some(AdapterId::CLAUDE), "", &[]);
    seat.number = 8;
    seat.host = Some(ELSEWHERE);
    seat.asked = Some(AskedSeat {
        key: "b2".repeat(32),
        seat: "151.1".into(),
        thread: 151,
        said: vec![
            AskedSaid {
                id: "151.1/1".into(),
                item: 1,
                end: Some(AskedEnd::Told),
            },
            AskedSaid {
                id: "151.1/3".into(),
                item: 3,
                end: Some(AskedEnd::Reply {
                    id: "151.1/3/end".into(),
                    item: Some(4),
                    reason: None,
                    cut: false,
                }),
            },
        ],
        stopped: Some("151.1/stop/1".into()),
        behind: true,
    });
    assert_eq!(written(seat.clone()), seat);
    assert!(!seat.listed() && seat.host_here().is_none());

    /// The fields a Hide from before bots of other devices reads a line by.
    #[derive(serde::Deserialize)]
    struct Earlier {
        lead: Option<String>,
        host: Option<u64>,
        agent: Option<AdapterId>,
    }
    let earlier =
        |line: &ThreadLine| serde_json::from_value::<Earlier>(serde_json::to_value(line).unwrap());
    let read = earlier(&line).unwrap();
    let own = crate::desk::bots::BotList::of(&crate::desk::Stored::default());
    assert!(
        own.get(read.lead.as_deref().unwrap()).is_none(),
        "it names no bot of the reader's own"
    );
    assert_eq!(read.agent, None);
    assert!(earlier(&seat).unwrap().host.is_some(), "on no list there");
}

/// PRD bot-to-bot-talk 5 (재시작, 업데이트 중): a thread's lead, its guest's
/// seat, the guest line's host and its talk with the count it used are on
/// its index line, so a restart reads them back as they were, and the same
/// call retried after it answers the call it made and counts nothing more.
#[test]
fn a_talk_and_its_bots_are_kept_across_the_index_and_a_retry_after_counts_once() {
    use super::talk::{Called, TalkStart, ThreadGuest, ThreadTalk};
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "글", &[]);
    line.number = 7;
    line.lead = Some("b2".into());
    line.guest = Some(ThreadGuest {
        bot: "b3".into(),
        line: 8,
        read: 4,
        owed: vec![5],
    });
    let mut talk = ThreadTalk::new(
        TalkStart::Message {
            thread: 1,
            item: 12,
        },
        6,
    );
    talk.expect = Some("공지 문구 한 줄".into());
    assert_eq!(talk.call("hide", "b2", "open-1"), Ok(Called::New(1)));
    talk.placed("hide", "open-1", 2);
    assert_eq!(talk.call("b2", "hide", "ask-hide"), Ok(Called::New(2)));
    line.talk = Some(talk);
    let mut read = written(line.clone());
    assert_eq!(read, line);
    assert_eq!(read.seat_bot(), Some("b2"));
    let talk = read.talk.as_mut().unwrap();
    assert_eq!((talk.used, talk.left()), (2, 4));
    let Ok(Called::Again(again)) = talk.call("hide", "b2", "open-1") else {
        panic!("the call retried after a restart is the first one");
    };
    assert_eq!((again.n, again.item), (1, Some(2)));
    assert_eq!(talk.used, 2);
    let mut seat = ThreadLine::new(1, Some(AdapterId::CODEX), "", &[]);
    seat.number = 8;
    seat.host = Some(7);
    let seat = written(seat);
    assert!(seat.is_guest_seat());
    assert_eq!(seat.host, Some(7));
}

/// A thread with a bot of another device keeps that device's id and the key
/// of its connection, the hidden seat it asked for keeps the calling one's,
/// and `desk.json` keeps the bots each told and the seats to let go: written
/// by this build over every folder a release wrote, a second start changes
/// none of it and the loaders read it back (docs/TESTING.md, Upgrading a
/// released state folder). No release writes them yet.
#[test]
fn a_bot_of_another_device_over_a_released_state_folder_is_the_same_at_the_next_start() {
    use super::away::{AskedSeat, AwayBot, AwaySeat, ELSEWHERE, away_id};
    use crate::node_migration::upgrade_tests::{fixtures, second_start, started};
    use crate::runtime::{PeerBots, SeatGone};
    let key = "a1".repeat(32);
    let device = "de510000000000000000000000000002";
    let folders = fixtures();
    assert!(!folders.is_empty(), "no released state folder was found");
    for folder in folders {
        let tag = folder.file_name().unwrap().to_string_lossy().into_owned();
        let state = started(&folder);
        let desk = hide_kit::layout::desk_store(state.path());
        let threads = hide_kit::layout::desk_threads_dir(state.path());
        hide_platform::fs::private::create_dir_all(&threads).unwrap();

        let mut stored = crate::desk::DeskStore::new(desk.clone()).restore();
        stored.peer_bots = vec![PeerBots {
            key: key.clone(),
            bots: vec![hide_peer_protocol::bots::Bot {
                id: "b1".into(),
                name: "빌드".into(),
                look: None,
                role: Some("밤마다 빌드해요.".into()),
            }],
        }];
        stored.seats_gone = vec![SeatGone {
            key: key.clone(),
            seat: "3.1".into(),
        }];
        hide_platform::fs::atomic::write_file(
            &desk,
            &crate::desk::encode(&stored).unwrap(),
            hide_platform::fs::Access::Private,
        )
        .unwrap();

        let path = hide_kit::layout::desk_threads_index(&threads);
        let mut index: ThreadIndex = match std::fs::read(&path) {
            Ok(bytes) => decode(&bytes).unwrap(),
            Err(_) => ThreadIndex::default(),
        };
        let mut thread = ThreadLine::new(1, None, "글", &[]);
        thread.number = index.next_number;
        thread.lead = Some(away_id(device, "b1"));
        thread.away = vec![AwayBot {
            id: away_id(device, "b1"),
            device: "맥미니".into(),
            name: "빌드".into(),
            look: None,
            seat: Some(AwaySeat {
                key: key.clone(),
                seat: "7.1".into(),
                read: 0,
                handed: 0,
                said: Vec::new(),
                state: None,
                agent: None,
                model: None,
                effort: None,
                cards: Vec::new(),
                stop: None,
                told: None,
            }),
        }];
        let mut seat = ThreadLine::new(1, Some(AdapterId::CLAUDE), "", &[]);
        seat.number = index.next_number + 1;
        seat.host = Some(ELSEWHERE);
        seat.asked = Some(AskedSeat {
            key: key.clone(),
            seat: "151.1".into(),
            thread: 151,
            said: Vec::new(),
            stopped: None,
            behind: false,
        });
        let mut body = ThreadBody::lost(&mut thread);
        body.hear("7.1/1", Some(4));
        let file = hide_kit::layout::desk_thread_file(&threads, thread.number);
        write(&file, &ThreadFile::Body(Box::new(body.clone()))).unwrap();
        index.next_number += 2;
        index.lines.extend([thread.clone(), seat.clone()]);
        write(&path, &ThreadFile::index(index)).unwrap();

        assert_eq!(second_start(state.path()), Vec::<String>::new(), "{tag}");
        let read = crate::desk::DeskStore::new(desk).restore();
        assert_eq!(read.peer_bots, stored.peer_bots, "{tag}");
        assert_eq!(read.seats_gone, stored.seats_gone, "{tag}");
        let read: ThreadIndex = decode(&std::fs::read(&path).unwrap()).unwrap();
        assert!(read.lines.contains(&thread), "{tag}: the thread");
        assert!(read.lines.contains(&seat), "{tag}: the hidden seat");
        let read = decode_body(&std::fs::read(&file).unwrap(), thread.number).unwrap();
        assert_eq!(read.heard, body.heard, "{tag}");
    }
}

/// The files of a turn under way, both ways: one an older Hide left names no
/// mark and asks nothing, whatever it cut; and an older Hide reads past the
/// mark, of a turn that runs, of one that was cut and of a field a later
/// Hide adds to it, with the thread, its session and what waits in it.
#[test]
fn a_turn_s_mark_is_kept_and_an_older_file_and_an_older_hide_read_without_it() {
    use super::turn::ThreadTurn;
    let root = tempfile::tempdir().unwrap();
    let dir = hide_kit::layout::desk_threads_dir(root.path());
    std::fs::create_dir_all(&dir).unwrap();
    let mut line = ThreadLine::new(1, Some(AdapterId::CLAUDE), "일", &[]);
    line.number = 1;
    line.session = Some("s1".into());
    let mut body = ThreadBody::lost(&mut line);
    body.conversation.items = serde_json::from_value(serde_json::json!([
        {"kind": "user", "id": 1, "text": "일", "at_ms": 1, "mentions": []}
    ]))
    .unwrap();
    let save = |line: &ThreadLine, body: &ThreadBody| {
        let index = ThreadIndex {
            next_number: 2,
            migrated: None,
            bots: true,
            lines: vec![line.clone()],
        };
        write(
            &hide_kit::layout::desk_threads_index(&dir),
            &ThreadFile::index(index),
        )
        .unwrap();
        write(
            &hide_kit::layout::desk_thread_file(&dir, 1),
            &ThreadFile::Body(Box::new(body.clone())),
        )
        .unwrap();
    };
    let start = || {
        let restored = crate::desk::restore(root.path()).threads_restored;
        assert_eq!(restored.unreadable, None);
        let mut lines = restored.index.lines.into_iter();
        lines.find(|line| line.number == 1).expect("the thread")
    };
    save(&line, &body);
    assert_eq!(start().turn, None, "an older file asks nothing");

    line.turn = Some(ThreadTurn {
        message: Some(1),
        from: 2,
        ..ThreadTurn::default()
    });
    assert_eq!(written(line.clone()), line);
    save(&line, &body);
    let cut = start();
    assert!(cut.cut_turn().is_some());

    /// The fields a Hide from before the mark reads a line by.
    #[derive(serde::Deserialize)]
    struct Earlier {
        number: u64,
        session: Option<String>,
        queued: u32,
    }
    for line in [&line, &cut] {
        let mut value = serde_json::to_value(line).unwrap();
        let read: Earlier = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(
            (read.number, read.session.as_deref(), read.queued),
            (1, Some("s1"), 0)
        );
        value["turn"]["files"] = serde_json::json!(["later"]);
        let read: ThreadLine = serde_json::from_value(value).unwrap();
        assert_eq!(read.turn, line.turn);
    }
}
