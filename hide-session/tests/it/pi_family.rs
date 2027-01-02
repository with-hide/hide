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

/// The folder Pi itself names for a checkout.
fn pi_name(cwd: &Path) -> String {
    let spelling = cwd.to_string_lossy();
    let spelling = spelling.strip_prefix(['/', '\\']).unwrap_or(&spelling);
    let encoded: String = spelling
        .chars()
        .map(|ch| {
            if matches!(ch, '/' | '\\' | ':') {
                '-'
            } else {
                ch
            }
        })
        .collect();
    format!("--{encoded}--")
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
        (
            transcript.title.as_deref(),
            transcript.custom_title.as_deref()
        ),
        (Some("요청 보기 만들기"), None),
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
        // The same file in the folder its checkout is named by is read, by
        // its id and by its path.
        let folder = native
            .path
            .parent()
            .unwrap()
            .with_file_name(scoped(&native.cwd));
        fs::rename(native.path.parent().unwrap(), &folder).unwrap();
        let moved = folder.join(native.path.file_name().unwrap());
        let by_path = LabelTranscriptRequest {
            reference_value: moved.display().to_string(),
            ..by_path
        };
        assert!(native.read().is_ok(), "{named}");
        assert!(read(&native.accounts(), &by_path).is_ok(), "{named}");
    }
    // In the right folder, a header that says another checkout proves nothing:
    // the folder is the name of the checkout asked for, and the header is not.
    let elsewhere = tempfile::tempdir().unwrap();
    let native = Native::new(scoped, |header| header["cwd"] = json!(elsewhere.path()));
    let by_path = LabelTranscriptRequest {
        reference_kind: "path".to_owned(),
        reference_value: native.path.display().to_string(),
        ..native.request.clone()
    };
    assert!(native.read().is_err());
    assert!(read(&native.accounts(), &by_path).is_err());
}

#[test]
fn a_header_is_known_from_version_3_to_6_and_no_other() {
    for (version, known) in [(2, false), (3, true), (4, true), (5, true), (7, false)] {
        let native = Native::new(scoped, |header| header["version"] = json!(version));
        assert_eq!(native.read().is_ok(), known, "{version}");
    }
    // A 6 is a session held to its folder, and its own program refuses one
    // that does not say so.
    for (scope, known) in [
        (json!("cwd"), true),
        (json!("home"), false),
        (Value::Null, false),
    ] {
        let native = Native::new(scoped, |header| {
            header["version"] = json!(6);
            header["filesystemScope"] = scope.clone();
        });
        assert_eq!(native.read().is_ok(), known, "{scope}");
    }
}

