//! Native session activity without conversation projection.
//!
//! The helper and local watcher use the same root confinement and provider
//! ownership proof as labels. Only the session's modification time, its
//! reach and its write mark cross the boundary; paths, native IDs and
//! conversation records never do.

use crate::account::Accounts;
use crate::label_owner::ConfirmedLabelSession;
use hide_agent_adapter::AccountKey;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::source::FileIdentity;
use crate::{Agent, ReadRefusal, label_transcript};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionActivityRequest {
    pub agent: Agent,
    pub reference_kind: String,
    pub reference_value: String,
    #[serde(default)]
    pub cwd: Option<String>,
    /// Action-only proof that the exact native ID has one safe CLI route.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exact_route: bool,
    /// An effect's admitted native owner, including when its reference is a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_id: Option<String>,
    /// The account the agent runs, or will run, in, which the session is
    /// read in; the node refuses one it did not register.
    #[serde(default, skip_serializing_if = "AccountKey::is_default")]
    pub account: AccountKey,
}

/// What a look at a session answers, for two questions. "Did the session
/// change, so it is read again" is the whole answer moving: a reader that
/// keeps a page compares answers (`session_thread`). "Did the agent write to
/// its conversation" is [`SessionActivity::wrote_since`], and only that.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionActivity {
    /// When the session last changed: the file's modified time.
    pub modified_at_unix_ms: u64,
    /// How far the session reaches, in its maker's unit: a session file's
    /// length, the size of Cursor's store, the id after the newest message of
    /// Hermes's and one for each change it made to a message before.
    pub bytes: u64,
    /// A mark that moves on each write to the conversation and on nothing
    /// else, compared only for equality. It is made from the conversation's
    /// own content and never from a file's time, which a touch or a rewrite
    /// in place moves: an append-only session file's length, which is where
    /// its last record ends; Cursor's newest root (`latestRootBlobId`), a
    /// new one on every write to its graph. An older node leaves it out, and
    /// [`SessionActivity::mark`] reads `bytes` in its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_mark: Option<u64>,
}

impl SessionActivity {
    /// Whether the agent wrote to its conversation since an earlier look at
    /// the same session answered `mark` ([`SessionActivity::mark`]). A time
    /// that moves with the mark where it was is a touch or a rewrite in
    /// place, which adds no record (Claude Code moves a resting session's
    /// time with nothing new at its end), so it is not activity. No file
    /// time is compared, so a device whose clock is behind this machine's
    /// hides no write.
    pub fn wrote_since(&self, mark: u64) -> bool {
        self.mark() != mark
    }

    /// The write mark, or for an older node's answer, which has none, the
    /// session's reach: a session file's length, the same mark.
    pub fn mark(&self) -> u64 {
        self.write_mark.unwrap_or(self.bytes)
    }
}

/// The session's activity, or why it cannot be read: a read that met the
/// agent writing its records ([`ReadRefusal::InMotion`]) says nothing about
/// the session or its route, and a read a moment later can answer.
///
/// A plain look (no route or owner proof asked, not Cursor) remembers where
/// it found the session (`FOUND`): a later look whose file kept its identity,
/// size and time answers from there without locating or proving it again,
/// and one whose file moved proves that file alone before it locates anew.
/// An open session thread looks once a second, and locating can read the
/// header of every session in a checkout's folder.
pub fn read(
    accounts: &Accounts,
    request: &SessionActivityRequest,
) -> Result<SessionActivity, ReadRefusal> {
    let reading = &accounts.reading(request.agent, &request.account)?;
    let plain =
        request.agent != Agent::Cursor && !request.exact_route && request.expected_id.is_none();
    if !plain {
        return read_found(reading, request, None).map(|(activity, _)| activity);
    }
    let key = (accounts.home().to_path_buf(), request.clone());
    let remembered = found(&key);
    if let Some(activity) = remembered.as_ref().and_then(Found::unmoved) {
        return Ok(activity);
    }
    let answer = read_found(reading, request, remembered.map(|found| found.path));
    remember(key, answer.as_ref().ok().map(|(_, found)| found.clone()));
    answer.map(|(activity, _)| activity)
}

/// Where plain looks found their sessions, the one used last at the end; past
/// `FOUND_CAP` the one used longest ago is dropped (engineering rule 15).
/// Paths stay on this machine: only a look's answer crosses the boundary.
static FOUND: Mutex<Held> = Mutex::new(Vec::new());
const FOUND_CAP: usize = 64;

