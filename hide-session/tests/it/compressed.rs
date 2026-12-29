//! A rollout `Codex` compressed reads as the session it was: the same place in
//! every listing, the same stamp, and every kept position still good, with no
//! record read again.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use hide_agent_adapter::{AccountKey, AccountRef, Profile};
use hide_session::label_transcript::{self, LabelTranscriptRequest};
use hide_session::thread::{ThreadRead, ThreadRequest, read_pane_thread};
use hide_session::{
    Accounts, Agent, ConversationCheckpoint, ConversationCursor, SessionCatalog, SessionError,
    links, usage,
};
use serde_json::{Value, json};
use tempfile::TempDir;

const ID: &str = "0199a000-0000-7000-8000-0000000000aa";

struct Codex {
    _temp: TempDir,
    home: PathBuf,
    cwd: PathBuf,
    rollout: PathBuf,
}

fn message(role: &str, text: &str, second: u64) -> String {
    let kind = if role == "user" {
        "input_text"
    } else {
        "output_text"
    };
    format!(
        "{}\n",
        json!({"timestamp": format!("2026-10-11T00:00:{second:02}Z"), "type": "response_item",
            "payload": {"type": "message", "role": role,
                "content": [{"type": kind, "text": text}]}})
    )
}

impl Codex {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let cwd = temp.path().join("project");
        fs::create_dir_all(&cwd).unwrap();
        let cwd = hide_platform::fs::identity::canonical(cwd).unwrap();
        let folder = home.join(".codex/sessions/2026/10/11");
        fs::create_dir_all(&folder).unwrap();
        let home = hide_platform::fs::identity::canonical(home).unwrap();
        // One name at a time, as a walk names it on every system.
        let rollout = [".codex", "sessions", "2026", "10", "11"]
            .iter()
            .fold(home.clone(), |path, name| path.join(name))
            .join(format!("rollout-2026-10-11T00-00-00-{ID}.jsonl"));
        let meta = json!({"timestamp": "2026-10-11T00:00:00Z", "type": "session_meta",
            "payload": {"id": ID, "timestamp": "2026-10-11T00:00:00Z", "cwd": cwd,
                "originator": "codex_cli_rs", "cli_version": "0.180.0", "source": "cli"}});
        let usage = json!({"timestamp": "2026-10-11T00:00:03Z", "type": "event_msg",
            "payload": {"type": "token_count", "info": {"last_token_usage":
                {"input_tokens": 10, "output_tokens": 5, "total_tokens": 15},
                "total_token_usage":
                {"input_tokens": 10, "output_tokens": 5, "total_tokens": 15}}}});
        let turn = json!({"type": "turn_context", "payload": {"model": "model-a"}});
        fs::write(
            &rollout,
            format!(
                "{meta}\n{turn}\n{}{}{usage}\n",
                message("user", "Add a login page", 1),
                message("assistant", "Added it", 2),
            ),
        )
        .unwrap();
        Self {
            _temp: temp,
            home,
            cwd,
            rollout,
        }
    }

    fn accounts(&self) -> Accounts {
        Accounts::new(&self.home)
    }

    fn compressed(&self) -> PathBuf {
        PathBuf::from(format!("{}.zst", self.rollout.display()))
    }

    /// What `Codex` does to a rollout a week old: one zstd frame that states
    /// its size, the time kept, the plain file removed.
    fn compress(&self) {
        let plain = fs::read(&self.rollout).unwrap();
        let modified = fs::metadata(&self.rollout).unwrap().modified().unwrap();
        let mut file = fs::File::create(self.compressed()).unwrap();
        file.write_all(&zstd::bulk::compress(&plain, 3).unwrap())
            .unwrap();
        file.set_modified(modified).unwrap();
        fs::remove_file(&self.rollout).unwrap();
    }

    /// What `Codex` does before it appends to a compressed rollout, and the
    /// records it appends.
    fn resume(&self, appended: &str) {
        let mut plain = zstd::decode_all(fs::read(self.compressed()).unwrap().as_slice()).unwrap();
        plain.extend_from_slice(appended.as_bytes());
        fs::write(&self.rollout, plain).unwrap();
        fs::remove_file(self.compressed()).unwrap();
    }

    /// What every reader that compares a session between two looks holds of
    /// it.
    fn looks(&self) -> Value {
        let accounts = self.accounts();
        let project = hide_project::resolve(&self.cwd, "local").unwrap();
        let listed = SessionCatalog::new(&accounts, "local")
            .project_sessions(&project)
            .unwrap();
        assert!(listed.refusals.is_empty(), "{:?}", listed.refusals);
        let linked = links::candidates(&accounts, 0, None).unwrap().files;
        json!({
            "sessions": listed.sessions,
            "links": linked.iter().map(|file| (&file.path, &file.stamp)).collect::<Vec<_>>(),
            "usage": usage::list(&accounts, Agent::Codex, 0).unwrap().files,
            "stamp": hide_session::stamp::stamp_at(&self.rollout),
            "metadata": hide_session::session_file_metadata(&self.rollout).unwrap().0,
        })
    }
}

