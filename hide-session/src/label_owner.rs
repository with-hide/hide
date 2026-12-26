//! Proven transcript ownership for labels. Other session discovery callers
//! retain their existing cwd fallback policy.

use crate::account::Accounts;
use crate::source::FileIdentity;
use crate::source::facts::{self, Wanted};
use crate::{Agent, SESSION_INCREMENT_READ_LIMIT_BYTES};
use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

/// A compact, path-free token that consumers can compare with the engine's current
/// native reference. Unsupported or unreported references prove nothing.
pub fn label_reference_token(provider: &str, kind: &str, value: &str) -> Option<String> {
    reference_token(Agent::from_kind(provider)?, kind, value)
}

pub(crate) fn reference_token(agent: Agent, kind: &str, value: &str) -> Option<String> {
    let provider = agent.as_str();
    if !matches!(kind, "id" | "path")
        || value.trim().is_empty()
        || value.chars().any(char::is_control)
    {
        return None;
    }
    let mut digest = Sha256::new();
    for part in [provider, kind, value] {
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part.as_bytes());
    }
    Some(format!("v1:{:x}", digest.finalize()))
}

/// The durable owner uses the provider's native id, established by transcript
/// metadata. Thus an id and a path can name the same owner without trusting cwd.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmedLabelSession {
    pub owner: String,
    /// Native metadata, never the reported path. Older helpers omit it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_native_id"
    )]
    pub native_session_id: Option<String>,
    /// The session file the read was made of: Pi's resolved source, retained
    /// as an expectation for later effect proofs, and the file its machine's
    /// node watches for a stopped turn's record. It stays on the
    /// authenticated reader boundary, never in UI snapshots.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_source_path"
    )]
    pub source_path: Option<String>,
    pub incarnation: String,
    pub bytes: u64,
}

/// A session file's path as the machine it is on spells it. The core that
/// reads it may run on another system and only hands it back to that machine,
/// so it is judged by its spelling, in either system's, and never by the
/// reader's own rules.
fn valid_source_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && hide_platform::path::is_wire_absolute(&path.replace('\\', "/"))
        && !path.chars().any(char::is_control)
}

fn deserialize_source_path<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    let path = Option::<String>::deserialize(deserializer)?;
    if path.as_deref().is_some_and(|path| !valid_source_path(path)) {
        return Err(serde::de::Error::custom("label_session_path_invalid"));
    }
    Ok(path)
}

fn deserialize_native_id<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    let id = Option::<String>::deserialize(deserializer)?;
    if id.as_deref().is_some_and(|id| !valid_native_id(id)) {
        return Err(serde::de::Error::custom("label_session_id_invalid"));
    }
    Ok(id)
}