type Held = Vec<((PathBuf, SessionActivityRequest), Found)>;

#[derive(Clone)]
struct Found {
    path: PathBuf,
    incarnation: String,
    bytes: u64,
    modified_at_unix_ms: u64,
}

impl Found {
    /// The activity, when the file is the one proven and has not moved since.
    fn unmoved(&self) -> Option<SessionActivity> {
        let file = crate::source::open(&self.path).ok()?;
        let metadata = file.metadata().ok()?;
        let incarnation = FileIdentity::of(&file).ok()?.incarnation();
        let modified_at_unix_ms = modified_ms(&metadata).ok()?;
        (metadata.is_file()
            && incarnation == self.incarnation
            && metadata.len() == self.bytes
            && modified_at_unix_ms == self.modified_at_unix_ms)
            .then_some(SessionActivity {
                modified_at_unix_ms,
                bytes: self.bytes,
                write_mark: Some(self.bytes),
            })
    }
}

fn found(key: &(PathBuf, SessionActivityRequest)) -> Option<Found> {
    touch(
        &mut FOUND.lock().unwrap_or_else(PoisonError::into_inner),
        key,
    )
}

/// Keeps `found` for `key`, or forgets it after a look that failed.
fn remember(key: (PathBuf, SessionActivityRequest), found: Option<Found>) {
    keep(
        &mut FOUND.lock().unwrap_or_else(PoisonError::into_inner),
        key,
        found,
    );
}

/// `key`'s entry, moved to the end as the one used last.
fn touch(held: &mut Held, key: &(PathBuf, SessionActivityRequest)) -> Option<Found> {
    let at = held.iter().position(|(held, _)| held == key)?;
    let entry = held.remove(at);
    let found = entry.1.clone();
    held.push(entry);
    Some(found)
}

fn keep(held: &mut Held, key: (PathBuf, SessionActivityRequest), found: Option<Found>) {
    held.retain(|(held, _)| *held != key);
    if let Some(found) = found {
        if held.len() >= FOUND_CAP {
            held.remove(0);
        }
        held.push((key, found));
    }
}

/// The session the request names, proven: at `remembered` when that file
/// still proves to be its owner's, otherwise located anew.
fn located(
    accounts: &Accounts,
    request: &SessionActivityRequest,
    remembered: Option<PathBuf>,
) -> Result<(PathBuf, ConfirmedLabelSession), ReadRefusal> {
    let reported_id = (request.reference_kind == "id").then_some(request.reference_value.as_str());
    if let Some(path) = remembered
        && let Ok(confirmed) = crate::confirm_session_file(
            accounts,
            request.agent,
            &path,
            reported_id,
            request.cwd.as_deref(),
        )
    {
        return Ok((path, confirmed));
    }
    label_transcript::locate_confirmed(
        accounts,
        request.agent,
        &request.reference_kind,
        &request.reference_value,
        request.cwd.as_deref(),
    )
}

fn modified_ms(metadata: &std::fs::Metadata) -> Result<u64, String> {
    metadata
        .modified()
        .map_err(|_| "session_activity_mtime_unavailable".to_owned())?
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|_| "session_activity_mtime_invalid".to_owned())?
        .as_millis()
        .try_into()
        .map_err(|_| "session_activity_mtime_invalid".to_owned())
}