#[test]
fn a_compressed_rollout_is_listed_once_and_looks_as_it_did_plain() {
    let codex = Codex::new();
    let plain = codex.looks();
    assert_eq!(plain["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(plain["sessions"][0]["event_count"], 2);
    assert_eq!(plain["sessions"][0]["locator"], json!(codex.rollout));

    codex.compress();

    assert_eq!(codex.looks(), plain);
}

#[test]
fn a_rollout_first_met_compressed_is_listed_with_its_records() {
    let codex = Codex::new();
    codex.compress();
    let first = codex.looks();
    assert_eq!(first["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(first["sessions"][0]["event_count"], 2);
    assert_eq!(first["sessions"][0]["locator"], json!(codex.rollout));
}

#[test]
fn a_damaged_compressed_rollout_does_not_hold_the_usage_listing_incomplete() {
    let codex = Codex::new();
    let other = codex
        .rollout
        .with_file_name("rollout-2026-10-11T00-00-01-0199a000-0000-7000-8000-0000000000bb.jsonl");
    fs::write(format!("{}.zst", other.display()), "").unwrap();
    let listed = usage::list(&codex.accounts(), Agent::Codex, 0).unwrap();
    assert_eq!(listed.files.len(), 1);
    assert_eq!(listed.skipped, 0);
}

#[test]
fn a_position_kept_of_a_rollout_holds_when_it_is_compressed_and_resumed() {
    let codex = Codex::new();
    let mut cursor = ConversationCursor::new();
    assert_eq!(
        cursor
            .read(Agent::Codex, &codex.rollout)
            .unwrap()
            .events
            .len(),
        2
    );
    let own = serde_json::to_value(cursor.checkpoint()).unwrap();
    // A release that could not read compressed rollouts kept the identity of
    // the plain file on disk.
    let mut earlier = own.clone();
    earlier["cursor"]["identity"] = json!({"first": 1, "second": 2, "high": 0});

    codex.compress();
    for kept in [&own, &earlier] {
        let kept: ConversationCheckpoint = serde_json::from_value(kept.clone()).unwrap();
        let mut cursor = ConversationCursor::restore(kept.clone());
        let read = cursor.read(Agent::Codex, &codex.rollout).unwrap();
        assert_eq!(read.rescan_reason, None);
        assert!(read.events.is_empty());
        assert_eq!(cursor.checkpoint().offset(), kept.offset());
    }

    codex.resume(&message("user", "Add a logout button", 4));
    for kept in [own, earlier] {
        let mut cursor = ConversationCursor::restore(serde_json::from_value(kept).unwrap());
        let read = cursor.read(Agent::Codex, &codex.rollout).unwrap();
        assert_eq!(read.rescan_reason, None);
        let texts: Vec<_> = read
            .events
            .iter()
            .map(|event| event.text.as_str())
            .collect();
        assert_eq!(texts, ["Add a logout button"]);
    }
}

#[test]
fn usage_counted_from_a_plain_rollout_is_not_counted_again_from_its_compressed_form() {
    let codex = Codex::new();
    let accounts = codex.accounts();
    let first = usage::read(&accounts, Agent::Codex, &codex.rollout, None).unwrap();
    assert_eq!(first.events.len(), 1);
    let mut earlier = serde_json::to_value(&first.checkpoint).unwrap();
    earlier["identity"] = json!("1:2");

    codex.compress();

    for kept in [first.checkpoint, serde_json::from_value(earlier).unwrap()] {
        let again = usage::read(&accounts, Agent::Codex, &codex.rollout, Some(kept)).unwrap();
        assert!(!again.rescanned);
        assert!(again.events.is_empty());
    }
    let cold = usage::read(&accounts, Agent::Codex, &codex.rollout, None).unwrap();
    assert_eq!(cold.events.len(), 1);
}

#[test]
fn a_compressed_rollout_answers_a_thread_page_and_a_label_read_by_its_id() {
    let codex = Codex::new();
    let thread = ThreadRequest {
        agent: Agent::Codex,
        reference_kind: "id".into(),
        reference_value: ID.into(),
        cwd: Some(codex.cwd.to_string_lossy().into_owned()),
        account: AccountKey::Default,
        read: ThreadRead::Newest,
    };
    let label = LabelTranscriptRequest {
        agent: Agent::Codex,
        reference_kind: "path".into(),
        reference_value: codex.rollout.to_string_lossy().into_owned(),
        cwd: thread.cwd.clone(),
        account: AccountKey::Default,
        checkpoint: None,
        subagents: Default::default(),
        turns: None,
        tools: None,
    };
    let accounts = codex.accounts();
    let plain_page = read_pane_thread(&accounts, &thread).unwrap();
    let plain_label = label_transcript::read(&accounts, &label).unwrap();

    codex.compress();

    let page = read_pane_thread(&accounts, &thread).unwrap();
    assert_eq!(page.updates, plain_page.updates);
    assert_eq!(page.end, plain_page.end);
    let again = label_transcript::read(&accounts, &label).unwrap();
    assert_eq!(again.events, plain_label.events);
    assert_eq!(again.confirmed, plain_label.confirmed);
}

#[test]
fn a_compressed_rollout_is_read_in_a_profiles_account() {
    let codex = Codex::new();
    let profile = Profile {
        account: Some(AccountRef::Folder(
            codex.home.join("work").to_str().unwrap().to_owned(),
        )),
        ..Profile::builtin_default("codex")
    };
    let folder = codex.home.join("work/sessions/2026/10/11");
    fs::create_dir_all(&folder).unwrap();
    let moved = folder.join(codex.rollout.file_name().unwrap());
    fs::rename(&codex.rollout, &moved).unwrap();
    let codex = Codex {
        rollout: moved,
        ..codex
    };
    codex.compress();
    let accounts = Accounts::new(&codex.home).with_profiles([&profile]);
    let proven =
        hide_session::confirm_session_file(&accounts, Agent::Codex, &codex.rollout, Some(ID), None)
            .unwrap();
    assert_eq!(proven.native_session_id.as_deref(), Some(ID));
}

#[test]
fn listing_folders_decodes_only_the_head_of_a_compressed_rollout() {
    let codex = Codex::new();
    let filler = message("assistant", &"x".repeat(600 * 1024), 5);
    fs::OpenOptions::new()
        .append(true)
        .open(&codex.rollout)
        .unwrap()
        .write_all(filler.as_bytes())
        .unwrap();
    // Bytes no compressor shortens, so the end of the frame is in a late block.
    let mut state = 1_u32;
    let noise: String = (0..600 * 1024)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            char::from(b'a' + (state % 26) as u8)
        })
        .collect();
    fs::OpenOptions::new()
        .append(true)
        .open(&codex.rollout)
        .unwrap()
        .write_all(message("assistant", &noise, 6).as_bytes())
        .unwrap();
    codex.compress();
    // Cut the frame's end off: a reader of the whole file fails on it.
    let bytes = fs::read(codex.compressed()).unwrap();
    fs::write(codex.compressed(), &bytes[..bytes.len() - 1024]).unwrap();
    assert!(hide_session::read_tail(&codex.rollout, 1024).is_err());

    let worked = SessionCatalog::new(&codex.accounts(), "local").worked_folders(
        0,
        std::time::Instant::now() + std::time::Duration::from_secs(3600),
    );
    assert_eq!(worked.folders.len(), 1);
    assert_eq!(worked.folders[0].cwd, codex.cwd);
}

#[test]
fn a_rollout_that_would_decode_past_the_cap_is_refused_for_its_size() {
    let codex = Codex::new();
    fs::remove_file(&codex.rollout).unwrap();
    // A frame header alone that states a terabyte, then an empty last block.
    let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0xe0];
    frame.extend((1_u64 << 40).to_le_bytes());
    frame.extend([1, 0, 0]);
    fs::write(codex.compressed(), frame).unwrap();

    let refused = hide_session::read_tail(&codex.rollout, 1024).unwrap_err();

    assert!(
        matches!(
            refused,
            SessionError::Capacity {
                resource: "file_bytes",
                ..
            }
        ),
        "{refused:?}"
    );
}