/// Bounded native ID syntax, safe as a separate CLI value rather than a flag.
/// This validates spelling, never ownership.
pub fn valid_native_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id.len() <= crate::turns::NATIVE_ID_LIMIT_BYTES
        && id != "."
        && id != ".."
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// A session id a resume no reader proves (Claude Code's, Codex's) passes
/// to the agent's command line: a letter or digit first, then letters,
/// digits, `-` and `_`, 128 bytes at most.
pub fn valid_plain_id(id: &str) -> bool {
    id.bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// Read at most one incremental-read budget of metadata from a regular file.
/// A native id must agree with the file; a path must contain a provider id.
/// Errors contain stable reason codes, never a transcript or personal path.
pub fn confirm_label_session(
    agent: Agent,
    path: &Path,
    reported_id: Option<&str>,
) -> Result<ConfirmedLabelSession> {
    confirm_metadata(agent, path, reported_id, None, None, None)
}

/// Shared file proof for consumers, including idle/paged reads. Pi, omp and
/// Grok additionally require their exact checkout and refuse every linked
/// entry under home.
pub fn confirm_session_file(
    accounts: &Accounts,
    agent: Agent,
    path: &Path,
    reported_id: Option<&str>,
    cwd: Option<&str>,
) -> Result<ConfirmedLabelSession> {
    crate::inside_session_root(accounts, &[agent], path)
        .map_err(|refusal| anyhow!(refusal.reason()))?;
    confirm_metadata(agent, path, reported_id, cwd, Some(accounts), None)
}

/// [`confirm_session_file`] for a Pi or omp file whose header was read
/// before and whose bytes have not changed since: `header` is what it named,
/// so every other part of the proof is made on the file as it is now and no
/// byte of it is read.
pub(crate) fn confirm_read_header(
    accounts: &Accounts,
    agent: Agent,
    path: &Path,
    header: facts::Header,
) -> Result<ConfirmedLabelSession> {
    crate::inside_session_root(accounts, &[agent], path)
        .map_err(|refusal| anyhow!(refusal.reason()))?;
    let cwd = header.cwd.clone();
    confirm_metadata(
        agent,
        path,
        None,
        cwd.to_str(),
        Some(accounts),
        Some(header),
    )
}

/// `read_header` stands in for the header of a Pi or omp file that was read
/// before ([`confirm_read_header`]).
fn confirm_metadata(
    agent: Agent,
    path: &Path,
    reported_id: Option<&str>,
    cwd: Option<&str>,
    accounts: Option<&Accounts>,
    read_header: Option<facts::Header>,
) -> Result<ConfirmedLabelSession> {
    if agent == Agent::Cursor {
        return crate::cursor::proof(
            accounts
                .ok_or_else(|| anyhow!("label_session_outside_roots"))?
                .home(),
            path,
            reported_id,
            cwd.ok_or_else(|| anyhow!("label_session_cwd_unconfirmed"))?,
        )
        .map_err(|error| anyhow!(error.to_string()));
    }
    if !std::fs::metadata(path)
        .map_err(|_| anyhow!("label_session_file_unavailable"))?
        .is_file()
    {
        return Err(anyhow!("label_session_not_regular"));
    }
    let file = crate::source::open(path).map_err(|_| anyhow!("label_session_file_unavailable"))?;
    let metadata = file
        .metadata()
        .map_err(|_| anyhow!("label_session_stat_failed"))?;
    if !metadata.is_file() {
        return Err(anyhow!("label_session_not_regular"));
    }
    if agent.requires_native_file_proof()
        && hide_platform::fs::identity::link_count(&file)
            .map_err(|_| anyhow!("label_session_stat_failed"))?
            != 1
    {
        return Err(anyhow!("label_session_linked"));
    }
    let physical =
        FileIdentity::of(&file).map_err(|_| anyhow!("label_session_identity_unavailable"))?;
    let native_id = if agent.requires_native_file_proof() {
        let mut remaining = SESSION_INCREMENT_READ_LIMIT_BYTES;
        let header = if let Some(header) = read_header {
            header
        } else if matches!(agent, Agent::Grok | Agent::Antigravity) {
            facts::header(agent, path)?
        } else {
            facts::native_header(agent, &file, &mut remaining)?
        };
        let expected = cwd.ok_or_else(|| anyhow!("label_session_cwd_unconfirmed"))?;
        let expected = hide_platform::fs::identity::canonical(Path::new(expected))
            .map_err(|_| anyhow!("label_session_cwd_unconfirmed"))?;
        let native = hide_platform::fs::identity::canonical(&header.cwd)
            .map_err(|_| anyhow!("label_session_cwd_unconfirmed"))?;
        if native != expected {
            return Err(anyhow!("label_session_cwd_mismatch"));
        }
        let accounts = accounts.ok_or_else(|| anyhow!("label_session_outside_roots"))?;
        // agy finds a conversation by its id alone, in no folder of its cwd.
        let native_directory = if agent == Agent::Antigravity {
            crate::antigravity::directory(accounts.home(), &header.id)
        } else {
            // The folder the agent itself names for the checkout, in the
            // account the file lies in.
            let root = crate::native_file::root_holding(accounts, agent, path)
                .ok_or_else(|| anyhow!("label_session_outside_roots"))?;
            crate::native_file::directory_in(&root, accounts.home(), agent, &native)?
        };
        let actual_directory = crate::native_file::directory_of(agent, path)
            .and_then(|parent| hide_platform::fs::identity::canonical(parent).ok());
        if actual_directory.is_none()
            || hide_platform::fs::identity::canonical(&native_directory).ok() != actual_directory
        {
            return Err(anyhow!("label_session_default_directory_required"));
        }
        Some(header.id)
    } else {
        match agent {
            Agent::Codex => facts::codex_meta_of(&file)
                .map_err(|error| match error {
                    // Said as a lookup of a Pi or omp header over the cap says it.
                    crate::SessionError::Capacity { .. } => anyhow!(error.to_string()),
                    _ => anyhow!("label_session_metadata_read_failed"),
                })?
                .and_then(|meta| meta["payload"]["id"].as_str().map(str::to_owned)),
            Agent::Claude => {
                let head = facts::claude(&file, Wanted::Id)
                    .map_err(|_| anyhow!("label_session_metadata_read_failed"))?;
                // A session that has not written its conversation yet, which
                // reading again answers, as a file not there yet is; a
                // message whose owner is not found stays unconfirmed.
                if head.no_message {
                    return Err(anyhow!("session_file_missing"));
                }
                head.id
            }
            _ => None,
        }
    };
    let id = native_id.ok_or_else(|| anyhow!("label_session_metadata_unconfirmed"))?;
    if !valid_native_id(&id) {
        return Err(anyhow!("label_session_id_invalid"));
    }
    if agent.requires_native_file_proof() && id.ends_with(".jsonl") {
        return Err(anyhow!("label_session_id_unresumable"));
    }
    if reported_id.is_some_and(|reported| reported != id) {
        return Err(anyhow!("label_session_id_mismatch"));
    }
    let owner =
        reference_token(agent, "id", &id).ok_or_else(|| anyhow!("label_session_id_invalid"))?;
    Ok(ConfirmedLabelSession {
        owner,
        native_session_id: Some(id),
        source_path: match path.to_str().filter(|path| valid_source_path(path)) {
            Some(path) => Some(path.to_owned()),
            None if agent.requires_native_file_proof() => {
                return Err(anyhow!("label_session_path_invalid"));
            }
            None => None,
        },
        incarnation: physical.incarnation(),
        bytes: metadata.len(),
    })
}

/// Run a bounded archive/search read between the same native proofs. These
/// consumers supply the native ID and checkout of the queued catalog row.
/// A replacement cannot grant itself the requested owner's authority.
/// No proof is persisted.
pub fn read_session_file<T>(
    accounts: &Accounts,
    agent: Agent,
    path: &Path,
    expected: Option<&SessionReadScope>,
    read: impl FnOnce() -> std::result::Result<T, String>,
) -> std::result::Result<T, String> {
    if !agent.requires_native_file_proof() {
        return read();
    }
    let expected = expected.ok_or_else(|| "label_session_scope_required".to_owned())?;
    crate::inside_session_root(accounts, &[agent], path)
        .map_err(|refusal| refusal.reason().to_owned())?;
    let before = confirm_session_file(
        accounts,
        agent,
        path,
        Some(&expected.id),
        Some(&expected.cwd),
    )
    .map_err(|e| e.to_string())?;
    let stamp = crate::stamp::stamp_at(path);
    let result = read()?;
    let after = confirm_session_file(
        accounts,
        agent,
        path,
        Some(&expected.id),
        Some(&expected.cwd),
    )
    .map_err(|e| e.to_string())?;
    if !same_read(path, &before, &after, stamp.as_deref()) {
        return Err("label_session_read_changed".to_owned());
    }
    Ok(result)
}

pub(crate) fn same_read(
    path: &Path,
    before: &ConfirmedLabelSession,
    after: &ConfirmedLabelSession,
    stamp: Option<&str>,
) -> bool {
    after.owner == before.owner
        && after.incarnation == before.incarnation
        && after.bytes >= before.bytes
        && (after.bytes != before.bytes
            || stamp.is_some_and(|stamp| crate::stamp::stamp_at(path).as_deref() == Some(stamp)))
}

/// Expected catalog ownership carried across queued file reads. A pathname
/// alone must not let its replacement adopt a previously discovered identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionReadScope {
    pub id: String,
    pub cwd: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SESSION_LINE_LIMIT_BYTES, SESSION_READ_LIMIT_BYTES};
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn only_provider_metadata_proves_id_and_path_equivalence() {
        for agent in [Agent::Codex, Agent::Claude] {
            let root = tempdir().unwrap();
            let path = root.path().join("session.jsonl");
            let metadata = match agent {
                Agent::Codex => {
                    serde_json::json!({"type":"session_meta","payload":{"id":"native-a"}})
                }
                Agent::Claude => {
                    serde_json::json!({"type":"user","sessionId":"native-a","message":{"role":"user","content":"content must not identify the owner"}})
                }
                Agent::Grok | Agent::Pi | Agent::Omp | Agent::Cursor | Agent::Antigravity => {
                    unreachable!("legacy metadata fixtures")
                }
            };
            fs::write(&path, format!("{metadata}\n")).unwrap();
            let id = confirm_label_session(agent, &path, Some("native-a")).unwrap();
            let by_path = confirm_label_session(agent, &path, None).unwrap();
            assert_eq!(id.owner, by_path.owner);
            assert_eq!(by_path.native_session_id.as_deref(), Some("native-a"));
            assert_eq!(id.owner.len(), 67);
            assert!(!id.owner.contains("native-a"));
            assert_eq!(
                confirm_label_session(agent, &path, Some("native-b"))
                    .unwrap_err()
                    .to_string(),
                "label_session_id_mismatch"
            );
            fs::write(
                &path,
                "{\"type\":\"ai-title\",\"sessionId\":\"native-a\",\"title\":\"old label\"}\n",
            )
            .unwrap();
            assert!(confirm_label_session(agent, &path, None).is_err());
        }
        assert_ne!(
            label_reference_token("codex", "id", "same"),
            label_reference_token("claude", "id", "same")
        );
        for (provider, kind, value) in [
            ("other", "id", "a"),
            ("codex", "opaque", "a"),
            ("codex", "id", ""),
            ("codex", "path", "bad\npath"),
        ] {
            assert!(label_reference_token(provider, kind, value).is_none());
        }
    }

    /// The session file is named by the machine it is on and read by a core
    /// on any other: 1.3.0 judged it by the reader's own system, so a Windows
    /// core refused the whole answer of a Mac's session, title and all, and a
    /// Mac core a Windows device's.
    #[test]
    fn a_session_file_path_of_any_system_is_read_on_every_system() {
        let confirmed = |path: &str| {
            serde_json::from_value::<ConfirmedLabelSession>(serde_json::json!({
                "owner": "v1:a", "native_session_id": "native-a", "source_path": path,
                "incarnation": "1:2", "bytes": 3,
            }))
        };
        for path in [
            "/Users/me/.claude/projects/-repo/native-a.jsonl",
            r"C:\Users\me\.claude\projects\C--repo\native-a.jsonl",
            "C:/Users/me/.claude/projects/C--repo/native-a.jsonl",
            r"\\server\share\native-a.jsonl",
        ] {
            let read = confirmed(path).unwrap_or_else(|error| panic!("{path}: {error}"));
            assert_eq!(read.source_path.as_deref(), Some(path));
        }
        for path in [
            "",
            "native-a.jsonl",
            r"C:native-a.jsonl",
            "/repo/native\na.jsonl",
        ] {
            let error = confirmed(path).expect_err(path).to_string();
            assert!(
                error.contains("label_session_path_invalid"),
                "{path}: {error}"
            );
        }
    }

    /// Mission-109's walk: a Claude Code session opened beside Desk before
    /// its first message read `읽기가 거절됐어요`. Claude Code writes the
    /// file as it starts, with no person's or assistant's record yet.
    #[test]
    fn a_claude_file_with_no_message_yet_is_a_session_not_written_yet() {
        let root = tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        let id = "0b9a7a52-2f4e-4c1e-9f7a-3c1d2b4e5f60";
        let start = format!(
            "{{\"type\":\"mode\",\"mode\":\"normal\",\"sessionId\":\"{id}\"}}\n\
             {{\"type\":\"session-owner\",\"sessionId\":\"{id}\"}}\n\
             {{\"type\":\"system\",\"subtype\":\"informational\",\"sessionId\":\"{id}\",\"cwd\":\"/repo\"}}\n"
        );
        fs::write(&path, &start).unwrap();
        assert_eq!(
            confirm_label_session(Agent::Claude, &path, Some(id))
                .unwrap_err()
                .to_string(),
            "session_file_missing"
        );
        // A message is there but its owner is not found: still unconfirmed,
        // never a session that has not written yet (review round 1 of
        // pull request 3099, F2). A message that names no session, one
        // over the record cap whatever it names, and a line that does not
        // parse may each be a message.
        let unconfirmed = |contents: String| {
            fs::write(&path, contents).unwrap();
            confirm_label_session(Agent::Claude, &path, Some(id))
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            unconfirmed(format!(
                "{start}{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n"
            )),
            "label_session_metadata_unconfirmed"
        );
        assert_eq!(
            unconfirmed(format!(
                "{start}{{\"type\":\"user\",\"sessionId\":\"{id}\",\"pad\":\"{}\"}}\n",
                "x".repeat(SESSION_LINE_LIMIT_BYTES)
            )),
            "label_session_metadata_unconfirmed"
        );
        assert_eq!(
            unconfirmed(format!("{start}{{\"type\":\"user\",\"sessionId\n")),
            "label_session_metadata_unconfirmed"
        );

        // Its first message names the session.
        fs::write(
            &path,
            format!(
                "{start}{{\"type\":\"user\",\"sessionId\":\"{id}\",\"cwd\":\"/repo\",\
                 \"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n"
            ),
        )
        .unwrap();
        assert_eq!(
            confirm_label_session(Agent::Claude, &path, Some(id))
                .unwrap()
                .native_session_id
                .as_deref(),
            Some(id)
        );
    }

    #[test]
    fn file_replacement_and_truncation_are_visible_without_changing_a_proven_owner() {
        let root = tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        let header = "{\"type\":\"session_meta\",\"payload\":{\"id\":\"native-a\"}}\n";
        fs::write(&path, format!("{header}{}\n", "x".repeat(200))).unwrap();
        let before = confirm_label_session(Agent::Codex, &path, None).unwrap();
        fs::write(&path, header).unwrap();
        let truncated = confirm_label_session(Agent::Codex, &path, None).unwrap();
        assert_eq!(before.owner, truncated.owner);
        assert_eq!(before.incarnation, truncated.incarnation);
        assert!(truncated.bytes < before.bytes);
        let replacement = root.path().join("replacement");
        fs::write(&replacement, header).unwrap();
        fs::rename(&replacement, &path).unwrap();
        let replaced = confirm_label_session(Agent::Codex, &path, None).unwrap();
        assert_eq!(before.owner, replaced.owner);
        assert_ne!(before.incarnation, replaced.incarnation);
    }

    #[test]
    fn appending_a_turn_keeps_the_incarnation_and_reads_only_the_new_turn() {
        use std::io::Write;

        let root = tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        let human = |text, timestamp| {
            format!(
                "{}\n",
                serde_json::json!({
                    "type": "user", "sessionId": "native-a", "timestamp": timestamp,
                    "message": {"role": "user", "content": text}
                })
            )
        };
        fs::write(&path, human("First", "2026-10-21T00:00:00Z")).unwrap();
        let before = confirm_label_session(Agent::Claude, &path, None).unwrap();
        let mut cursor = crate::ConversationCursor::new();
        assert_eq!(cursor.read(Agent::Claude, &path).unwrap().events.len(), 1);
        let saved = serde_json::to_vec(&cursor.checkpoint()).unwrap();
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(human("Next", "2026-10-21T00:01:00Z").as_bytes())
            .unwrap();
        let after = confirm_label_session(Agent::Claude, &path, None).unwrap();
        assert!(after.bytes > before.bytes);
        assert_eq!(after.incarnation, before.incarnation);
        let mut resumed =
            crate::ConversationCursor::restore(serde_json::from_slice(&saved).unwrap());
        let appended = resumed.read(Agent::Claude, &path).unwrap();
        assert!(appended.rescan_reason.is_none());
        assert_eq!(appended.events.len(), 1);
        assert_eq!(appended.events[0].text, "Next");
    }

    #[test]
    fn metadata_confirmation_is_bounded_and_never_accepts_partial_lines() {
        let root = tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        fs::write(
            &path,
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"native-a\"}}",
        )
        .unwrap();
        assert!(confirm_label_session(Agent::Codex, &path, None).is_err());
        // A record over the cap is passed over, not refused: the id after
        // it still confirms the session.
        let meta = "{\"type\":\"session_meta\",\"payload\":{\"id\":\"native-a\"}}\n";
        let oversized = format!("{}\n", "x".repeat(SESSION_LINE_LIMIT_BYTES + 1));
        fs::write(&path, format!("{oversized}{meta}")).unwrap();
        assert_eq!(
            confirm_label_session(Agent::Codex, &path, None)
                .unwrap()
                .native_session_id
                .as_deref(),
            Some("native-a")
        );
        fs::write(&path, "x".repeat(SESSION_LINE_LIMIT_BYTES + 1)).unwrap();
        assert_eq!(
            confirm_label_session(Agent::Codex, &path, None)
                .unwrap_err()
                .to_string(),
            "label_session_metadata_unconfirmed"
        );
        // The scan as a whole stops at the whole-file read cap.
        let mut contents = oversized
            .repeat((SESSION_READ_LIMIT_BYTES as usize).div_ceil(SESSION_LINE_LIMIT_BYTES + 2));
        contents.push_str("{\"type\":\"session_meta\",\"payload\":{\"id\":\"too-late\"}}\n");
        fs::write(&path, contents).unwrap();
        assert_eq!(
            confirm_label_session(Agent::Codex, &path, None)
                .unwrap_err()
                .to_string(),
            "label_session_metadata_unconfirmed"
        );
        assert_eq!(
            confirm_label_session(Agent::Codex, root.path(), None)
                .unwrap_err()
                .to_string(),
            "label_session_not_regular"
        );
    }

    #[test]
    fn previous_answers_omit_native_id_and_malformed_native_ids_are_refused() {
        let old: ConfirmedLabelSession = serde_json::from_value(serde_json::json!({
            "owner":"v1:old", "incarnation":"1:2", "bytes":10
        }))
        .unwrap();
        assert!(old.native_session_id.is_none());
        for id in ["", "..", "outside/session", "bad\nvalue", &"a".repeat(257)] {
            assert!(
                serde_json::from_value::<ConfirmedLabelSession>(serde_json::json!({
                    "owner":"v1:old", "native_session_id":id, "incarnation":"1:2", "bytes":10
                }))
                .is_err()
            );
        }
    }
}
