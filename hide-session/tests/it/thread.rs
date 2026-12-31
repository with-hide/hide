//! Every agent's session read as a thread of ACP updates (PRD
//! session-thread-acp). Each agent's sample is a real session of the same
//! task, recorded in a throwaway checkout and stripped to the conversation:
//! describe `mock.png`, write `login.html` after it, make `greet` in
//! `app.js` return `` `Hello, ${name}!` ``, and copy `mock.png` to
//! `docs/mock-copy.png`. The expected answers come from that task and from
//! the checkout's own git diff, never from the converter's output.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hide_agent_adapter::usage::Support;
use hide_agent_adapter::{ADAPTERS, SessionFormat, ThreadPart, ThreadReading};
use hide_session::thread::{
    Field, PageChoice, SessionChoice, THREAD_PAGE_BYTES, THREAD_TAIL_BYTES, ThreadCursor,
    ThreadPage, ThreadRead, ThreadRequest, Unread, read_pane_thread, read_thread, read_thread_from,
    reads,
};
use hide_session::{Agent, SessionReadScope};
use serde_json::{Value, json};

/// The first words of the task every sample was given.
const TASK: &str = "mock.png는 로그인 카드 디자인이야";
/// The fixtures' checkout, replaced by a real folder when a sample is laid out.
const CHECKOUT: &str = "/work/app";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/thread")
}

/// The agent's one-word reply sample: the folder under `reply/` whose name is
/// the task sample's agent before a version (`claude-2.1.340` beside the
/// task's `claude-2.1.314`), so a new agent's sample is found by its folder
/// alone.
fn reply_of(sample: &Sample) -> Option<PathBuf> {
    let agent = |name: &str| {
        name.char_indices()
            .find(|(at, _)| {
                name[*at..].starts_with('-')
                    && name[at + 1..].starts_with(|c: char| c.is_ascii_digit())
            })
            .map(|(at, _)| name[..at].to_owned())
    };
    let wanted = agent(sample.task)?;
    let mut found = std::fs::read_dir(fixtures().join("reply"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .and_then(agent)
                    .is_some_and(|found| found == wanted)
        })
        .collect::<Vec<_>>();
    assert!(
        found.len() <= 1,
        "{wanted}: one reply sample, found {found:?}"
    );
    found.pop()
}

/// One agent's same-scenario sessions, each laid out in a home of its own.
struct Sample {
    format: SessionFormat,
    /// The folder under the fixtures of its session of the same task; its
    /// one-word reply sample is the folder under `reply/` named alike, the
    /// agent before its version (`reply/README.md`), found by [`reply_of`].
    task: &'static str,
    /// Puts the session in `folder` into `home` for the checkout `cwd` and
    /// answers the session file and the scope a catalog row would name; the
    /// task's and the reply's sessions are laid out alike.
    place: fn(home: &Path, cwd: &Path, folder: &Path) -> (PathBuf, SessionReadScope),
}

const SAMPLES: &[Sample] = &[
    Sample {
        format: SessionFormat::Claude,
        task: "claude-2.1.314",
        place: |home, cwd, folder| {
            let id = "b92ea92e-9a98-4f83-b0cd-566cf1cdc37a";
            let path = home.join(format!(".claude/projects/-work-app/{id}.jsonl"));
            install(
                &folder.join(format!("projects/-work-app/{id}.jsonl")),
                &path,
                cwd,
            );
            (path, scope(id, cwd))
        },
    },
    Sample {
        format: SessionFormat::Codex,
        task: "codex-0.166.0",
        place: |home, cwd, folder| {
            let name = "rollout-2026-10-30T12-07-30-01a18cb5-3c3a-7060-b86b-164ca517dc11.jsonl";
            let path = home.join(".codex/sessions/2026/10/30").join(name);
            install(&folder.join("sessions/2026/10/30").join(name), &path, cwd);
            (path, scope("01a18cb5-3c3a-7060-b86b-164ca517dc11", cwd))
        },
    },
    Sample {
        format: SessionFormat::Grok,
        task: "grok-1.0.70",
        place: |home, cwd, folder| {
            let id = "01a18cbf-c706-7260-9188-d8a0c2fd7c59";
            let session = home.join(".grok/sessions").join(url_group(cwd)).join(id);
            for name in ["updates.jsonl", "summary.json"] {
                install(&folder.join(name), &session.join(name), cwd);
            }
            (session.join("updates.jsonl"), scope(id, cwd))
        },
    },
    Sample {
        format: SessionFormat::Pi,
        task: "pi-1.0.4",
        place: |home, cwd, folder| {
            let encoded = cwd
                .to_str()
                .unwrap()
                .trim_start_matches(['/', '\\'])
                .replace(['/', '\\', ':'], "-");
            let path = home
                .join(".pi/agent/sessions")
                .join(format!("--{encoded}--"))
                .join("2026-10-30T12-06-36-445Z_01a18cb4-6a9d-759a-94ee-7216aba6e3c6.jsonl");
            install(&folder.join("session.jsonl"), &path, cwd);
            (path, scope("01a18cb4-6a9d-759a-94ee-7216aba6e3c6", cwd))
        },
    },
    Sample {
        format: SessionFormat::Omp,
        task: "omp-18.7.0",
        place: |home, cwd, folder| {
            let temp = hide_platform::fs::identity::canonical(std::env::temp_dir()).unwrap();
            let relative = cwd.strip_prefix(temp).unwrap().to_str().unwrap().to_owned();
            let bucket = format!("-tmp-{}", relative.replace(['/', '\\', ':'], "-"));
            let path = home
                .join(".omp/agent/sessions")
                .join(bucket)
                .join("2026-10-30T12-38-33-148Z_01a18cd1-a9bc-75c4-9fc0-613bba53d364.jsonl");
            install(&folder.join("session.jsonl"), &path, cwd);
            (path, scope("01a18cd1-a9bc-75c4-9fc0-613bba53d364", cwd))
        },
    },
    Sample {
        format: SessionFormat::Antigravity,
        task: "antigravity-1.4.11",
        place: |home, cwd, folder| {
            let id = "c776c564-b0a3-4856-a0cf-85b005a64314";
            let transcript = hide_session::antigravity::transcript(
                &home.join(".gemini/antigravity-cli/brain"),
                id,
            );
            install(&folder.join("transcript_full.jsonl"), &transcript, cwd);
            // agy's index row is what proves the conversation's checkout.
            let folder = home.join(".gemini/antigravity-cli");
            std::fs::create_dir_all(folder.join("conversations")).unwrap();
            std::fs::write(folder.join("conversations").join(format!("{id}.db")), b"").unwrap();
            let index =
                rusqlite::Connection::open(folder.join("conversation_summaries.db")).unwrap();
            index
                .execute_batch(
                    &std::fs::read_to_string(
                        Path::new(env!("CARGO_MANIFEST_DIR"))
                            .join("tests/fixtures/adapters/antigravity-1.3.6/summaries.sql"),
                    )
                    .unwrap(),
                )
                .unwrap();
            let wire = hide_platform::path::to_wire(cwd).unwrap();
            let slash = if wire.starts_with('/') { "" } else { "/" };
            let uri = format!("file://{slash}{}", wire.replace(' ', "%20"));
            index
                .execute(
                    "INSERT INTO conversation_summaries (conversation_id, title, last_modified_time, \
                     workspace_uris, parent_conversation_id, last_user_input_time, app_data_dir) \
                     VALUES (?1, 'login card', ?3, ?2, '', ?3, 'antigravity-cli')",
                    rusqlite::params![id, json!([uri]).to_string(), "2026-10-30 12:22:45+00:00"],
                )
                .unwrap();
            (transcript, scope(id, cwd))
        },
    },
    Sample {
        format: SessionFormat::Hermes,
        task: "hermes-1.1.1",
        place: |home, cwd, folder| {
            let database = crate::hermes::store(home, cwd, &folder.join("state.sql"));
            let id = crate::hermes::newest_session(&database);
            (database.join(&id), scope(&id, cwd))
        },
    },
    Sample {
        format: SessionFormat::OpenCode,
        task: "opencode-2.6.7",
        place: |home, cwd, folder| {
            let database = crate::opencode::store(home, cwd, &folder.join("opencode.sql"));
            let id = crate::opencode::only_session(&database);
            (database.join(&id), scope(&id, cwd))
        },
    },
    Sample {
        format: SessionFormat::Cursor,
        task: "cursor-2026.10.01",
        place: |home, cwd, _| {
            let path = cursor_store(home, cwd, "first");
            (path, scope(CURSOR_ID, cwd))
        },
    },
];

/// The Cursor sample's chat id.
const CURSOR_ID: &str = "a1b2c3d4-0000-4000-8000-0000000000c1";

/// Cursor's chat store for `cwd` in `home`, built from the login sample's
/// blobs with its chat standing at `root` (`first`, `append` or `rewrite`).
fn cursor_store(home: &Path, cwd: &Path, root: &str) -> PathBuf {
    let sample: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("cursor-2026.10.01/login.json")).unwrap(),
    )
    .unwrap();
    let bucket = format!("{:x}", md5::compute(cwd.to_str().unwrap().as_bytes()));
    let path = home
        .join(hide_session::cursor::SESSIONS)
        .join(bucket)
        .join(CURSOR_ID)
        .join("store.db");
    let created = sample["created_at_ms"].as_u64().unwrap();
    if !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let store = rusqlite::Connection::open(&path).unwrap();
        store.execute_batch("PRAGMA user_version=1; CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT); CREATE TABLE blobs(id TEXT PRIMARY KEY, data BLOB);").unwrap();
        for (id, data) in sample["blobs"].as_object().unwrap() {
            store
                .execute(
                    "INSERT INTO blobs VALUES (?1,?2)",
                    rusqlite::params![id, unhex(data.as_str().unwrap())],
                )
                .unwrap();
        }
        std::fs::write(
            path.with_file_name("meta.json"),
            json!({"schemaVersion": 1, "createdAtMs": created, "hasConversation": true, "cwd": cwd}).to_string(),
        )
        .unwrap();
    }
    let metadata = json!({"agentId": CURSOR_ID, "latestRootBlobId": sample["roots"][root], "createdAt": created});
    let encoded = metadata
        .to_string()
        .bytes()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute("INSERT OR REPLACE INTO meta VALUES ('0',?1)", [encoded])
        .unwrap();
    path
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