/// The title Hide shows for such a session, as the label reader hands it to
/// the row: in Pi's one slot for a name, whoever gave it, so that a name the
/// person gave is not an empty title with the name beside it, which the row
/// reads as no name.
#[test]
fn a_header_past_version_3_names_the_title_and_a_patch_after_it_the_one_that_took_its_place() {
    let text =
        fs::read_to_string(crate::adapters::fixtures().join("gjc-0.24.1/renamed.jsonl")).unwrap();
    let titles = |agent, text: &str| {
        let parsed = hide_session::parse_events(agent, text);
        (parsed.title, parsed.custom_title)
    };
    let named = |name: &str| (Some(name.to_owned()), None);
    assert_eq!(
        titles(Agent::Pi, &text),
        named("Third longer name here for size")
    );
    // The header alone: the person's name, and the program's own.
    let header = format!("{}\n", text.lines().next().unwrap());
    assert_eq!(titles(Agent::Pi, &header), named("Hand title"));
    let own = header.replace(r#""titleSource":"user""#, r#""titleSource":"auto""#);
    assert_ne!(own, header);
    assert_eq!(titles(Agent::Pi, &own), named("Hand title"));
    // A patch that names no title leaves it, an empty one clears it, and one
    // that is no title is not read.
    let patched =
        |patch: &str| format!("{header}{{\"type\":\"header_patch\",\"patch\":{patch}}}\n");
    for kept in [
        r#"{"titleSource":"auto"}"#,
        r#"{"title":7}"#,
        r#""title""#,
        r#"{"starred":true}"#,
    ] {
        assert_eq!(
            titles(Agent::Pi, &patched(kept)),
            named("Hand title"),
            "{kept}"
        );
    }
    assert_eq!(
        titles(Agent::Pi, &patched(r#"{"title":"Next"}"#)),
        named("Next")
    );
    assert_eq!(titles(Agent::Pi, &patched(r#"{"title":""}"#)), named(""));
    // Pi's own header names no title, whatever it carries. A patch is read
    // wherever it stands, as a reader that goes on from the middle of a file
    // meets it, with no header before it.
    let pi = header.replace(r#""version":5"#, r#""version":3"#);
    assert_ne!(pi, header);
    assert_eq!(titles(Agent::Pi, &pi), (None, None));
    let after = hide_session::parse_events_at(
        Agent::Pi,
        &patched(r#"{"title":"Next"}"#)[header.len()..],
        header.len() as u64,
    );
    assert_eq!((after.title, after.custom_title), named("Next"));
    // omp reads no patch, and its header as it did.
    assert_eq!(
        titles(
            Agent::Omp,
            &text.replace(r#""version":5"#, r#""version":3"#)
        ),
        (Some(String::new()), Some("Hand title".to_owned()))
    );

    // Through the label reader, as the row is fed: the header's name, the
    // name that took its place in a new file, and none after it was cleared.
    let native = Native::new(scoped, |header| {
        header["title"] = json!("Hand title");
        header["titleSource"] = json!("user");
    });
    let shown = |native: &Native| {
        let read = native.read().unwrap();
        read.title.or(read.custom_title)
    };
    let whole = fs::read_to_string(&native.path).unwrap();
    let (first, _) = whole.split_once('\n').unwrap();
    native.replace(&format!("{first}\n"));
    assert_eq!(shown(&native).as_deref(), Some("Hand title"));
    let renamed = format!(
        "{first}\n{{\"type\":\"header_patch\",\"patch\":{{\"title\":\"By hand\",\"titleSource\":\"user\"}}}}\n"
    );
    native.replace(&renamed);
    assert_eq!(shown(&native).as_deref(), Some("By hand"));
    native.replace(&format!(
        "{renamed}{{\"type\":\"header_patch\",\"patch\":{{\"title\":\"\"}}}}\n"
    ));
    assert_eq!(shown(&native).as_deref(), Some(""));
}

/// A program may spell its checkout through a link, as macOS's `/tmp` is one
/// to `/private/tmp`. The link index is told the folder's own spelling, the
/// one a registered place is compared with as text, and a header that spells
/// it so already is told unchanged.
#[cfg(unix)]
#[test]
fn a_checkout_spelled_through_a_link_is_told_to_the_index_in_its_own_spelling() {
    let told = |native: &Native| {
        let answer = hide_session::links::read(
            &native.accounts(),
            &[hide_session::links::ReadRequest {
                agent: Agent::Pi,
                path: native.path.display().to_string(),
                checkpoint: None,
            }],
        )
        .remove(0);
        assert!(answer.error.is_none(), "{:?}", answer.error);
        answer.facts.cwd
    };
    let through_a_link = Native::new(scoped, |header| {
        let cwd = PathBuf::from(header["cwd"].as_str().unwrap());
        let alias = cwd.with_file_name("alias");
        std::os::unix::fs::symlink(&cwd, &alias).unwrap();
        header["cwd"] = json!(alias);
    });
    assert_eq!(
        told(&through_a_link).as_deref(),
        through_a_link.cwd.to_str()
    );
    let plain = Native::new(scoped, |_| {});
    assert_eq!(told(&plain).as_deref(), plain.cwd.to_str());
}

/// Beside a session that program keeps a copy it has not yet put in the
/// session's place, under a name that begins with a dot, and leaves it out of
/// its own lists. It says the session's id and folder, and is newer: it is
/// never the session, with the real file beside it or alone.
#[test]
fn a_copy_not_yet_put_in_a_sessions_place_is_no_session() {
    let native = Native::new(scoped, |_| {});
    let staged = native.path.with_file_name(".time_not-the-id.jsonl");
    let text = fs::read_to_string(&native.path).unwrap();
    fs::write(
        &staged,
        format!("{text}{}\n", said("user", "only in the copy")),
    )
    .unwrap();
    let transcript = native.read().unwrap();
    assert!(
        transcript
            .events
            .iter()
            .all(|event| event.text != "only in the copy"),
        "the real file is the one read"
    );
    let by_path = LabelTranscriptRequest {
        reference_kind: "path".to_owned(),
        reference_value: staged.display().to_string(),
        ..native.request.clone()
    };
    assert!(
        read(&native.accounts(), &by_path).is_err(),
        "named by its path"
    );
    // Waking goes to the real file: the copy is no second file of its id.
    let route = |native: &Native| {
        hide_session::session_activity::read(
            &native.accounts(),
            &hide_session::session_activity::SessionActivityRequest {
                account: Default::default(),
                agent: Agent::Pi,
                reference_kind: "id".into(),
                reference_value: ID.into(),
                cwd: native.request.cwd.clone(),
                exact_route: true,
                expected_id: None,
            },
        )
    };
    assert!(route(&native).is_ok(), "{:?}", route(&native).err());
    // In the folder Pi names for a checkout, a second file of an id is still
    // uncertain, whatever its name.
    let pis = Native::new(pi_name, |header| header["version"] = json!(3));
    assert!(route(&pis).is_ok(), "{:?}", route(&pis).err());
    fs::copy(&pis.path, pis.path.with_file_name(".time_not-the-id.jsonl")).unwrap();
    assert!(route(&pis).is_err());
    fs::remove_file(&native.path).unwrap();
    assert_eq!(
        native.read().unwrap_err(),
        ReadRefusal::Refused("session_file_missing".into()),
        "alone"
    );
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
