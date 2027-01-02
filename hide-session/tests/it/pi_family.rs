//! A program of Pi's family that is read by Pi's reader and writes what Pi
//! does not: a header past version 3 that names the title, `header_patch`
//! records that change it, and a checkout's sessions in a folder named by a
//! digest of its path (Gajae-Code 0.24.1,
//! `tests/fixtures/adapters/gjc-0.24.1/README.md`).

use std::fs;
use std::path::{Path, PathBuf};

use hide_session::label_transcript::{
    LabelEventKind, LabelTranscript, LabelTranscriptRequest, read,
};
use hide_session::thread::{read_thread, read_thread_from};
use hide_session::{Accounts, Agent, ReadRefusal, SessionReadScope};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const ID: &str = "gjc-native-a";

/// The name that program gives the folder of `cwd`'s sessions, by its own
/// rule written out apart from the reader's: `v2-` and the SHA-256 of the
/// checkout's identity as unpadded lowercase base32.
fn scoped(cwd: &Path) -> String {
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
    format!("v2-{name}")
}

struct Native {
    home: tempfile::TempDir,
    cwd: PathBuf,
    path: PathBuf,
    request: LabelTranscriptRequest,
}

impl Native {
    /// The shared sample in the folder `named` gives its checkout, its
    /// header changed by `header`.
    fn new(named: impl FnOnce(&Path) -> String, header: impl FnOnce(&mut Value)) -> Self {
        let home = tempfile::tempdir().unwrap();
        let cwd = home.path().join("checkout");
        fs::create_dir(&cwd).unwrap();
        let cwd = hide_platform::fs::identity::canonical(cwd).unwrap();
        let path = home
            .path()
            .join(".pi/agent/sessions")
            .join(named(&cwd))
            .join("time_not-the-id.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = fs::read_to_string(crate::adapters::fixtures().join("gjc-0.24.1/session.jsonl"))
            .unwrap();
        let (first, rest) = text.split_once('\n').unwrap();
        let mut first: Value = serde_json::from_str(first).unwrap();
        first["cwd"] = json!(cwd);
        header(&mut first);
        fs::write(&path, format!("{first}\n{rest}")).unwrap();
        let request = LabelTranscriptRequest {
            account: Default::default(),
            agent: Agent::Pi,
            reference_kind: "id".to_owned(),
            reference_value: ID.to_owned(),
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

    /// Puts `text` in the session's place as that program does: a new file,
    /// renamed over the old one.
    fn replace(&self, text: &str) {
        let next = self.path.with_extension("next");
        fs::write(&next, text).unwrap();
        fs::rename(&next, &self.path).unwrap();
    }
}

fn said(role: &str, text: &str) -> Value {
    json!({"type":"message","id":"b0000001","parentId":"a000000b",
        "timestamp":"2026-10-03T01:03:00.000Z",
        "message":{"role":role,"content":[{"type":"text","text":text}],"attribution":"user","stopReason":"stop"}})
}

#[test]
fn a_session_in_the_folder_named_by_its_checkouts_digest_is_found_and_read_as_pis() {
    let native = Native::new(scoped, |_| {});
    let transcript = native.read().unwrap();
    assert_eq!(transcript.confirmed.native_session_id.as_deref(), Some(ID));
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
    assert_eq!(people[0].text, "요청 보기를 만들어줘\n긴 요청의 둘째 줄");
    // The conversation a window draws is read from the same file.
    let scope = SessionReadScope {
        id: ID.to_owned(),
        cwd: native.cwd.display().to_string(),
    };
    let page = read_thread(
        &native.accounts(),
        Agent::Pi,
        Some(&native.path),
        &scope,
        None,
    );
    assert!(page.is_ok(), "{:?}", page.err());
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

#[test]
fn a_file_in_a_folder_that_is_neither_name_of_its_checkout_is_not_the_checkouts() {
    // The digest of another path, and a name that only looks like one.
    for named in [scoped(Path::new("/")), "v2-aaaa".to_owned()] {
        let native = Native::new(|_| named.clone(), |_| {});
        let by_path = LabelTranscriptRequest {
            reference_kind: "path".to_owned(),
            reference_value: native.path.display().to_string(),
            ..native.request.clone()
        };
        assert!(native.read().is_err(), "{named}");
        assert!(read(&native.accounts(), &by_path).is_err(), "{named}");
    }
}

#[test]
fn a_header_is_known_from_version_3_to_6_and_no_other() {
    for (version, known) in [
        (2, false),
        (3, true),
        (4, true),
        (5, true),
        (6, true),
        (7, false),
    ] {
        let native = Native::new(scoped, |header| header["version"] = json!(version));
        assert_eq!(native.read().is_ok(), known, "{version}");
    }
}

#[test]
fn a_header_past_version_3_names_the_title_and_a_patch_after_it_the_one_that_took_its_place() {
    let text =
        fs::read_to_string(crate::adapters::fixtures().join("gjc-0.24.1/renamed.jsonl")).unwrap();
    let renamed = hide_session::parse_events(Agent::Pi, &text);
    assert_eq!(
        renamed.custom_title.as_deref(),
        Some("Third longer name here for size")
    );
    assert_eq!(renamed.title.as_deref(), Some(""));
    // The header alone: the operator's name, and the program's own.
    let header = format!("{}\n", text.lines().next().unwrap());
    let alone = hide_session::parse_events(Agent::Pi, &header);
    assert_eq!(alone.custom_title.as_deref(), Some("Hand title"));
    let own = header.replace(r#""titleSource":"user""#, r#""titleSource":"auto""#);
    let own = hide_session::parse_events(Agent::Pi, &own);
    assert_eq!(
        (own.title.as_deref(), own.custom_title.as_deref()),
        (Some("Hand title"), Some(""))
    );
    // Pi's own header names no title, whatever it carries, and omp reads no patch.
    let pi = header.replace(r#""version":5"#, r#""version":3"#);
    assert_eq!(
        hide_session::parse_events(Agent::Pi, &pi).custom_title,
        None
    );
    let omp = hide_session::parse_events(
        Agent::Omp,
        &text.replace(r#""version":5"#, r#""version":3"#),
    );
    assert_eq!(omp.custom_title.as_deref(), Some("Hand title"));
}

/// That program puts a new file in its session's place with every record
/// (0.24.1 on macOS, a new inode each time). A file is told by what the disk
/// says of it, so a reader's place in the old one is no place in the new:
/// the page a window holds is refused as stale, newer and older alike, and
/// what is read then is the new file whole, with more records or with fewer,
/// never a record it no longer has and never two files' joined. The label
/// reader starts over too, and finds the letter Hide handed in again.
#[test]
fn a_file_replaced_with_every_record_is_read_anew_whole_and_never_joined_to_the_old_one() {
    let mut native = Native::new(scoped, |_| {});
    let accounts = native.accounts();
    let scope = SessionReadScope {
        id: ID.to_owned(),
        cwd: native.cwd.display().to_string(),
    };
    let newest = || read_thread(&accounts, Agent::Pi, Some(&native.path), &scope, None).unwrap();
    let stale = |page: &hide_session::thread::ThreadPage| {
        let newer = read_thread_from(&accounts, Agent::Pi, Some(&native.path), &scope, &page.end);
        let older = read_thread(
            &accounts,
            Agent::Pi,
            Some(&native.path),
            &scope,
            Some(&page.start),
        );
        for read in [newer.map(|_| ()), older.map(|_| ())] {
            assert_eq!(
                read.unwrap_err(),
                ReadRefusal::Refused("thread_cursor_stale".into())
            );
        }
    };
    let letters = |transcript: &LabelTranscript| {
        transcript
            .events
            .iter()
            .filter(|event| event.sender.as_deref() == Some("ci-lead"))
            .count()
    };
    let base = fs::read_to_string(&native.path).unwrap();
    let first = native.read().unwrap();
    assert_eq!((first.rescanned.as_deref(), letters(&first)), (None, 1));
    let page = newest();

    // With more records.
    let more = format!(
        "{base}{}\n{}\n",
        said("user", "one more thing"),
        said("assistant", "done")
    );
    native.replace(&more);
    stale(&page);
    let longer = newest();
    assert_eq!(longer.updates.len(), page.updates.len() + 2);
    native.request.checkpoint = Some(first.checkpoint);
    let next = native.read().unwrap();
    assert!(next.rescanned.is_some());
    assert_eq!(letters(&next), 1, "the letter's record is found again");
    assert!(
        next.events
            .iter()
            .any(|event| event.text == "one more thing")
    );

    // By a shorter one: the file as it first was.
    native.replace(&base);
    stale(&longer);
    let shorter = newest();
    assert_eq!(shorter.updates, page.updates);
    native.request.checkpoint = Some(next.checkpoint);
    let last = native.read().unwrap();
    assert!(last.rescanned.is_some());
    assert_eq!(letters(&last), 1);
    assert!(
        !last
            .events
            .iter()
            .any(|event| event.text == "one more thing")
    );
}