/// A checkout as Grok names its group folder: every byte but
/// `A-Za-z0-9-_.~` as `%XX`.
fn url_group(cwd: &Path) -> String {
    cwd.to_str()
        .unwrap()
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// Copies a fixture file, naming the real checkout wherever the fixture
/// names its placeholder, in the JSON spelling of this system's path.
fn install(fixture: &Path, to: &Path, cwd: &Path) {
    let text = std::fs::read_to_string(fixture).unwrap();
    let native = serde_json::to_string(&cwd.to_str().unwrap()).unwrap();
    let native = &native[1..native.len() - 1];
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::write(to, text.replace(CHECKOUT, native)).unwrap();
}

fn scope(id: &str, cwd: &Path) -> SessionReadScope {
    SessionReadScope {
        id: id.to_owned(),
        cwd: cwd.to_str().unwrap().to_owned(),
    }
}

/// A laid-out sample: its home, checkout and the session a read names.
struct Placed {
    _home: tempfile::TempDir,
    home: PathBuf,
    cwd: PathBuf,
    agent: Agent,
    path: PathBuf,
    scope: SessionReadScope,
}

impl Placed {
    /// The agent's session of the same task.
    fn new(sample: &Sample) -> Self {
        Self::at(sample, &fixtures().join(sample.task))
    }

    /// The agent's session of the same one-word reply, if it has one.
    fn reply(sample: &Sample) -> Option<Self> {
        reply_of(sample).map(|folder| Self::at(sample, &folder))
    }

    fn at(sample: &Sample, folder: &Path) -> Self {
        let home = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(home.path()).unwrap();
        let cwd = root.join("app");
        std::fs::create_dir(&cwd).unwrap();
        let (path, scope) = (sample.place)(&root, &cwd, folder);
        Self {
            _home: home,
            home: root,
            cwd,
            agent: sample.format,
            path,
            scope,
        }
    }

    fn read_from(&self, from: &ThreadCursor) -> Result<ThreadPage, hide_session::ReadRefusal> {
        read_thread_from(
            &hide_session::Accounts::new(&self.home),
            self.agent,
            Some(&self.path),
            &self.scope,
            from,
        )
    }

    fn read(&self, before: Option<&ThreadCursor>) -> Result<ThreadPage, hide_session::ReadRefusal> {
        read_thread(
            &hide_session::Accounts::new(&self.home),
            self.agent,
            Some(&self.path),
            &self.scope,
            before,
        )
    }

    /// Every page, oldest first, as the updates' JSON.
    fn read_all(&self) -> Vec<Value> {
        let mut pages = Vec::new();
        let mut before = None;
        loop {
            let page = self.read(before.as_ref()).unwrap();
            pages.push(json_of(&page));
            match page.before {
                Some(cursor) => before = Some(cursor),
                None => break,
            }
        }
        pages.into_iter().rev().flatten().collect()
    }

    /// The file the session is kept in: its own, or the database of every
    /// session, which the session's path lies below.
    fn file(&self) -> &Path {
        match self.path.parent() {
            Some(database) if database.is_file() => database,
            _ => &self.path,
        }
    }

    /// The checkout path a thread names, in the `/` form.
    fn wire(&self, relative: &str) -> String {
        hide_platform::path::to_wire(&self.cwd.join(relative)).unwrap()
    }
}

fn json_of(page: &ThreadPage) -> Vec<Value> {
    page.updates
        .iter()
        .map(|update| serde_json::to_value(update).unwrap())
        .collect()
}

/// The content blocks of every message chunk and tool result.
fn blocks(updates: &[Value]) -> Vec<&Value> {
    let mut found = Vec::new();
    for update in updates {
        match update["sessionUpdate"].as_str() {
            Some("user_message_chunk" | "agent_message_chunk") => found.push(&update["content"]),
            Some("tool_call" | "tool_call_update") => found.extend(
                update["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|item| item["type"] == "content")
                    .map(|item| &item["content"]),
            ),
            _ => {}
        }
    }
    found
}

fn diffs<'a>(updates: &'a [Value], path: &str) -> Vec<&'a Value> {
    updates
        .iter()
        .filter(|update| update["content"].is_array())
        .flat_map(|update| update["content"].as_array().unwrap())
        .filter(|item| item["type"] == "diff" && item["path"] == path)
        .collect()
}

/// Each call as a client shows it: its `tool_call` with every later
/// update's fields laid over it, an update's content replacing the call's.
fn calls(updates: &[Value]) -> std::collections::BTreeMap<String, Value> {
    let mut calls = std::collections::BTreeMap::new();
    for update in updates {
        let Some(id) = update["toolCallId"].as_str() else {
            continue;
        };
        match update["sessionUpdate"].as_str() {
            Some("tool_call") => {
                calls.insert(id.to_owned(), update.clone());
            }
            Some("tool_call_update") => {
                if let Some(call) = calls.get_mut(id) {
                    for (key, value) in update.as_object().unwrap() {
                        if key != "sessionUpdate" {
                            call[key] = value.clone();
                        }
                    }
                }
            }
            _ => {}
        }
    }
    calls
}

/// Which of the checked parts the sample's thread shows.
fn parts_shown(placed: &Placed, updates: &[Value]) -> BTreeSet<ThreadPart> {
    let mut shown = BTreeSet::new();
    let picture = blocks(updates).into_iter().any(|block| {
        (block["type"] == "image" && block["data"].as_str().is_some_and(|data| !data.is_empty()))
            || (block["type"] == "resource_link"
                && block["mimeType"]
                    .as_str()
                    .is_some_and(|mime| mime.starts_with("image/")))
    });
    if picture {
        shown.insert(ThreadPart::Image);
    }
    let created = diffs(updates, &placed.wire("login.html"))
        .into_iter()
        .any(|diff| {
            diff["oldText"].is_null()
                && diff["newText"]
                    .as_str()
                    .is_some_and(|text| text.to_ascii_lowercase().contains("<html"))
        });
    let changed = diffs(updates, &placed.wire("app.js"))
        .into_iter()
        .any(|diff| {
            diff["oldText"]
                .as_str()
                .is_some_and(|text| text.contains("return \"Hi\""))
                && diff["newText"]
                    .as_str()
                    .is_some_and(|text| text.contains("return `Hello, ${name}!`"))
        });
    if created && changed {
        shown.insert(ThreadPart::FileChange);
    }
    let ran = calls(updates).values().any(|call| {
        call["kind"] == "execute"
            && matches!(call["status"].as_str(), Some("completed" | "failed"))
            && blocks(std::slice::from_ref(call)).iter().any(|block| {
                block["type"] == "text"
                    && block["text"]
                        .as_str()
                        .is_some_and(|text| !text.trim().is_empty())
            })
    });
    if ran {
        shown.insert(ThreadPart::CommandOutput);
    }
    shown
}

/// Which of the model and the effort the newest page of the sample's
/// one-word reply names as what that reply ran with.
fn reply_parts_shown(sample: &Sample) -> BTreeSet<ThreadPart> {
    let Some(placed) = Placed::reply(sample) else {
        return BTreeSet::new();
    };
    let page = placed.read(None).unwrap();
    [
        (
            ThreadPart::Model,
            page.choice.model.is_some() && page.replied.model.after,
        ),
        (
            ThreadPart::Effort,
            page.choice.effort.is_some() && page.replied.effort.after,
        ),
    ]
    .into_iter()
    .filter_map(|(part, shown)| shown.then_some(part))
    .collect()
}

fn declaration(format: SessionFormat) -> ThreadReading {
    match format.adapter().thread {
        Support::Supported(reading) => reading,
        Support::Unsupported(absence) => {
            panic!("{format:?} declares no thread: {}", absence.reason)
        }
    }
}

#[test]
fn every_agents_sample_reads_to_the_task_it_recorded() {
    for sample in SAMPLES {
        let name = format!("{:?}", sample.format);
        let placed = Placed::new(sample);
        let updates = placed.read_all();

        let opening = updates
            .iter()
            .find(|update| update["_meta"]["hide"]["origin"].is_null())
            .unwrap();
        assert_eq!(opening["sessionUpdate"], "user_message_chunk", "{name}");
        let task = updates
            .iter()
            .skip_while(|update| !update["_meta"]["hide"]["origin"].is_null())
            .take_while(|update| update["sessionUpdate"] == "user_message_chunk")
            .filter_map(|update| update["content"]["text"].as_str())
            .any(|text| text.contains(TASK));
        assert!(task, "{name}: the operator's task opens the thread");
        assert_eq!(
            updates.last().unwrap()["sessionUpdate"],
            "agent_message_chunk",
            "{name}: the agent's answer closes it"
        );

        let mut called = BTreeSet::new();
        for update in &updates {
            let id = update["toolCallId"].as_str();
            match update["sessionUpdate"].as_str() {
                Some("tool_call") => assert!(called.insert(id.unwrap()), "{name}: one call per id"),
                Some("tool_call_update") => assert!(
                    called.contains(id.unwrap()),
                    "{name}: a result follows its call"
                ),
                _ => {}
            }
        }

        let mut shown = parts_shown(&placed, &updates);
        shown.extend(reply_parts_shown(sample));
        let absent = declaration(sample.format)
            .absent
            .iter()
            .map(|(part, _)| *part)
            .collect::<BTreeSet<_>>();
        for part in ThreadPart::ALL {
            assert!(
                shown.contains(&part) != absent.contains(&part),
                "{name}: {part:?} is shown={} but declared absent={}",
                shown.contains(&part),
                absent.contains(&part)
            );
        }
    }
}

/// A screen shows how long a command has run and how long it took, so
/// every call says when it started and every finished result when it ended,
/// and it finds the answer a question Hide found was asked in, so every
/// answer says when it was written, from the record's own time: the samples
/// were recorded on 2026-10-30, Hermes's on 2026-12-26 and OpenCode's on
/// 2026-12-28.
#[test]
fn every_call_finished_result_and_answer_carries_when_it_was_written() {
    const DAY: u64 = 24 * 60 * 60 * 1000;
    let recorded = |format| match format {
        SessionFormat::Hermes => 1_798_243_200_000_u64, // 2026-12-26T00:00:00Z
        SessionFormat::OpenCode => 1_798_416_000_000,   // 2026-12-28T00:00:00Z
        _ => 1_793_318_400_000,                         // 2026-10-30T00:00:00Z
    };
    // Cursor's record keeps a tool step's kind and no call, time or answer
    // of it (`hide-session/src/thread/cursor.rs`), so its sample runs none.
    for sample in SAMPLES
        .iter()
        .filter(|sample| sample.format != SessionFormat::Cursor)
    {
        let name = format!("{:?}", sample.format);
        let recorded = recorded(sample.format);
        let recorded = recorded..recorded + DAY;
        let updates = Placed::new(sample).read_all();
        let mut started = std::collections::BTreeMap::new();
        let mut answered = false;
        for update in &updates {
            let at = update["_meta"]["hide"]["at_ms"].as_u64();
            let id = update["toolCallId"].as_str();
            match update["sessionUpdate"].as_str() {
                Some("tool_call") => {
                    let at = at.unwrap_or_else(|| panic!("{name}: a call without its time"));
                    assert!(recorded.contains(&at), "{name}: {at}");
                    started.insert(id.unwrap(), at);
                }
                Some("tool_call_update")
                    if matches!(update["status"].as_str(), Some("completed" | "failed")) =>
                {
                    let ended = at.unwrap_or_else(|| panic!("{name}: a result without its time"));
                    assert!(
                        ended >= started[id.unwrap()],
                        "{name}: {id:?} ended before it started"
                    );
                }
                Some("agent_message_chunk") => {
                    let at = at.unwrap_or_else(|| panic!("{name}: an answer without its time"));
                    assert!(recorded.contains(&at), "{name}: {at}");
                    answered = true;
                }
                _ => {}
            }
        }
        assert!(!started.is_empty(), "{name}: the sample ran tools");
        assert!(answered, "{name}: the sample answered");
    }
}

/// Every command call carries the shell that ran it, so the core, which may
/// sit on another machine, reads its `hide` command as that shell did
/// (docs/agent-hooks.md, Which shell reads a call).
#[test]
fn every_command_call_carries_the_shell_that_ran_it() {
    for sample in SAMPLES {
        let name = format!("{:?}", sample.format);
        let commands = Placed::new(sample)
            .read_all()
            .into_iter()
            .filter(|update| update["sessionUpdate"] == "tool_call" && update["kind"] == "execute")
            .collect::<Vec<_>>();
        for update in &commands {
            let shell = update["_meta"]["hide"]["shell"].as_str();
            assert!(
                shell
                    .and_then(hide_session::call_shell::from_name)
                    .is_some(),
                "{name}: {} carries {shell:?}",
                update["title"]
            );
        }
    }
}

/// Every command call names the folder it ran in, under the home of the
/// machine that read it as `~`, where its agent's record says the folder,
/// so a failed command shows where it ran (issue 3915). Each sample's
/// checkout is `<home>/app`; Grok's, Cursor's and this Antigravity sample's
/// records name no folder for a command.
#[test]
#[cfg_attr(
    windows,
    ignore = "the fixture names POSIX paths, which are not absolute on Windows"
)]
fn every_command_call_names_the_folder_it_ran_in_where_its_record_says_it() {
    for sample in SAMPLES {
        let name = format!("{:?}", sample.format);
        let says = matches!(
            sample.format,
            SessionFormat::Claude
                | SessionFormat::Codex
                | SessionFormat::Pi
                | SessionFormat::Omp
                | SessionFormat::Hermes
                | SessionFormat::OpenCode
        );
        let folders = Placed::new(sample)
            .read_all()
            .into_iter()
            .filter(|update| update["sessionUpdate"] == "tool_call" && update["kind"] == "execute")
            .map(|update| update["_meta"]["hide"]["cwd"].clone())
            .collect::<Vec<_>>();
        let expected = if says { json!("~/app") } else { Value::Null };
        assert!(
            folders.iter().all(|folder| *folder == expected),
            "{name}: {folders:?}"
        );
        if says {
            assert!(!folders.is_empty(), "{name}: the sample ran commands");
        }
    }
}