fn read_found(
    accounts: &Accounts,
    request: &SessionActivityRequest,
    remembered: Option<PathBuf>,
) -> Result<(SessionActivity, Found), ReadRefusal> {
    let (path, before) = located(accounts, request, remembered)?;
    if request
        .expected_id
        .as_deref()
        .is_some_and(|id| before.native_session_id.as_deref() != Some(id))
    {
        return Err("session_route_owner_changed".into());
    }
    if request.exact_route {
        if !request.agent.requires_native_file_proof() {
            return Err("session_route_unsupported".into());
        }
        let native_id = before
            .native_session_id
            .as_deref()
            .ok_or("session_route_unconfirmed")?;
        let cwd = request.cwd.as_deref().ok_or("session_route_unconfirmed")?;
        crate::native_file::confirm_route(
            accounts,
            request.agent,
            &path,
            native_id,
            Path::new(cwd),
        )
        .map_err(|error| ReadRefusal::of(&error))?;
    }
    if request.agent == Agent::Hermes {
        // The proof and the look are each one read of the session's own row,
        // so nothing between them can put another session in its place.
        let activity = crate::hermes::activity(&path)?;
        let found = Found {
            path,
            incarnation: before.incarnation,
            bytes: activity.bytes,
            modified_at_unix_ms: activity.modified_at_unix_ms,
        };
        return Ok((activity, found));
    }
    if request.agent == Agent::Cursor {
        let native_id = before
            .native_session_id
            .as_deref()
            .ok_or("session_route_unconfirmed")?;
        let cwd = request.cwd.as_deref().ok_or("session_route_unconfirmed")?;
        let activity = crate::cursor::activity(accounts.home(), &path, native_id, cwd)
            .map_err(|error| error.to_string())?;
        let after =
            crate::confirm_session_file(accounts, request.agent, &path, Some(native_id), Some(cwd))
                .map_err(|error| ReadRefusal::of(&error))?;
        if before.owner != after.owner || before.incarnation != after.incarnation {
            return Err("session_activity_read_changed".into());
        }
        let found = Found {
            path,
            incarnation: after.incarnation,
            bytes: activity.bytes,
            modified_at_unix_ms: activity.modified_at_unix_ms,
        };
        return Ok((activity, found));
    }
    let file = crate::source::open(&path).map_err(|_| "session_activity_open_failed".to_owned())?;
    let metadata = file
        .metadata()
        .map_err(|_| "session_activity_stat_failed".to_owned())?;
    let identity =
        FileIdentity::of(&file).map_err(|_| "session_activity_identity_unavailable".to_owned())?;
    let sampled_incarnation = identity.incarnation();
    let modified_at_unix_ms = modified_ms(&metadata)?;
    let reported_id = request
        .expected_id
        .as_deref()
        .or_else(|| (request.reference_kind == "id").then_some(request.reference_value.as_str()));
    let after = crate::confirm_session_file(
        accounts,
        request.agent,
        &path,
        reported_id,
        request.cwd.as_deref(),
    )
    .map_err(|error| ReadRefusal::of(&error))?;
    if !metadata.is_file()
        || before.owner != after.owner
        || before.incarnation != sampled_incarnation
        || after.incarnation != sampled_incarnation
        || metadata.len() < before.bytes
        || after.bytes < metadata.len()
    {
        return Err("session_activity_read_changed".into());
    }
    let activity = SessionActivity {
        modified_at_unix_ms,
        bytes: metadata.len(),
        write_mark: Some(metadata.len()),
    };
    let found = Found {
        path,
        incarnation: sampled_incarnation,
        bytes: activity.bytes,
        modified_at_unix_ms,
    };
    Ok((activity, found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn transcript(home: &Path, agent: Agent) -> std::path::PathBuf {
        let root = match agent {
            Agent::Claude => home.join(".claude/projects/project"),
            Agent::Codex => home.join(".codex/sessions/2026/01/01"),
            Agent::Grok
            | Agent::Pi
            | Agent::Omp
            | Agent::Cursor
            | Agent::Antigravity
            | Agent::Hermes => {
                unreachable!("legacy metadata fixtures")
            }
        };
        fs::create_dir_all(&root).unwrap();
        let path = root.join("native-a.jsonl");
        let header = match agent {
            Agent::Claude => serde_json::json!({"type":"user","sessionId":"native-a"}),
            Agent::Codex => serde_json::json!({"type":"session_meta","payload":{"id":"native-a"}}),
            Agent::Grok
            | Agent::Pi
            | Agent::Omp
            | Agent::Cursor
            | Agent::Antigravity
            | Agent::Hermes => {
                unreachable!("legacy metadata fixtures")
            }
        };
        // Conversation records are deliberately invalid: activity must not
        // parse or project them after establishing the native owner.
        fs::write(
            &path,
            format!("{header}\nprivate conversation is not JSON\n"),
        )
        .unwrap();
        path
    }

    fn request(path: &Path, agent: Agent) -> SessionActivityRequest {
        SessionActivityRequest {
            account: Default::default(),
            agent,
            reference_kind: "path".to_owned(),
            reference_value: path.to_string_lossy().into_owned(),
            cwd: None,
            exact_route: false,
            expected_id: None,
        }
    }

    #[test]
    fn both_providers_return_only_time_reach_and_mark_without_parsing_conversation() {
        for agent in [Agent::Claude, Agent::Codex] {
            let home = tempfile::tempdir().unwrap();
            let path = transcript(home.path(), agent);
            let result = read(&crate::Accounts::new(home.path()), &request(&path, agent)).unwrap();
            assert_eq!(result.bytes, fs::metadata(&path).unwrap().len());
            assert!(result.modified_at_unix_ms > 0);
            let value = serde_json::to_value(result).unwrap();
            assert_eq!(value.as_object().unwrap().len(), 3);
            assert!(value.get("modified_at_unix_ms").is_some());
            assert!(value.get("bytes").is_some());
            assert_eq!(value["write_mark"], value["bytes"]);
            assert!(!value.to_string().contains("native-a"));
            assert!(!value.to_string().contains("private conversation"));
        }
    }

    #[test]
    fn missing_unsupported_and_outside_references_return_path_free_errors() {
        let home = tempfile::tempdir().unwrap();
        let path = transcript(home.path(), Agent::Codex);
        let mut input = request(&path, Agent::Codex);
        input.reference_kind = "opaque".to_owned();
        assert_eq!(
            read(&crate::Accounts::new(home.path()), &input).unwrap_err(),
            ReadRefusal::Refused("session_kind_unsupported".into())
        );
        input.reference_kind = "path".to_owned();
        input.reference_value.clear();
        assert_eq!(
            read(&crate::Accounts::new(home.path()), &input).unwrap_err(),
            ReadRefusal::Refused("label_session_reference_missing".into())
        );
        let outside = home.path().join("outside.jsonl");
        fs::copy(&path, &outside).unwrap();
        assert_eq!(
            read(
                &crate::Accounts::new(home.path()),
                &request(&outside, Agent::Codex)
            )
            .unwrap_err(),
            ReadRefusal::Refused("label_session_outside_roots".into())
        );
        fs::remove_file(&path).unwrap();
        let error = read(
            &crate::Accounts::new(home.path()),
            &request(&path, Agent::Codex),
        )
        .unwrap_err();
        assert!(
            !error
                .reason()
                .contains(&home.path().to_string_lossy().to_string())
        );
        assert!(!error.reason().contains("native-a"));
    }

    #[test]
    fn id_lookup_counts_skipped_entries_across_directories_and_refuses_capacity() {
        let home = tempfile::tempdir().unwrap();
        // Neither directory exceeds the established catalog entry limit on
        // its own. Ignored non-JSONL files must count across the whole lookup.
        for day in ["01", "02"] {
            let directory = home.path().join(format!(".codex/sessions/2026/01/{day}"));
            fs::create_dir_all(&directory).unwrap();
            for entry in 0..=crate::SESSION_DISCOVERY_LIMIT / 2 {
                fs::write(directory.join(format!("skipped-{entry}.txt")), b"").unwrap();
            }
        }
        let input = SessionActivityRequest {
            account: Default::default(),
            agent: Agent::Codex,
            reference_kind: "id".into(),
            reference_value: "missing-native".into(),
            cwd: None,
            exact_route: false,
            expected_id: None,
        };
        assert_eq!(
            read(&crate::Accounts::new(home.path()), &input).unwrap_err(),
            ReadRefusal::Refused(format!(
                "session_capacity:discovery_entries:{}",
                crate::SESSION_DISCOVERY_LIMIT
            ))
        );
        assert!(
            home.path()
                .join(".codex/sessions/2026/01/01/skipped-0.txt")
                .exists()
        );
    }

    #[test]
    fn below_capacity_id_lookup_preserves_reported_native_owner_and_fresh_activity() {
        for agent in [Agent::Claude, Agent::Codex] {
            let home = tempfile::tempdir().unwrap();
            let path = transcript(home.path(), agent);
            fs::write(path.parent().unwrap().join("ignored.txt"), b"ignored").unwrap();
            let input = SessionActivityRequest {
                account: Default::default(),
                agent,
                reference_kind: "id".into(),
                reference_value: "native-a".into(),
                cwd: None,
                exact_route: false,
                expected_id: None,
            };
            let before = read(&crate::Accounts::new(home.path()), &input).unwrap();
            use std::io::Write;
            fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap()
                .write_all(b"new private bytes\n")
                .unwrap();
            let after = read(&crate::Accounts::new(home.path()), &input).unwrap();
            assert!(after.bytes > before.bytes);
            assert!(after.modified_at_unix_ms >= before.modified_at_unix_ms);
            assert_eq!(after.bytes, fs::metadata(&path).unwrap().len());
            assert!(!serde_json::to_string(&after).unwrap().contains("private"));
        }
    }

    #[test]
    fn a_look_answers_from_where_it_found_the_session_until_that_file_no_longer_proves() {
        use std::io::Write;
        let home = tempfile::tempdir().unwrap();
        let path = transcript(home.path(), Agent::Codex);
        let accounts = crate::Accounts::new(home.path());
        let input = SessionActivityRequest {
            account: Default::default(),
            agent: Agent::Codex,
            reference_kind: "id".into(),
            reference_value: "native-a".into(),
            cwd: None,
            exact_route: false,
            expected_id: None,
        };
        let first = read(&accounts, &input).unwrap();
        // From here a fresh locate of the id is refused at the discovery capacity.
        for day in ["02", "03"] {
            let directory = home.path().join(format!(".codex/sessions/2026/01/{day}"));
            fs::create_dir_all(&directory).unwrap();
            for entry in 0..=crate::SESSION_DISCOVERY_LIMIT / 2 {
                fs::write(directory.join(format!("skipped-{entry}.txt")), b"").unwrap();
            }
        }
        assert_eq!(
            read(&accounts, &input).unwrap(),
            first,
            "an unmoved file answers from where it was found"
        );
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"new private bytes\n")
            .unwrap();
        let moved = read(&accounts, &input).unwrap();
        assert_eq!(
            moved.bytes,
            fs::metadata(&path).unwrap().len(),
            "a moved file is proven where it was found"
        );
        // The file left its place: the session is located anew.
        fs::rename(&path, path.with_file_name("native-b.jsonl")).unwrap();
        assert_eq!(
            read(&accounts, &input).unwrap_err(),
            ReadRefusal::Refused(format!(
                "session_capacity:discovery_entries:{}",
                crate::SESSION_DISCOVERY_LIMIT
            ))
        );
    }

    #[test]
    fn the_found_sessions_drop_the_one_used_longest_ago_at_the_cap() {
        let key = |n: usize| {
            (
                PathBuf::from("/home"),
                SessionActivityRequest {
                    account: Default::default(),
                    agent: Agent::Claude,
                    reference_kind: "id".into(),
                    reference_value: format!("session-{n}"),
                    cwd: None,
                    exact_route: false,
                    expected_id: None,
                },
            )
        };
        let at = |n: usize| Found {
            path: PathBuf::from(format!("/sessions/{n}.jsonl")),
            incarnation: String::new(),
            bytes: 0,
            modified_at_unix_ms: 0,
        };
        let mut held = Held::new();
        for n in 0..FOUND_CAP {
            keep(&mut held, key(n), Some(at(n)));
        }
        // The first session found is looked at again before the cap is passed.
        assert!(touch(&mut held, &key(0)).is_some());
        keep(&mut held, key(FOUND_CAP), Some(at(FOUND_CAP)));
        assert_eq!(held.len(), FOUND_CAP);
        assert_eq!(
            touch(&mut held, &key(0)).map(|found| found.path),
            Some(at(0).path),
            "found first, used a moment ago"
        );
        assert!(touch(&mut held, &key(1)).is_none(), "used longest ago");
        keep(&mut held, key(2), None);
        assert!(
            touch(&mut held, &key(2)).is_none(),
            "forgotten after a failed look"
        );
        assert_eq!(held.len(), FOUND_CAP - 1);
    }

    #[test]
    fn a_reference_without_native_owner_is_not_activity() {
        let home = tempfile::tempdir().unwrap();
        let path = transcript(home.path(), Agent::Codex);
        fs::write(&path, "{\"type\":\"event_msg\",\"payload\":{}}\n").unwrap();
        assert_eq!(
            read(
                &crate::Accounts::new(home.path()),
                &request(&path, Agent::Codex)
            )
            .unwrap_err(),
            ReadRefusal::Refused("label_session_metadata_unconfirmed".into())
        );
    }
}