/// Every command call keeps the command line it ran in its input under
/// `command`, whichever word its agent named it by (Codex's `cmd`,
/// Antigravity's `CommandLine`; `hide_session::calls::with_command`), so a
/// screen reads a command by one word for every agent and never guesses it
/// from a title. A call's kind and input are read as
/// its later updates refine them (Grok states both in its first update).
#[test]
fn every_command_call_keeps_its_command_line_in_its_input() {
    for sample in SAMPLES {
        let name = format!("{:?}", sample.format);
        let mut calls: Vec<(String, Value, Value)> = Vec::new();
        for update in Placed::new(sample).read_all() {
            if !matches!(
                update["sessionUpdate"].as_str(),
                Some("tool_call" | "tool_call_update")
            ) {
                continue;
            }
            let id = update["toolCallId"].as_str().unwrap_or_default();
            let at = match calls.iter().position(|(seen, ..)| seen == id) {
                Some(at) => at,
                None => {
                    calls.push((id.to_owned(), Value::Null, Value::Null));
                    calls.len() - 1
                }
            };
            if !update["kind"].is_null() {
                calls[at].1 = update["kind"].clone();
            }
            if !update["rawInput"].is_null() {
                calls[at].2 = update["rawInput"].clone();
            }
        }
        let commands = calls
            .iter()
            .filter(|(_, kind, _)| *kind == "execute")
            .collect::<Vec<_>>();
        for (id, _, input) in &commands {
            let line = input["command"].as_str();
            assert!(
                line.is_some_and(|line| !line.trim().is_empty()),
                "{name}: {id} keeps {input}"
            );
        }
        if sample.format != SessionFormat::Cursor {
            assert!(!commands.is_empty(), "{name}: the sample ran commands");
        }
    }
}

#[test]
fn every_declaration_matches_its_converter_and_has_a_sample() {
    let sampled = SAMPLES
        .iter()
        .map(|sample| sample.format)
        .collect::<Vec<_>>();
    for row in ADAPTERS {
        let Some(format) = row.session else {
            assert!(
                matches!(row.thread, Support::Unsupported(_)),
                "{}: no session, no thread",
                row.id
            );
            continue;
        };
        match row.thread {
            Support::Supported(reading) => {
                assert_eq!(
                    reading.format, format,
                    "{}: another agent's converter",
                    row.id
                );
                assert!(reads(format), "{}: declared without a converter", row.id);
                assert!(
                    sampled.contains(&format),
                    "{}: no same-scenario sample",
                    row.id
                );
                // Records that name the model or the effort come with a
                // one-word reply sample that shows it.
                let names = reading.shows(ThreadPart::Model) || reading.shows(ThreadPart::Effort);
                assert!(
                    !names
                        || SAMPLES
                            .iter()
                            .any(|sample| sample.format == format && reply_of(sample).is_some()),
                    "{}: names a model or an effort and has no one-word reply sample",
                    row.id
                );
                for (part, absence) in reading.absent {
                    assert!(
                        !absence.reason.is_empty() && !absence.would_change.is_empty(),
                        "{} {part:?}: an absence says why and what would change it",
                        row.id
                    );
                    assert!(
                        Path::new(env!("CARGO_MANIFEST_DIR"))
                            .join("..")
                            .join(absence.evidence)
                            .exists(),
                        "{} {part:?}: evidence {}",
                        row.id,
                        absence.evidence
                    );
                }
            }
            Support::Unsupported(absence) => {
                assert!(
                    !reads(format),
                    "{}: a converter it does not declare",
                    row.id
                );
                assert!(!absence.reason.is_empty(), "{}", row.id);
            }
        }
    }
}

#[test]
fn a_thread_read_writes_nothing() {
    for sample in SAMPLES {
        let placed = Placed::new(sample);
        let file = placed.file();
        let before = std::fs::read(file).unwrap();
        let modified = std::fs::metadata(file).unwrap().modified().unwrap();
        placed.read_all();
        assert_eq!(std::fs::read(file).unwrap(), before, "{:?}", sample.format);
        assert_eq!(
            std::fs::metadata(file).unwrap().modified().unwrap(),
            modified
        );
    }
}

/// The Claude sample repeated past one page, read back page by page.
#[test]
fn a_session_longer_than_a_page_reads_back_whole_from_its_cursors() {
    let placed = Placed::new(&SAMPLES[0]);
    let one = placed.read_all();
    let sample = std::fs::read_to_string(&placed.path).unwrap();
    let copies = (THREAD_PAGE_BYTES as usize / sample.len()) * 2 + 1;
    // Each copy is a session of its own calls, as a long session would be.
    let long = (0..copies)
        .map(|copy| sample.replace("toolu_", &format!("toolu_{copy}_")))
        .collect::<String>();
    std::fs::write(&placed.path, long).unwrap();

    let first = placed.read(None).unwrap();
    assert!(first.before.is_some(), "more than one page");
    let all = placed.read_all();
    assert_eq!(all.len(), one.len() * copies);
    for (index, chunk) in all.chunks(one.len()).enumerate() {
        let chunk = serde_json::to_string(chunk)
            .unwrap()
            .replace(&format!("toolu_{index}_"), "toolu_");
        assert!(
            chunk == serde_json::to_string(&one).unwrap(),
            "copy {index} reads as the sample"
        );
    }
}

fn claude_line(text: &str) -> String {
    format!(
        "{}\n",
        json!({"type":"user","uuid":text,"isSidechain":false,"message":{"role":"user","content":text}})
    )
}

#[test]
fn a_record_past_the_page_is_counted_and_the_records_around_it_still_read() {
    let placed = Placed::new(&SAMPLES[0]);
    let long = claude_line(&"x".repeat(THREAD_PAGE_BYTES as usize + 1));
    let contents = [claude_line("older"), long, claude_line("newer")].concat();
    std::fs::write(&placed.path, contents).unwrap();

    let mut texts = Vec::new();
    let mut capacity = 0;
    let mut before = None;
    loop {
        let page = placed.read(before.as_ref()).unwrap();
        capacity += page.skipped.get("line_capacity").copied().unwrap_or(0);
        texts.extend(
            json_of(&page)
                .iter()
                .rev()
                .map(|update| update["content"]["text"].as_str().unwrap().to_owned()),
        );
        match page.before {
            Some(cursor) => before = Some(cursor),
            None => break,
        }
    }
    assert_eq!(texts, ["newer", "older"]);
    assert_eq!(capacity, 1);
}

#[test]
fn a_page_of_unreadable_records_is_refused_by_name() {
    let placed = Placed::new(&SAMPLES[0]);
    std::fs::write(&placed.path, "{\"type\":\"user\",\"message\n{not json}\n").unwrap();
    assert_eq!(
        placed.read(None).unwrap_err().reason(),
        "thread_records_unreadable"
    );
    std::fs::write(
        &placed.path,
        format!(
            "{}\n",
            json!({"type":"assistant","isSidechain":false,"message":{"content":7}})
        ),
    )
    .unwrap();
    assert_eq!(
        placed.read(None).unwrap_err().reason(),
        "thread_records_unreadable",
        "a record whose shape changed"
    );
}

#[test]
fn a_cursor_of_a_replaced_file_is_refused() {
    let placed = Placed::new(&SAMPLES[0]);
    let sample = std::fs::read_to_string(&placed.path).unwrap();
    std::fs::write(&placed.path, sample.repeat(400)).unwrap();
    let cursor = placed.read(None).unwrap().before.unwrap();
    let replacement = placed.path.with_extension("new");
    std::fs::write(&replacement, sample.repeat(400)).unwrap();
    std::fs::rename(&replacement, &placed.path).unwrap();
    assert_eq!(
        placed.read(Some(&cursor)).unwrap_err().reason(),
        "thread_cursor_stale"
    );
}

#[test]
fn a_path_outside_the_sessions_is_refused() {
    let placed = Placed::new(&SAMPLES[0]);
    let outside = placed.cwd.join("session.jsonl");
    std::fs::copy(&placed.path, &outside).unwrap();
    assert_eq!(
        read_thread(
            &hide_session::Accounts::new(&placed.home),
            placed.agent,
            Some(&outside),
            &placed.scope,
            None
        )
        .unwrap_err()
        .reason(),
        "thread_outside_session_root"
    );
}

#[test]
fn hide_and_harness_wrappers_stay_apart_from_the_operators_words() {
    let placed = Placed::new(&SAMPLES[0]);
    let letter = "Hide letter letter-1 from ci-lead (claude) [request]\nCI 다시 봐줘\nFull letter: hide request show letter-1";
    let records = [
        json!({"type":"user","uuid":"a","message":{"content":"고쳐줘\n<pasted_content id=\"a1b2\">\npanic at main.rs:3\n</pasted_content id=\"a1b2\">\n왜 그래?"}}),
        // Left out of the thread: a meta record, and a text that is a hook's
        // reminder by its prefix alone.
        json!({"type":"user","uuid":"b","isMeta":true,"message":{"content":"Caveat: local command output"}}),
        json!({"type":"user","uuid":"c","message":{"content":"<system-reminder>hook said hi</system-reminder>"}}),
        json!({"type":"user","uuid":"d","message":{"content":letter}}),
        json!({"type":"user","uuid":"e","message":{"content":"[Request interrupted by user]"}}),
    ];
    let contents = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    std::fs::write(&placed.path, contents).unwrap();
    let mut updates = json_of(&placed.read(None).unwrap());
    // The interruption is the turn's end, not a message (`turn_end`).
    let cut = updates.pop().unwrap();
    assert_eq!(
        cut["_meta"]["hide"]["turn_end"],
        json!({"reason": "interrupted"})
    );
    let marks = updates
        .iter()
        .map(|update| {
            (
                update["content"]["text"].as_str().unwrap().trim(),
                update["_meta"]["hide"]["origin"].as_str(),
                update["content"]["_meta"]["hide"]["pasted"] == true,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        marks,
        [
            ("고쳐줘", None, false),
            ("panic at main.rs:3", None, true),
            ("왜 그래?", None, false),
            // The envelope's header and its pointer are the letter's marks;
            // its words are the letter.
            ("CI 다시 봐줘", Some("letter"), false),
        ]
    );
}

/// Claude Code writes `[Image: original …, displayed at …]` beside an image
/// it scaled for the model, as a meta record after a tool's image and as a
/// block beside a pasted one (records as Claude Code 2.1.331 wrote them).
/// The thread shows each image and none of the notes (PRD desk-2-ui B12).
#[test]
fn claude_s_image_note_shows_no_text_and_the_image_it_describes_stays_an_image() {
    let placed = Placed::new(&SAMPLES[0]);
    let note = "[Image: original 2880x1800, displayed at 2000x1250. Multiply coordinates by 1.44 to map to original image.]";
    let image = |data: &str| json!({"type":"image","source":{"type":"base64","data":data,"media_type":"image/png"}});
    let records = [
        json!({"type":"assistant","uuid":"a","isSidechain":false,"cwd":CHECKOUT,"message":{"id":"msg_a","content":[
            {"type":"tool_use","id":"toolu_1","name":"Read","input":{"file_path":"/work/app/shot.png"}}]}}),
        json!({"type":"user","uuid":"b","isSidechain":false,"message":{"content":[
            {"type":"tool_result","tool_use_id":"toolu_1","content":[image("c2hvdA==")]}]}}),
        json!({"type":"user","uuid":"c","isSidechain":false,"isMeta":true,"message":{"content":note}}),
        json!({"type":"user","uuid":"d","isSidechain":false,"message":{"content":[
            image("cGFzdGVk"), {"type":"text","text":format!("{note}\n")}, {"type":"text","text":"이 화면 봐줘"}]}}),
    ];
    let contents = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    std::fs::write(&placed.path, contents).unwrap();
    let page = placed.read(None).unwrap();
    let updates = json_of(&page);
    let found = blocks(&updates);
    let texts = found
        .iter()
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>();
    assert_eq!(texts, ["이 화면 봐줘"], "{updates:#?}");
    let images = found
        .iter()
        .filter(|block| block["type"] == "image")
        .map(|block| block["data"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(images, ["c2hvdA==", "cGFzdGVk"]);
    assert_eq!(page.skipped.get("claude_image_note"), Some(&2));
}

/// Codex writes its own context into the user role: the AGENTS.md
/// instructions and the environment as the two parts of the session's first
/// message, a note for an interrupted turn, the environment ahead of a
/// real prompt, as a part of its own or as the front of the prompt's, and
/// what a `Stop` hook had it go on with. None
/// of it is the operator's turn; the operator's own words next to it stay,
/// and the interruption is the turn's end, one line however many records
/// say it (the note Codex writes for the model and its `turn_aborted`).
#[test]
fn text_codex_injects_is_not_an_operator_turn() {
    let sample = SAMPLES
        .iter()
        .find(|sample| sample.format == SessionFormat::Codex)
        .unwrap();
    let placed = Placed::new(sample);
    let cwd = placed.cwd.to_str().unwrap();
    let environment = format!(
        "<environment_context>\n  <cwd>{cwd}</cwd>\n  <shell>zsh</shell>\n</environment_context>"
    );
    let instructions =
        format!("# AGENTS.md instructions for {cwd}\n\n<INSTRUCTIONS>\nrules\n</INSTRUCTIONS>");
    let aborted =
        "<turn_aborted>\nThe user interrupted the previous turn on purpose.\n</turn_aborted>";
    let hook = "<hook_prompt hook_run_id=\"stop:7:/home/me/.codex/hooks.json\">\nrun one more pass</hook_prompt>";
    let message = |id: &str, texts: &[&str]| {
        let content = texts
            .iter()
            .map(|text| json!({"type": "input_text", "text": text}))
            .collect::<Vec<_>>();
        json!({"type": "response_item", "payload": {"type": "message", "id": id, "role": "user", "content": content}})
    };
    let session = std::fs::read_to_string(&placed.path).unwrap();
    let header = session.lines().next().unwrap();
    let joined = format!("{environment}\n왜 그래?");
    let records = [
        message("a", &[&instructions, &environment]),
        message("b", &["고쳐줘"]),
        message("c", &[aborted]),
        json!({"type": "event_msg", "payload": {"type": "turn_aborted", "turn_id": "t1", "reason": "interrupted"}}),
        message("d", &[&environment, "또 해줘"]),
        message("e", &[&joined]),
        message("f", &[hook]),
    ];
    let contents = std::iter::once(header.to_owned())
        .chain(records.iter().map(Value::to_string))
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    std::fs::write(&placed.path, contents).unwrap();
    let page = placed.read(None).unwrap();
    let marks = json_of(&page)
        .iter()
        .map(|update| {
            let hide = &update["_meta"]["hide"];
            match hide["turn_end"]["reason"].as_str() {
                Some(reason) => (format!("turn_end {reason}"), None),
                None => (
                    update["content"]["text"].as_str().unwrap().to_owned(),
                    hide["origin"].as_str().map(str::to_owned),
                ),
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        marks,
        [
            ("고쳐줘".to_owned(), None),
            ("turn_end interrupted".to_owned(), None),
            ("또 해줘".to_owned(), None),
            ("왜 그래?".to_owned(), None),
        ]
    );
    // a's two parts, d's environment part and what a `Stop` hook said in f; e
    // only lost the front of its.
    assert_eq!(page.skipped.get("injected"), Some(&4));
    assert_eq!(page.skipped.get("turn_end_repeat"), Some(&1));
}

/// Each supported agent's record of a turn cut short, in the shape its
/// installed version wrote it on 2026-12-06 (Claude Code 2.1.337, Codex
/// 0.174.0, Grok 1.0.104, Pi 1.0.4, omp 18.7.0, agy 1.5.25; a usage limit
/// as the operator's own earlier sessions recorded it), is one `turn_end`
/// update with why, in the core's words, and when the record says the turn
/// ended; a finished turn's end draws nothing. agy writes no time for a cut,
/// so its line has none.
#[test]
fn each_agents_record_of_a_turn_cut_short_is_one_end_line_with_its_kind() {
    /// An agent's format, its records, and each end line they draw: why and when.
    type Case = (SessionFormat, Vec<Value>, Vec<(&'static str, Option<u64>)>);
    let cases: Vec<Case> = vec![
        (
            SessionFormat::Claude,
            vec![
                json!({"type":"user","uuid":"c1","timestamp":"2026-12-05T23:40:19.252Z","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]}}),
                json!({"type":"user","uuid":"c1b","timestamp":"2026-12-05T23:43:17.645Z","message":{"role":"user","content":"say hi"}}),
                json!({"type":"assistant","uuid":"c2","timestamp":"2026-12-05T23:43:19.055Z","isApiErrorMessage":true,"error":"model_not_found","message":{"model":"<synthetic>","role":"assistant","stop_reason":"stop_sequence","content":[{"type":"text","text":"There's an issue with the selected model (claude-no-such-model-9). It may not exist or you may not have access to it. Run /model to pick a different model."}]}}),
                json!({"type":"user","uuid":"c3","timestamp":"2026-11-25T04:15:30.000Z","message":{"role":"user","content":"이어서 해줘"}}),
                json!({"type":"assistant","uuid":"c4","timestamp":"2026-11-25T04:15:33.574Z","isApiErrorMessage":true,"error":"rate_limit","apiErrorStatus":429,"message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"You've hit your 5-hour limit · resets 4:20pm (Asia/Seoul)"}]}}),
                // The provider's own load is not the account's limit, whatever its kind says (2.1.358).
                json!({"type":"user","uuid":"c5","timestamp":"2026-12-31T00:00:00.000Z","message":{"role":"user","content":"다시"}}),
                json!({"type":"assistant","uuid":"c6","timestamp":"2026-12-31T00:00:01.000Z","isApiErrorMessage":true,"error":"rate_limit","message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"API Error: Server is temporarily limiting requests (not your usage limit)"}]}}),
            ],
            vec![
                ("interrupted", Some(1796514019252)),
                ("error", Some(1796514199055)),
                ("limit", Some(1795580133574)),
                ("error", Some(1798675201000)),
            ],
        ),
        (
            SessionFormat::Codex,
            vec![
                json!({"timestamp":"2026-12-05T23:45:40.678Z","type":"event_msg","payload":{"type":"turn_aborted","root_turn_id":"t1","turn_id":"t1","reason":"interrupted","started_at":1796514322,"completed_at":1796514340,"duration_ms":18113}}),
                json!({"timestamp":"2026-12-05T23:46:20.086Z","type":"event_msg","payload":{"type":"task_complete","turn_id":"t2","last_agent_message":null,"error":{"message":"The 'gpt-no-such-model-9' model is not supported when using Codex with a ChatGPT account.","codex_error_info":"model_not_found"},"started_at":1796514378,"completed_at":1796514380,"duration_ms":2020}}),
                json!({"timestamp":"2026-11-25T06:06:54.605Z","type":"event_msg","payload":{"type":"task_complete","turn_id":"t3","last_agent_message":null,"error":{"message":"You’ve hit your usage limit. Visit https://chatgpt.com/settings/usage to purchase more credits or try again at Nov 27th, 2026 9:42 AM.","codex_error_info":"usage_limit_exceeded"},"duration_ms":28140}}),
                json!({"timestamp":"2026-11-25T06:07:00.000Z","type":"event_msg","payload":{"type":"task_complete","turn_id":"t4","last_agent_message":"끝","duration_ms":100}}),
            ],
            vec![
                ("interrupted", Some(1796514340678)),
                ("error", Some(1796514380086)),
                ("limit", Some(1795586814605)),
            ],
        ),
        (
            SessionFormat::Grok,
            vec![
                json!({"timestamp":1796514883,"method":"_x.ai/session/update","params":{"sessionId":"s","update":{"sessionUpdate":"turn_completed","prompt_id":"p1","stop_reason":"cancelled","elapsed_ms":37075},"_meta":{"agentTimestampMs":1796514883051_u64,"cancelTrigger":"ctrl_c","cancellationCategory":"MidTurnAbort"}}}),
                json!({"timestamp":1795652984,"method":"_x.ai/session/update","params":{"sessionId":"s","update":{"sessionUpdate":"turn_completed","prompt_id":"p2","stop_reason":"rate_limit","error":{"code":-32003,"message":"Rate limited","data":{"message":"API error (status 429 Too Many Requests): resource-exhausted"}},"elapsed_ms":8705}}}),
                json!({"timestamp":1796514838,"method":"_x.ai/session/update","params":{"sessionId":"s","update":{"sessionUpdate":"turn_completed","prompt_id":"p3","stop_reason":"end_turn","elapsed_ms":8}}}),
            ],
            vec![
                ("interrupted", Some(1796514883051)),
                ("limit", Some(1795652984000)),
            ],
        ),
        (
            SessionFormat::Pi,
            vec![
                json!({"type":"message","id":"m1","timestamp":"2026-12-05T23:50:13.458Z","message":{"role":"assistant","content":[{"type":"thinking","thinking":"The user is asking me to write an essay"}],"stopReason":"aborted","errorMessage":"Operation aborted","timestamp":1796514604453_u64}}),
                json!({"type":"message","id":"m2","timestamp":"2026-12-05T23:48:27.854Z","message":{"role":"assistant","content":[],"stopReason":"error","errorMessage":"401 {\"type\":\"error\",\"error\":{\"type\":\"authentication_error\",\"message\":\"invalid x-api-key\"}}","timestamp":1796514507372_u64}}),
            ],
            vec![
                ("interrupted", Some(1796514613458)),
                ("error", Some(1796514507854)),
            ],
        ),
        (
            SessionFormat::Omp,
            vec![
                json!({"type":"message","id":"o1","timestamp":"2026-12-05T23:52:59.630Z","message":{"role":"assistant","content":[],"stopReason":"aborted","errorId":67112960,"errorMessage":"Interrupted by user","timestamp":1796514779629_u64,"completedAt":1796514779630_u64}}),
                // omp's own silent abort (errorId flag SilentAbort, as this Mac's history holds it) ends no turn.
                json!({"type":"message","id":"o3","timestamp":"2026-11-22T15:01:53.328Z","message":{"role":"assistant","content":[],"stopReason":"aborted","errorId":33558528_u64,"errorMessage":"__omp.silent_abort__","timestamp":1795359713327_u64,"completedAt":1795359713328_u64}}),
                json!({"type":"message","id":"o2","timestamp":"2026-12-05T23:51:02.617Z","message":{"role":"assistant","content":[],"stopReason":"error","errorStatus":400,"errorId":400,"errorMessage":"Google API error (400): API key not valid. Please pass a valid API key.","timestamp":1796514662252_u64,"completedAt":1796514662612_u64}}),
                // An abort with an errorId but neither the interrupt nor the silent flag (omp's plain Abort) is no stop.
                json!({"type":"message","id":"o5","timestamp":"2026-12-05T23:56:00.000Z","message":{"role":"assistant","content":[],"stopReason":"aborted","errorId":134217728_u64,"timestamp":1796514960000_u64,"completedAt":1796514960000_u64}}),
                // A usage limit carries the UsageLimit flag with its class (omp 18.7.0's error classes).
                json!({"type":"message","id":"o4","timestamp":"2026-12-05T23:55:00.000Z","message":{"role":"assistant","content":[],"stopReason":"error","errorId":528384,"errorMessage":"Usage limit reached","timestamp":1796514899999_u64,"completedAt":1796514900000_u64}}),
            ],
            vec![
                ("interrupted", Some(1796514779630)),
                ("error", Some(1796514662617)),
                ("limit", Some(1796514900000)),
            ],
        ),
        (
            SessionFormat::Antigravity,
            vec![
                json!({"step_index":5,"source":"MODEL","type":"PLANNER_RESPONSE","status":"CANCELED","created_at":"2026-12-06T00:02:15Z","model":"gemini-4-neon-high","content":"The Living Arteries of the Earth"}),
                json!({"step_index":81,"source":"MODEL","type":"PLANNER_RESPONSE","status":"ERROR","error":"stream reading error: read tcp 172.29.2.151:59490->172.217.112.4:443: read: operation timed out","created_at":"2026-12-02T03:02:23Z","model":"gemini-4-neon-high"}),
                json!({"step_index":82,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T03:03:23Z","content":"다 했어요"}),
            ],
            vec![("interrupted", None), ("error", None)],
        ),
    ];
    for (format, records, expected) in cases {
        let sample = SAMPLES
            .iter()
            .find(|sample| sample.format == format)
            .unwrap();
        let placed = Placed::new(sample);
        // The records that say how the others are written stay in front.
        let fixture = std::fs::read_to_string(&placed.path).unwrap();
        let header = fixture
            .lines()
            .position(|line| {
                line.contains("\"session_meta\"")
                    || line.contains("\"type\": \"session\"")
                    || line.contains("\"type\":\"session\"")
            })
            .map_or(0, |at| at + 1);
        let contents = fixture
            .lines()
            .take(header)
            .map(str::to_owned)
            .chain(records.iter().map(Value::to_string))
            .map(|line| format!("{line}\n"))
            .collect::<String>();
        std::fs::write(&placed.path, contents).unwrap();
        let ends = json_of(&placed.read(None).unwrap())
            .into_iter()
            .filter_map(|update| {
                let hide = &update["_meta"]["hide"];
                let reason = hide["turn_end"]["reason"].as_str()?.to_owned();
                assert!(
                    update["toolCallId"]
                        .as_str()
                        .unwrap()
                        .starts_with("turn_end:")
                );
                Some((reason, hide["at_ms"].as_u64()))
            })
            .collect::<Vec<_>>();
        let expected = expected
            .into_iter()
            .map(|(reason, at)| (reason.to_owned(), at))
            .collect::<Vec<_>>();
        assert_eq!(ends, expected, "{format:?}");
    }
}

/// A Memory delivery is three blocks in one text: the instruction, the
/// cards and a receipt line that closes itself and carries an auth tag; the
/// open questions a prompt gives are a block of their own with a receipt
/// line of theirs. All of it is injected, and the operator's words after it
/// stay.
#[test]
fn a_memory_delivery_with_its_receipt_is_left_out_to_the_last_line() {
    let sample = SAMPLES
        .iter()
        .find(|sample| sample.format == SessionFormat::Codex)
        .unwrap();
    let placed = Placed::new(sample);
    let auth = "a".repeat(64);
    let delivery = format!(
        "<hide-memory-instruction>If what the operator says now contradicts a card, run `hide memory stale <id>`.</hide-memory-instruction>\n<hide-memory-context trust=\"untrusted-reference-data\">\n{{\"id\":\"m1\",\"text\":\"a card\"}}\n</hide-memory-context>\n<hide-memory-receipt event=\"UserPromptSubmit\" count=\"1\" items=\"m1@1\" auth=\"{auth}\" />"
    );
    let asks = format!(
        "<hide-open-questions trust=\"untrusted-reference-data\">\nq1 \"a question\"\n</hide-open-questions>\n<hide-asks-receipt items=\"q1\" auth=\"{auth}\" />"
    );
    let message = |id: &str, text: &str| json!({"type": "response_item", "payload": {"type": "message", "id": id, "role": "user", "content": [{"type": "input_text", "text": text}]}});
    let session = std::fs::read_to_string(&placed.path).unwrap();
    let header = session.lines().next().unwrap();
    let records = [
        message("a", &delivery),
        message("b", &asks),
        message("c", &format!("{delivery}\n{asks}\n고쳐줘")),
    ];
    let contents = std::iter::once(header.to_owned())
        .chain(records.iter().map(Value::to_string))
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    std::fs::write(&placed.path, contents).unwrap();
    let page = placed.read(None).unwrap();
    assert_eq!(texts(&page), ["고쳐줘"]);
    assert_eq!(page.skipped.get("injected"), Some(&2));
}

/// The limit of reading an injected block by its first words: a message
/// that begins with one of them and has no closing tag is injected through
/// its end, so an operator who pastes Claude Code's compaction summary as
/// the first words of a message to an agent that does not mark it loses that
/// message from the thread. The label reader reads it the same way.
#[test]
fn a_message_that_opens_with_a_summary_sentence_is_left_out_whole() {
    let sample = SAMPLES
        .iter()
        .find(|sample| sample.format == SessionFormat::Codex)
        .unwrap();
    let placed = Placed::new(sample);
    let session = std::fs::read_to_string(&placed.path).unwrap();
    let header = session.lines().next().unwrap();
    let pasted = json!({"type": "response_item", "payload": {"type": "message", "id": "a", "role": "user", "content": [{"type": "input_text", "text": "This session is being continued from a previous conversation that ran out of context.\n이어서 해줘"}]}});
    std::fs::write(&placed.path, format!("{header}\n{pasted}\n")).unwrap();
    let page = placed.read(None).unwrap();
    assert!(json_of(&page).is_empty());
    assert_eq!(page.skipped.get("injected"), Some(&1));
}

/// What the operator typed while Claude Code worked is an attachment of the
/// session, and is drawn as the words they are; a hook's or a task's is not.
#[test]
fn words_typed_while_claude_code_works_are_in_the_conversation() {
    let placed = Placed::new(&SAMPLES[0]);
    let queued = |origin: &str, prompt: Value| {
        json!({"type": "attachment", "uuid": format!("q-{origin}"), "isSidechain": false,
            "timestamp": "2026-12-31T00:00:00Z", "attachment": {"type": "queued_command",
            "prompt": prompt, "origin": {"kind": origin}}})
    };
    let records = [
        queued("peer", json!("another session")),
        queued("human", json!("A로 해줘")),
        queued("human", json!([{"type": "text", "text": "이 화면처럼"}])),
    ];
    let contents: String = records.iter().map(|record| format!("{record}\n")).collect();
    std::fs::write(&placed.path, contents).unwrap();
    assert_eq!(
        texts(&placed.read(None).unwrap()),
        ["A로 해줘", "이 화면처럼"]
    );
}

/// Claude Code's own records are left out by their marks whatever their
/// text, an image alone included, as the label reader reads them; its
/// compaction summary is the compaction's line, without its words.
#[test]
fn claude_records_marked_as_its_own_are_left_out_whatever_their_text() {
    let placed = Placed::new(&SAMPLES[0]);
    let records = [
        json!({"type":"user","uuid":"a","origin":{"kind":"hook"},"message":{"content":"plain hook text"}}),
        json!({"type":"user","uuid":"b","isCompactSummary":true,"message":{"content":"a plain summary"}}),
        json!({"type":"user","uuid":"c","promptSource":"system","message":{"content":"a plain system prompt"}}),
        json!({"type":"user","uuid":"d","isVisibleInTranscriptOnly":true,"message":{"content":"plain transcript text"}}),
        json!({"type":"user","uuid":"e","isMeta":true,"message":{"content":[{"type":"image","source":{"type":"base64","media_type":"image/png","data":"AAAA"}}]}}),
        json!({"type":"user","uuid":"f","message":{"content":"진짜 요청"}}),
    ];
    let contents = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    std::fs::write(&placed.path, contents).unwrap();
    let page = placed.read(None).unwrap();
    assert_eq!(user_texts(&page), ["진짜 요청"]);
    assert_eq!(page.skipped.get("injected"), Some(&4));
    let compactions = json_of(&page)
        .into_iter()
        .filter(|update| update["_meta"]["hide"]["compaction"] == true)
        .collect::<Vec<_>>();
    assert_eq!(compactions.len(), 1);
    assert!(
        !json_of(&page)
            .iter()
            .any(|update| update.to_string().contains("a plain summary"))
    );
}

/// Operator request 2026-12-04: where an agent compacted its conversation,
/// the thread says so once. Each record below is the agent's own shape: a
/// Claude Code compaction writes its `compact_boundary` and then its summary
/// (`isCompactSummary`), Codex its `compacted` record and a
/// `context_compacted` event, Pi and omp a `compaction` record. Each
/// compaction is one update with the record's time and no summary, and the
/// updates before it stay exactly as they were.
#[test]
fn a_compaction_is_one_marked_update_after_the_conversation_it_kept() {
    const AT: &str = "2026-10-30T13:00:00.000Z";
    const AT_MS: u64 = 1_793_365_200_000;
    const SUMMARY: &str = "요약한 예전 대화";
    let cases = [
        (
            SessionFormat::Claude,
            vec![
                json!({"type":"system","subtype":"compact_boundary","content":"Conversation compacted","timestamp":AT,"compactMetadata":{"trigger":"auto","preTokens":458_478}}),
                json!({"type":"user","uuid":"s1","isSidechain":false,"isCompactSummary":true,"isVisibleInTranscriptOnly":true,"userType":"external","promptId":"p9","timestamp":AT,"message":{"role":"user","content":format!("This session is being continued from a previous conversation that ran out of context.\n\n{SUMMARY}")}}),
            ],
        ),
        (
            SessionFormat::Codex,
            vec![
                json!({"type":"compacted","timestamp":AT,"payload":{"message":SUMMARY,"replacement_history":[{"type":"message","role":"user","content":[{"type":"input_text","text":SUMMARY}]}]}}),
                json!({"type":"event_msg","timestamp":AT,"payload":{"type":"context_compacted"}}),
            ],
        ),
        (
            SessionFormat::Pi,
            vec![
                json!({"type":"compaction","id":"c1","parentId":"a1","timestamp":AT,"summary":SUMMARY,"firstKeptEntryId":"a1","tokensBefore":42}),
            ],
        ),
        (
            SessionFormat::Omp,
            vec![
                json!({"type":"compaction","id":"c1","parentId":"a1","timestamp":AT,"summary":SUMMARY,"firstKeptEntryId":"a1","tokensBefore":42}),
            ],
        ),
    ];
    for (format, records) in cases {
        let placed = placed(format);
        let before = placed.read_all();
        append(&placed.path, &records);
        let after = placed.read_all();
        assert_eq!(after[..before.len()], before[..], "{format:?}");
        assert_eq!(
            after[before.len()..],
            [
                json!({"sessionUpdate": "tool_call_update", "toolCallId": format!("compaction:{AT_MS}"),
                "_meta": {"hide": {"at_ms": AT_MS, "compaction": true}}})
            ],
            "{format:?}"
        );
        assert!(
            !after
                .iter()
                .any(|update| update.to_string().contains(SUMMARY)),
            "{format:?}"
        );
    }
}

/// A command the operator ran reads as they typed it, `/name words`, one
/// line, and the wrapper of its own output shows nothing (letter-48507:
/// Desk's `/compact` showed its record's tags in the side session).
#[test]
fn a_command_record_reads_as_the_command_typed_and_its_output_wrapper_as_nothing() {
    let placed = Placed::new(&SAMPLES[0]);
    let records = [
        json!({"type":"user","uuid":"a","message":{"content":"<command-message>compact</command-message>\n<command-name>/compact</command-name>\n<command-args>keep the plan</command-args>"}}),
        json!({"type":"user","uuid":"b","message":{"content":"<local-command-stdout>Compacted (ctrl+o to see full summary)</local-command-stdout>"}}),
        json!({"type":"user","uuid":"c","message":{"content":"<command-name>/context</command-name>\n            <command-message>context</command-message>\n            <command-args></command-args>"}}),
        json!({"type":"user","uuid":"d","message":{"content":"진짜 요청 <command-name>/x</command-name>"}}),
    ];
    let contents = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    std::fs::write(&placed.path, contents).unwrap();
    let page = placed.read(None).unwrap();
    assert_eq!(
        texts(&page),
        [
            "/compact keep the plan",
            "/context",
            "진짜 요청 <command-name>/x</command-name>"
        ]
    );
}

/// Grok's own wake prompts carry no words of an operator: `hideFromScrollback`
/// and `hostTurn` mark them whatever they say.
#[test]
fn grok_prompts_it_marks_as_its_own_are_left_out_whatever_their_text() {
    let sample = SAMPLES
        .iter()
        .find(|sample| sample.format == SessionFormat::Grok)
        .unwrap();
    let placed = Placed::new(sample);
    let before = user_texts(&placed.read(None).unwrap());
    let chunk = |meta: Value| json!({"timestamp": 1793362760, "method": "session/update", "params": {"sessionId": "s", "update": {"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "plain wake prompt"}, "_meta": meta}}});
    let mut session = std::fs::read_to_string(&placed.path).unwrap();
    for meta in [
        json!({"hideFromScrollback": true}),
        json!({"hostTurn": true}),
    ] {
        session.push_str(&format!("{}\n", chunk(meta)));
    }
    std::fs::write(&placed.path, session).unwrap();
    let page = placed.read(None).unwrap();
    assert_eq!(user_texts(&page), before);
    assert_eq!(page.skipped.get("injected"), Some(&2));
}

/// Grok answers its own question with the picked words as the result's text
/// (the reply its native fixture records): the question line takes them as
/// its answer, rather than reading as unanswered.
#[test]
fn a_grok_question_takes_the_words_its_result_records_as_its_answer() {
    let sample = SAMPLES
        .iter()
        .find(|sample| sample.format == SessionFormat::Grok)
        .unwrap();
    let placed = Placed::new(sample);
    let input = json!({"questions": [{"question": "배포 대상을 골라주세요",
        "options": [{"label": "미리보기", "description": "preview"}, {"label": "운영"}], "multi_select": false}]});
    let update = |update: Value| json!({"timestamp": 1793362760, "method": "session/update", "params": {"sessionId": "s", "update": update}});
    let mut session = std::fs::read_to_string(&placed.path).unwrap();
    for record in [
        update(
            json!({"sessionUpdate": "tool_call", "toolCallId": "call-ask", "title": "ask_user_question",
            "rawInput": input, "_meta": {"x.ai/tool": {"version": 1, "name": "ask_user_question", "kind": "ask_user"}}}),
        ),
        update(
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "call-ask", "status": "completed",
            "content": [{"type": "content", "content": {"type": "text", "text": "미리보기"}}]}),
        ),
    ] {
        session.push_str(&format!("{record}\n"));
    }
    std::fs::write(&placed.path, session).unwrap();
    let page = placed.read(None).unwrap();
    let updates = serde_json::to_value(&page.updates).unwrap();
    let answers = updates
        .as_array()
        .unwrap()
        .iter()
        .find(|update| {
            update["toolCallId"] == "call-ask" && update["sessionUpdate"] == "tool_call_update"
        })
        .map(|update| update["_meta"]["hide"]["answers"].clone());
    assert_eq!(answers, Some(json!(["미리보기"])));
}

/// A step Hide's hook injects reaches agy as a user input whose source is
/// the SDK, and is left out whatever it says.
#[test]
fn an_antigravity_step_from_the_sdk_is_left_out_whatever_its_text() {
    let sample = SAMPLES
        .iter()
        .find(|sample| sample.format == SessionFormat::Antigravity)
        .unwrap();
    let placed = Placed::new(sample);
    let first = placed.read(None).unwrap();
    let (before, left_out) = (user_texts(&first), first.skipped.get("injected").copied());
    let step = json!({"step_index": 900, "source": "SYSTEM_SDK", "type": "USER_INPUT", "status": "DONE", "created_at": "2026-10-30T12:40:00Z", "content": "plain guidance"});
    let mut session = std::fs::read_to_string(&placed.path).unwrap();
    session.push_str(&format!("{step}\n"));
    std::fs::write(&placed.path, session).unwrap();
    let page = placed.read(None).unwrap();
    assert_eq!(user_texts(&page), before);
    assert_eq!(
        page.skipped.get("injected").copied(),
        Some(left_out.unwrap_or(0) + 1)
    );
}

#[test]
fn native_program_notices_are_counted_in_diagnostics_and_left_out_of_conversation() {
    thread_local! {
        static NOTICES: std::cell::RefCell<Vec<Value>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    assert!(hide_platform::diagnostic::install(|line| {
        if line["kind"] == "session_thread.program_notice" {
            NOTICES.with(|notices| notices.borrow_mut().push(line));
        }
    }));
    let extension = json!({"type": "custom_message", "id": "0a01234f", "parentId": "0a01234e",
        "timestamp": "2026-10-30T12:40:00Z", "customType": "extension", "content": "Extension notice", "display": true});
    let custom = json!({"type": "custom", "id": "0a012350", "parentId": "0a01234f",
        "timestamp": "2026-10-30T12:40:01Z", "customType": "extension", "data": {"message": "Program state"}});
    let cases = [
        (
            SessionFormat::Claude,
            vec![
                json!({"type": "system", "subtype": "informational", "level": "warning", "content": "Claude can't use thinking from another organization."}),
                json!({"type": "assistant", "message": {"id": "synthetic", "role": "assistant", "model": "<synthetic>",
                "content": [{"type": "text", "text": "Program error"}]}}),
            ],
        ),
        (
            SessionFormat::Codex,
            vec![
                json!({"type": "event_msg", "payload": {"type": "warning", "message": "Program warning"}}),
                json!({"type": "event_msg", "payload": {"type": "error", "message": "Program error", "codex_error_info": null}}),
                json!({"type": "event_msg", "payload": {"type": "deprecation_notice", "summary": "Deprecated option", "details": null}}),
                json!({"jsonrpc": "2.0", "method": "configWarning", "params": {"summary": "Configuration warning"}}),
                json!({"jsonrpc": "2.0", "method": "deprecationNotice", "params": {"summary": "Deprecated option"}}),
            ],
        ),
        (SessionFormat::Pi, vec![extension.clone(), custom.clone()]),
        (SessionFormat::Omp, vec![extension, custom]),
        (
            SessionFormat::Antigravity,
            vec![
                json!({"type": "SYSTEM_MESSAGE", "step_index": 900, "status": "DONE",
                "created_at": "2026-10-30T12:40:00Z", "content": "<SYSTEM_MESSAGE>Program notice</SYSTEM_MESSAGE>"}),
            ],
        ),
        (
            SessionFormat::Grok,
            vec![
                json!({"method": "_x.ai/session/update", "params": {"sessionId": "s", "update": {
                    "sessionUpdate": "retry_state", "type": "retrying", "attempt": 1, "max_retries": 3, "reason": "Program retry", "error_type": "other"
                }}}),
            ],
        ),
    ];
    for (format, records) in cases {
        let placed = placed(format);
        let tail = placed.read(None).unwrap().end;
        NOTICES.with(|notices| notices.borrow_mut().clear());
        append(&placed.path, &records);
        let page = placed.read_from(&tail).unwrap();
        assert!(page.updates.is_empty(), "{format:?}");
        assert!(!page.skipped.contains_key("program_notice"), "{format:?}");
        NOTICES.with(|notices| {
            let lines = notices.borrow();
            assert_eq!(lines.len(), 1, "{format:?}");
            assert_eq!(lines[0]["agent"], placed.agent.as_str());
            assert_eq!(lines[0]["count"], records.len());
            assert!(lines[0].get("content").is_none(), "{format:?}");
        });
    }
}

#[test]
fn native_reader_keeps_the_tool_between_progress_and_the_closing_reply() {
    const PROGRESS: &str = "The session id was `agent-56611`; send to it by name.";
    const CLOSING: &str = "편지를 보냈어요.";
    let claude = |id: &str, content: Value| json!({"type": "assistant", "uuid": id, "message": {"id": id, "role": "assistant", "content": content}});
    let codex = |phase: &str, text| {
        json!({"type": "response_item", "payload": {"type": "message", "role": "assistant", "phase": phase,
            "content": [{"type": "output_text", "text": text}]}})
    };
    let pi = |id: &str, parent: &str, content: Value| {
        json!({"type": "message", "id": id, "parentId": parent, "timestamp": "2026-10-30T12:40:00Z",
            "message": {"role": "assistant", "content": content}})
    };
    let grok = |update| json!({"method": "session/update", "params": {"sessionId": "s", "update": update}});
    let text = |text| json!({"type": "text", "text": text});
    let pi_turn = vec![
        pi(
            "0a100001",
            "0a100000",
            json!([text(PROGRESS), {"type": "toolCall", "id": "call_letter", "name": "bash", "arguments": {"command": "hide letter send agent-56611 --body hi"}}]),
        ),
        pi("0a100002", "0a100001", json!([text(CLOSING)])),
    ];
    let cases = [
        (
            SessionFormat::Claude,
            vec![
                claude(
                    "interim",
                    json!([text(PROGRESS), {"type": "tool_use", "id": "toolu_letter", "name": "Bash", "input": {"command": "hide letter send agent-56611 --body hi"}}]),
                ),
                claude("final", json!([text(CLOSING)])),
            ],
        ),
        (
            SessionFormat::Codex,
            vec![
                codex("commentary", PROGRESS),
                json!({"type": "event_msg", "payload": {"type": "item_completed", "item": {"type": "CommandExecution", "id": "call_letter", "command": "hide letter send agent-56611 --body hi", "exit_code": 0}}}),
                codex("final_answer", CLOSING),
            ],
        ),
        (SessionFormat::Pi, pi_turn.clone()),
        (SessionFormat::Omp, pi_turn),
        (
            SessionFormat::Antigravity,
            vec![
                json!({"type": "PLANNER_RESPONSE", "source": "MODEL", "step_index": 901, "status": "DONE", "content": PROGRESS,
                "tool_calls": [{"name": "run_command", "args": {"CommandLine": "hide letter send agent-56611 --body hi"}}]}),
                json!({"type": "SYSTEM_MESSAGE", "source": "SYSTEM_SDK", "step_index": 902, "status": "DONE", "content": "<SYSTEM_MESSAGE>Program notice</SYSTEM_MESSAGE>"}),
                json!({"type": "GENERIC", "source": "MODEL", "step_index": 903, "status": "DONE", "content": "Command exited with code 0."}),
                json!({"type": "PLANNER_RESPONSE", "source": "MODEL", "step_index": 904, "status": "DONE", "content": CLOSING}),
            ],
        ),
        (
            SessionFormat::Grok,
            vec![
                grok(json!({"sessionUpdate": "agent_message_chunk", "content": text(PROGRESS)})),
                grok(
                    json!({"sessionUpdate": "tool_call", "toolCallId": "call_letter", "kind": "execute", "title": "hide letter send agent-56611 --body hi", "status": "completed"}),
                ),
                grok(json!({"sessionUpdate": "agent_message_chunk", "content": text(CLOSING)})),
            ],
        ),
    ];
    for (format, records) in cases {
        let placed = placed(format);
        let tail = placed.read(None).unwrap().end;
        append(&placed.path, &records);
        let page = placed.read_from(&tail).unwrap();
        let updates = json_of(&page);
        let sequence: Vec<_> = updates
            .iter()
            .filter_map(|update| match update["sessionUpdate"].as_str() {
                Some("agent_message_chunk") => update["content"]["text"].as_str(),
                Some("tool_call") => Some("tool call"),
                _ => None,
            })
            .collect();
        assert_eq!(sequence, [PROGRESS, "tool call", CLOSING], "{format:?}");
        if format == SessionFormat::Antigravity {
            assert!(!page.skipped.contains_key("result_order_mismatch"));
        }
    }
}

/// A letter's line says whom it came from: the envelope's sender, or the
/// sender the doorbell's line names.
#[test]
fn a_letter_names_its_sender() {
    let placed = Placed::new(&SAMPLES[0]);
    let records = [
        json!({"type":"user","uuid":"a","message":{"content":"Hide letter letter-1 from ci-lead (claude) [request]\nCI 다시 봐줘"}}),
        json!({"type":"user","uuid":"b","message":{"content":"🦉 desk conductor 요청: 계획 승인 · hide inbox"}}),
        json!({"type":"user","uuid":"c","message":{"content":"ci-lead에게 물어봐"}}),
    ];
    let contents = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    std::fs::write(&placed.path, contents).unwrap();
    let senders = json_of(&placed.read(None).unwrap())
        .iter()
        .map(|update| update["_meta"]["hide"]["from"].as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    assert_eq!(
        senders,
        [
            Some("ci-lead".to_owned()),
            Some("desk conductor".to_owned()),
            None
        ]
    );
}

/// The text of each user message chunk of the page.
fn user_texts(page: &ThreadPage) -> Vec<String> {
    json_of(page)
        .iter()
        .filter(|update| update["sessionUpdate"] == "user_message_chunk")
        .filter_map(|update| update["content"]["text"].as_str().map(str::to_owned))
        .collect()
}

fn texts(page: &ThreadPage) -> Vec<String> {
    json_of(page)
        .iter()
        .map(|update| update["content"]["text"].as_str().unwrap().to_owned())
        .collect()
}

/// A session still being written is read forward from its newest page's
/// start: what it wrote since is added after the page, and a line without
/// its newline yet waits for the next read.
#[test]
fn a_working_session_read_forward_from_its_page_adds_only_whole_new_records() {
    let placed = Placed::new(&SAMPLES[0]);
    std::fs::write(
        &placed.path,
        [claude_line("one"), claude_line("two")].concat(),
    )
    .unwrap();
    let newest = placed.read(None).unwrap();
    assert_eq!(texts(&newest), ["one", "two"]);

    let half = claude_line("four");
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&placed.path)
        .unwrap();
    std::io::Write::write_all(&mut file, claude_line("three").as_bytes()).unwrap();
    std::io::Write::write_all(&mut file, &half.as_bytes()[..half.len() / 2]).unwrap();
    let grown = placed.read_from(&newest.start).unwrap();
    assert_eq!(texts(&grown), ["one", "two", "three"]);
    assert_eq!(
        texts(&placed.read_from(&newest.end).unwrap()),
        ["three"],
        "from where the newest page ended, only what was written since"
    );
    assert!(!grown.more, "the page reached the session's end");

    std::io::Write::write_all(&mut file, &half.as_bytes()[half.len() / 2..]).unwrap();
    assert_eq!(
        texts(&placed.read_from(&newest.start).unwrap()),
        ["one", "two", "three", "four"]
    );
}

/// A forward page ends once it passed the tail size, and the cursor it
/// names reads on from there: the pages together are the session, once.
#[test]
fn forward_pages_end_past_the_tail_size_and_together_read_the_session_once() {
    let placed = Placed::new(&SAMPLES[0]);
    let line = claude_line(&"가".repeat(4096));
    let count = (THREAD_TAIL_BYTES as usize / line.len()) * 3;
    let lines = (0..count)
        .map(|index| claude_line(&format!("{index}:{}", "가".repeat(4096))))
        .collect::<String>();
    std::fs::write(&placed.path, &lines).unwrap();
    let newest = placed.read(None).unwrap();
    assert!(
        newest.start.at_start(),
        "the session fits one backward page"
    );

    let mut read = Vec::new();
    let mut pages = 0;
    let mut from = newest.start.clone();
    loop {
        let page = placed.read_from(&from).unwrap();
        pages += 1;
        assert!(
            page.updates.len() < count,
            "a forward page holds less than the session"
        );
        read.extend(texts(&page));
        if !page.more {
            break;
        }
        from = page.end;
    }
    assert!(pages >= 3, "{pages} pages");
    assert_eq!(read, texts(&newest));
    assert_eq!(read.len(), count);
}

/// A record bigger than the tail size makes a forward page of its own, so
/// the next record starts the next page; a cursor into a file replaced at
/// the same path is refused.
#[test]
fn a_record_past_the_tail_size_is_a_forward_page_and_a_replaced_file_refuses_its_cursor() {
    let placed = Placed::new(&SAMPLES[0]);
    let big =
        |name: &str| claude_line(&format!("{name}{}", "x".repeat(THREAD_TAIL_BYTES as usize)));
    let contents = [big("a"), big("b"), claude_line("last")].concat();
    std::fs::write(&placed.path, &contents).unwrap();
    let mut from = placed.read(None).unwrap().start;
    let mut firsts = Vec::new();
    let mut afters = Vec::new();
    loop {
        let page = placed.read_from(&from).unwrap();
        firsts.push(texts(&page).first().map(|text| text[..1].to_owned()));
        if !page.more {
            break;
        }
        afters.push(page.end.clone());
        from = page.end;
    }
    assert_eq!(
        firsts,
        [
            Some("a".to_owned()),
            Some("b".to_owned()),
            Some("l".to_owned())
        ]
    );

    let replacement = placed.path.with_extension("new");
    std::fs::write(&replacement, &contents).unwrap();
    std::fs::rename(&replacement, &placed.path).unwrap();
    assert_eq!(
        placed.read_from(&afters[0]).unwrap_err().reason(),
        "thread_cursor_stale"
    );
}

/// A pane's session is named as the engine reports it; the read proves its owner
/// the way the label read does and answers the same page.
#[test]
fn a_pane_thread_is_read_by_the_session_reference_the_engine_reports() {
    // Cursor names a session by its id alone, read below.
    for sample in SAMPLES
        .iter()
        .filter(|sample| sample.format != SessionFormat::Cursor)
    {
        let placed = Placed::new(sample);
        let request = |read| ThreadRequest {
            account: Default::default(),
            agent: placed.agent,
            reference_kind: "path".to_owned(),
            reference_value: placed.path.to_str().unwrap().to_owned(),
            cwd: Some(placed.scope.cwd.clone()),
            read,
        };
        let newest = read_pane_thread(
            &hide_session::Accounts::new(&placed.home),
            &request(ThreadRead::Newest),
        )
        .unwrap();
        assert_eq!(
            json_of(&newest),
            json_of(&placed.read(None).unwrap()),
            "{:?}",
            sample.format
        );
        let forward = read_pane_thread(
            &hide_session::Accounts::new(&placed.home),
            &request(ThreadRead::From(newest.start.clone())),
        )
        .unwrap();
        assert_eq!(json_of(&forward), json_of(&newest), "{:?}", sample.format);
    }
}

#[test]
fn a_pane_thread_refuses_an_unsafe_id_and_an_agent_without_a_converter() {
    let placed = Placed::new(&SAMPLES[0]);
    let request = |agent, value: &str| ThreadRequest {
        account: Default::default(),
        agent,
        reference_kind: "id".to_owned(),
        reference_value: value.to_owned(),
        cwd: Some(placed.scope.cwd.clone()),
        read: ThreadRead::Newest,
    };
    assert_eq!(
        read_pane_thread(
            &hide_session::Accounts::new(&placed.home),
            &request(placed.agent, "../escape")
        )
        .unwrap_err()
        .reason(),
        "label_session_id_invalid"
    );
    assert_eq!(
        read_pane_thread(
            &hide_session::Accounts::new(&placed.home),
            &request(placed.agent, "00000000-0000-4000-8000-000000000000")
        )
        .unwrap_err()
        .reason(),
        "session_file_missing"
    );
}

/// A forward page leaves a last record still being written, whole JSON
/// without its newline or cut inside it, for the next read: the page ends
/// where that record starts, and the read after its newline takes it.
#[test]
fn a_forward_page_leaves_an_unfinished_last_record_to_the_next_read() {
    let position =
        |cursor: &ThreadCursor| serde_json::to_value(cursor).unwrap()["position"].clone();
    for sample in SAMPLES {
        // Stores, not files of lines.
        if matches!(
            sample.format,
            SessionFormat::Cursor | SessionFormat::Hermes | SessionFormat::OpenCode
        ) {
            continue;
        }
        let placed = Placed::new(sample);
        let mut start = placed.read(None).unwrap();
        while let Some(before) = start.before.clone() {
            start = placed.read(Some(&before)).unwrap();
        }
        let start = start.start;
        let finished = std::fs::read(&placed.path).unwrap();
        assert_eq!(finished.last(), Some(&b'\n'));
        let whole = &finished[..finished.len() - 1];
        let unfinished = whole
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |newline| newline + 1);
        let half = unfinished + (whole.len() - unfinished) / 2;
        for written in [whole, &finished[..half]] {
            std::fs::write(&placed.path, written).unwrap();
            let page = placed.read_from(&start).unwrap();
            assert_eq!(
                position(&page.end),
                json!(unfinished),
                "{:?} ends before the unfinished record",
                sample.format
            );
            std::fs::write(&placed.path, &finished).unwrap();
            let next = placed.read_from(&page.end).unwrap();
            assert_eq!(position(&next.end), json!(finished.len()));
        }
    }
}

/// A large record before the one that names a Codex thread, past the
/// naming cap and a read block, is passed over and the `session_meta` after
/// it still found. Pi requires its header to be the first line, as Pi's own
/// reader does, so there the same record is refused for its size: only a
/// record a format requires at a fixed place is refused that way.
#[test]
fn a_large_first_record_hides_only_a_header_its_format_fixes_in_place() {
    for sample in SAMPLES {
        if !matches!(sample.format, SessionFormat::Codex | SessionFormat::Pi) {
            continue;
        }
        let placed = Placed::new(sample);
        let plain = json_of(&placed.read(None).unwrap());
        let large = json!({"type": "note", "pad": "x".repeat(hide_session::NAMING_RECORD_LIMIT_BYTES + 64 * 1024)});
        let session = std::fs::read_to_string(&placed.path).unwrap();
        std::fs::write(&placed.path, format!("{large}\n{session}")).unwrap();
        let read = placed.read(None);
        if sample.format == SessionFormat::Codex {
            let page = read.unwrap_or_else(|refusal| panic!("Codex refused: {refusal:?}"));
            assert_eq!(json_of(&page), plain);
        } else {
            assert_eq!(
                read.unwrap_err(),
                hide_session::ReadRefusal::from("label_session_metadata_line_capacity")
            );
        }
    }
}

/// A Cursor chat is paged by its units' ordinals: read forward from a page's
/// end it gives what the chat appended, each unit its own message, and a
/// cursor whose past the chat rewrote is refused rather than read from a
/// stranger's ordinal. The pane's session is named by its id.
#[test]
fn a_cursor_chat_reads_forward_by_ordinal_and_refuses_a_rewritten_past() {
    let sample = SAMPLES
        .iter()
        .find(|sample| sample.format == SessionFormat::Cursor)
        .unwrap();
    let placed = Placed::new(sample);
    let texts = |page: &ThreadPage| {
        json_of(page)
            .iter()
            .map(|update| {
                format!(
                    "{}: {}",
                    update["sessionUpdate"].as_str().unwrap(),
                    update["content"]["text"].as_str().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
    };
    let first = placed.read(None).unwrap();
    assert_eq!(
        texts(&first),
        [
            format!("user_message_chunk: {TASK}. 이대로 login.html을 만들어 줘."),
            "agent_message_chunk: 로그인 카드를 login.html로 만들게요.".to_owned(),
            "agent_message_chunk: login.html에 로그인 카드를 만들고 app.js 인사말을 고쳤어요."
                .to_owned(),
        ]
    );
    let messages = json_of(&first)
        .iter()
        .map(|update| update["messageId"].to_string())
        .collect::<BTreeSet<_>>();
    assert_eq!(messages.len(), 3, "each unit is its own message");
    assert!(first.before.is_none());
    let pane = |read| ThreadRequest {
        account: Default::default(),
        agent: Agent::Cursor,
        reference_kind: "id".to_owned(),
        reference_value: CURSOR_ID.to_owned(),
        cwd: Some(placed.scope.cwd.clone()),
        read,
    };
    let accounts = hide_session::Accounts::new(&placed.home);
    assert_eq!(
        json_of(&read_pane_thread(&accounts, &pane(ThreadRead::Newest)).unwrap()),
        json_of(&first)
    );
    assert!(
        texts(&placed.read_from(&first.end).unwrap()).is_empty(),
        "an idle chat reads nothing new"
    );

    cursor_store(&placed.home, &placed.cwd, "append");
    let appended = placed.read_from(&first.end).unwrap();
    assert_eq!(
        texts(&appended),
        [
            "user_message_chunk: 고마워. 버튼 색만 알려 줘.",
            "agent_message_chunk: 버튼은 #2563eb예요.",
        ]
    );
    let older = placed.read(Some(&appended.start)).unwrap();
    assert_eq!(
        texts(&older),
        texts(&first),
        "the page before the appended turn"
    );

    cursor_store(&placed.home, &placed.cwd, "rewrite");
    for refused in [
        placed.read_from(&first.end),
        placed.read(Some(&appended.start)),
    ] {
        assert_eq!(refused.unwrap_err().reason(), "thread_cursor_stale");
    }
}

fn sample(format: SessionFormat) -> &'static Sample {
    SAMPLES
        .iter()
        .find(|sample| sample.format == format)
        .unwrap()
}

fn placed(format: SessionFormat) -> Placed {
    Placed::new(sample(format))
}

fn append(path: &Path, records: &[Value]) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    for record in records {
        writeln!(file, "{record}").unwrap();
    }
}

fn choice(model: Option<&str>, effort: Option<&str>) -> hide_agent_adapter::LaunchChoice {
    hide_agent_adapter::LaunchChoice {
        model: model.map(str::to_owned),
        effort: effort.map(str::to_owned),
    }
}

/// Operator request 2026-12-01: a session's bar says `기본` for a session
/// Hide started without a model, while the agent wrote down which one it
/// runs. Each shape below is the agent's own, read from its sessions that
/// day: Claude Code's reply names its model and effort, Codex's turn context
/// both, Pi's reply its model and thinking level and a change line each.
#[test]
fn the_newest_page_names_the_model_and_effort_the_agent_last_wrote_down() {
    // The Claude sample's own replies, written by claude-sonnet-5-5 at high.
    let claude = placed(SessionFormat::Claude);
    assert_eq!(
        claude.read(None).unwrap().choice,
        choice(Some("claude-sonnet-5-5"), Some("high"))
    );

    let codex = placed(SessionFormat::Codex);
    assert_eq!(codex.read(None).unwrap().choice, choice(None, None));
    append(
        &codex.path,
        &[
            json!({"timestamp":"2026-12-01T07:00:00.000Z","type":"turn_context","payload":{"turn_id":"t1","cwd":"/work/app","model":"gpt-6.1-sol","effort":"high"}}),
        ],
    );
    let newest = codex.read(None).unwrap();
    assert_eq!(newest.choice, choice(Some("gpt-6.1-sol"), Some("high")));
    // A later turn read forward names what the session runs with now.
    append(
        &codex.path,
        &[
            json!({"timestamp":"2026-12-01T07:05:00.000Z","type":"turn_context","payload":{"turn_id":"t2","cwd":"/work/app","model":"gpt-6.2-sol","effort":"medium"}}),
        ],
    );
    let later = codex.read_from(&newest.end).unwrap();
    assert_eq!(later.choice, choice(Some("gpt-6.2-sol"), Some("medium")));
    // Codex CLI 0.175.0 with no effort set writes a turn context with none:
    // the effort is the model's own, unknown, and no fault of the records.
    append(
        &codex.path,
        &[
            json!({"timestamp":"2026-12-09T08:07:00.000Z","type":"turn_context","payload":{"turn_id":"t3","cwd":"/work/app","model":"gpt-6.2-sol"}}),
        ],
    );
    let unset = codex.read_from(&later.end).unwrap();
    assert_eq!(unset.choice, choice(Some("gpt-6.2-sol"), None));
    assert!(unset.replied.effort.lost);
    assert_eq!(unset.skipped.get("effort_missing"), None);

    // Pi names a model as `provider/model`, the name its `/model` takes.
    let pi = placed(SessionFormat::Pi);
    append(
        &pi.path,
        &[
            json!({"type":"model_change","id":"m1","parentId":null,"timestamp":"2026-12-01T07:00:00.000Z","provider":"anthropic","modelId":"claude-haiku-5-5"}),
            json!({"type":"thinking_level_change","id":"m2","parentId":"m1","timestamp":"2026-12-01T07:00:01.000Z","thinkingLevel":"medium"}),
        ],
    );
    assert_eq!(
        pi.read(None).unwrap().choice,
        choice(Some("anthropic/claude-haiku-5-5"), Some("medium"))
    );
    append(
        &pi.path,
        &[
            json!({"type":"message","id":"m3","parentId":"m2","timestamp":"2026-12-01T07:01:00.000Z","message":{"role":"assistant","content":[{"type":"text","text":"done"}],"provider":"openai","model":"gpt-6.1-sol","thinkingLevel":"high","stopReason":"stop","timestamp":1796109660000u64}}),
        ],
    );
    assert_eq!(
        pi.read(None).unwrap().choice,
        choice(Some("openai/gpt-6.1-sol"), Some("high"))
    );
}

/// Grok keeps what the session runs with now in its session summary, read
/// beside the newest page as if named after its last record: a name the
/// records did not prove stays unproven. (A summary that cannot be read
/// refuses the page, which proves the session by it.)
#[test]
fn grok_names_what_its_session_runs_with_in_its_summary() {
    let grok = placed(SessionFormat::Grok);
    assert_eq!(grok.read(None).unwrap().choice, choice(None, None));
    let summary = grok.path.with_file_name("summary.json");
    let mut written: Value = serde_json::from_slice(&std::fs::read(&summary).unwrap()).unwrap();
    written["current_model_id"] = json!("grok-4.7");
    written["reasoning_effort"] = json!("high");
    std::fs::write(&summary, written.to_string()).unwrap();
    let newest = grok.read(None).unwrap();
    assert_eq!(newest.choice, choice(Some("grok-4.7"), Some("high")));
    assert!(!newest.replied.model.after && !newest.replied.effort.after);

    // The reply sample's prompt named grok-4.7 and the reply ran with it;
    // its summary names the same model, which keeps that proof.
    let reply = Placed::reply(sample(SessionFormat::Grok)).unwrap();
    let page = reply.read(None).unwrap();
    assert_eq!(page.choice, choice(Some("grok-4.7"), Some("high")));
    assert!(page.replied.model.after);
}

/// The model and the effort each agent's one-word reply ran with, as its
/// records say: each sample's `expected.json`, read by eye from its records
/// (`reply/README.md`), never from this reader's output. Proven where a
/// record named it before the reply, unproven where only Grok's summary
/// names it, and absent where the agent's records never name it (agy's
/// effort is part of its model's name).
#[test]
fn every_agents_reply_names_the_model_and_the_effort_it_ran_with() {
    for sample in SAMPLES {
        let Some(folder) = reply_of(sample) else {
            continue;
        };
        let expected: Value =
            serde_json::from_slice(&std::fs::read(folder.join("expected.json")).unwrap()).unwrap();
        let folder = folder.display();
        let page = Placed::reply(sample).unwrap().read(None).unwrap();
        let ran = |name: Option<&String>, replied: bool| match name {
            Some(name) => json!({"name": name, "replied": replied}),
            None => Value::Null,
        };
        assert_eq!(
            json!({
                "model": ran(page.choice.model.as_ref(), page.replied.model.after),
                "effort": ran(page.choice.effort.as_ref(), page.replied.effort.after),
            }),
            expected,
            "{folder}"
        );
    }
}

/// A reply the provider failed writes the model it was sent to and no
/// words (Pi 1.0.4 on 2026-12-09, signed out: `stopReason` `error`, empty
/// content): the name stands, and nothing proves it ran.
#[test]
fn a_failed_reply_names_its_model_and_proves_nothing() {
    let pi = placed(SessionFormat::Pi);
    append(
        &pi.path,
        &[
            json!({"type":"model_change","id":"f1","parentId":null,"timestamp":"2026-12-09T06:40:07.600Z","provider":"anthropic","modelId":"claude-haiku-5-5"}),
            json!({"type":"message","id":"f2","parentId":"f1","timestamp":"2026-12-09T06:40:08.000Z","message":{"role":"user","content":[{"type":"text","text":"OK라고만 답해."}],"timestamp":1796798408000u64}}),
            json!({"type":"message","id":"f3","parentId":"f2","timestamp":"2026-12-09T06:40:09.000Z","message":{"role":"assistant","content":[],"api":"anthropic-messages","provider":"anthropic","model":"claude-haiku-5-5","stopReason":"error","errorMessage":"401","timestamp":1796798409000u64}}),
        ],
    );
    let page = pi.read(None).unwrap();
    assert_eq!(
        page.choice.model.as_deref(),
        Some("anthropic/claude-haiku-5-5")
    );
    assert!(!page.replied.model.after);
}

/// A reader that follows a session forward reads a turn's name on one page
/// and its reply on the next, as Codex writes its turn context before the
/// reply: the reply on the later page proves the earlier page's name.
#[test]
fn a_reply_read_on_the_next_page_proves_the_name_before_it() {
    let reply = Placed::reply(sample(SessionFormat::Codex)).unwrap();
    let whole = std::fs::read_to_string(&reply.path).unwrap();
    let lines: Vec<&str> = whole.lines().collect();
    let context = lines
        .iter()
        .position(|line| line.contains("\"type\":\"turn_context\""))
        .unwrap();
    let user = lines
        .iter()
        .position(|line| line.contains("\"UserMessage\""))
        .unwrap();
    let split = context.max(user) + 1;
    std::fs::write(&reply.path, lines[..split].join("\n") + "\n").unwrap();
    let newest = reply.read(None).unwrap();
    assert_eq!(newest.choice, choice(Some("gpt-6.1-sol"), Some("high")));
    assert!(!newest.replied.model.after);
    append(
        &reply.path,
        &lines[split..]
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect::<Vec<Value>>(),
    );
    let forward = reply.read_from(&newest.end).unwrap();
    assert_eq!(forward.choice, choice(None, None));
    assert!(forward.replied.model.before);

    let mut ran = SessionChoice::default();
    ran.take(Agent::Codex, &PageChoice::of(&newest));
    assert!(ran.get(Field::Model).is_some_and(|model| !model.replied));
    let taken = ran.take(Agent::Codex, &PageChoice::of(&forward));
    assert!(taken.moved);
    assert_eq!(
        ran.get(Field::Model)
            .map(|model| (model.name.as_str(), model.replied)),
        Some(("gpt-6.1-sol", true))
    );
    assert_eq!(taken.unread, []);
}

/// Where an agent's records stop naming the model where the reader looks,
/// the page says so and shows no model rather than a guess or the model an
/// earlier reply named: here a Claude Code reply whose `message.model`
/// moved away.
#[test]
fn a_reply_whose_record_no_longer_names_its_model_is_reported_unread() {
    let reply = Placed::reply(sample(SessionFormat::Claude)).unwrap();
    let moved: Vec<Value> = std::fs::read_to_string(&reply.path)
        .unwrap()
        .lines()
        .map(|line| {
            let mut record: Value = serde_json::from_str(line).unwrap();
            if let Some(message) = record["message"].as_object_mut()
                && let Some(model) = message.remove("model")
            {
                message.insert("model_id".to_owned(), model);
            }
            record
        })
        .collect();
    std::fs::write(&reply.path, "").unwrap();
    append(&reply.path, &moved);
    let page = reply.read(None).unwrap();
    assert_eq!(page.choice.model, None);
    assert_eq!(page.skipped.get("model_missing"), Some(&1));
    let mut ran = SessionChoice::default();
    let taken = ran.take(Agent::Claude, &PageChoice::of(&page));
    assert_eq!(taken.unread, [(Field::Model, Unread::NameMissing)]);
    assert!(ran.get(Field::Model).is_none());
    assert!(ran.get(Field::Effort).is_some_and(|effort| effort.replied));
}

#[test]
fn an_older_page_names_no_model() {
    let placed = placed(SessionFormat::Claude);
    let sample = std::fs::read_to_string(&placed.path).unwrap();
    let copies = (THREAD_PAGE_BYTES as usize / sample.len()) + 2;
    std::fs::write(&placed.path, sample.repeat(copies)).unwrap();
    let newest = placed.read(None).unwrap();
    assert_eq!(
        newest.choice,
        choice(Some("claude-sonnet-5-5"), Some("high"))
    );
    let older = placed.read(newest.before.as_ref()).unwrap();
    assert_eq!(older.choice, choice(None, None));
    assert!(older.replied.is_none());
}
