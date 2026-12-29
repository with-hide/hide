//! Codex's sessions: one JSONL file each (a rollout), by the day it began,
//! `~/.codex/sessions/<year>/<month>/<day>/rollout-<time>-<session id>.jsonl`.

use std::path::{Path, PathBuf};

use anyhow::anyhow;
use hide_agent_adapter::AccountPath;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::account::Accounts;
use crate::catalog::{Catalog, Files, HeaderError, collect, list_transcript};
use crate::label_owner::prove_file;
use crate::label_transcript::LabelTranscriptRequest;
use crate::links::Links;
use crate::source::{self, facts, rollout};
use crate::store::{Records, SessionFiles, Store};
use crate::usage::{Counted, CountedFiles};
use crate::{
    Agent, CODEX_FALLBACK_DAYS, DiscoveryBudget, Result, SessionError, SessionIdentity,
    newest_directories, rollouts, session_account, session_activity,
};

pub(crate) static STORE: Store = Store {
    below_home: None,
    checked_path: |root, path| {
        crate::native_file::checked_below(root, &rollout::held(path)).map(rollout::session_path)
    },
    locate,
    proof: |_, path, reported_id, _| {
        prove_file(Agent::Codex, path, reported_id, |file| {
            Ok(facts::codex_meta_of(file.head()?)
                .map_err(|error| match error {
                    // Said as a lookup of a Pi or omp header over the cap says it.
                    SessionError::Capacity { .. } => anyhow!(error.to_string()),
                    _ => anyhow!("label_session_metadata_read_failed"),
                })?
                .and_then(|meta| meta["payload"]["id"].as_str().map(str::to_owned)))
        })
    },
    header: None,
    route: None,
    activity: session_activity::of_file,
    account: session_account::of_file,
    records: Records::Lines,
    catalog: Catalog::Files(Files {
        walk: |root, files, walk| {
            collect(root, 4, true, rollout::listed, files, walk)?;
            // One that changed form under the walk was met in both.
            files.sort();
            files.dedup();
            Ok(())
        },
        folder: |_, path| {
            let file = crate::source::open(path).map_err(HeaderError::unreadable)?;
            let head = file.head().map_err(HeaderError::unreadable)?;
            facts::codex_meta_of(head)
                .map(|meta| {
                    meta.as_ref()
                        .and_then(|value| value.pointer("/payload/cwd"))
                        .and_then(Value::as_str)
                        .map(PathBuf::from)
                })
                .map_err(|error| HeaderError::Refused(error.to_string()))
        },
        row: |_, path, cwd, kept| Some(list_transcript(Agent::Codex, path, cwd, kept, listed_id)),
        kept: Some(|_, _, _| true),
    }),
    links: Links::Files {
        depth: 4,
        files: SessionFiles::Rollouts,
    },
    usage: Some(Counted::Files(CountedFiles {
        // Codex moves a session it archives out of its sessions folder.
        folders: |accounts, agent| {
            let archived = accounts.places(agent, AccountPath::Usage);
            let sessions = crate::session_roots(accounts, agent);
            sessions
                .into_iter()
                .chain(archived.map(Path::to_path_buf))
                .collect()
        },
        files: SessionFiles::Rollouts,
        ..CountedFiles::RECORDS
    })),
    title: |accounts, request, path, _| thread_name(accounts, request, path),
    unread_forms: &[],
    replaces_file: false,
    standing: None,
    subagents: None,
};

/// The listing reached this file because its `session_meta` named its cwd
/// within the cap; a file rewritten since keeps the path's id.
fn listed_id(path: &Path) -> String {
    let explicit = facts::codex_meta(path).ok().flatten().and_then(|value| {
        value
            .pointer("/payload/id")
            .and_then(Value::as_str)
            .map(str::to_owned)
    });
    explicit.unwrap_or_else(|| {
        let digest = Sha256::digest(path.to_string_lossy().as_bytes());
        format!("codex:{digest:x}")
    })
}

fn locate(
    accounts: &Accounts,
    identity: Option<&SessionIdentity>,
    cwd: Option<&str>,
    budget: &mut DiscoveryBudget,
) -> Result<PathBuf> {
    let root = crate::session_root(accounts, Agent::Codex).expect("Codex keeps a file per session");
    match identity {
        Some(SessionIdentity::Path(path)) => crate::store::reported_file(path),
        Some(SessionIdentity::Id(id)) => path_for_id(&root, id, budget),
        None => newest_in(&root, cwd.ok_or(SessionError::CwdUnavailable)?, budget),
    }
}

fn path_for_id(root: &Path, id: &str, budget: &mut DiscoveryBudget) -> Result<PathBuf> {
    for directory in recent_days(root, budget)? {
        for path in rollouts(&directory, budget)? {
            if path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().contains(id))
            {
                return Ok(path);
            }
        }
    }
    Err(SessionError::SessionFileMissing)
}

fn newest_in(root: &Path, cwd: &str, budget: &mut DiscoveryBudget) -> Result<PathBuf> {
    let mut candidates = Vec::new();
    for directory in recent_days(root, budget)? {
        for path in rollouts(&directory, budget)? {
            let Some(modified) = source::metadata(&path)
                .and_then(|data| data.modified())
                .ok()
            else {
                continue;
            };
            candidates.push((modified, path));
        }
    }
    candidates.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (_, path) in candidates {
        if facts::codex_cwd(&path)?.as_deref() == Some(cwd) {
            return Ok(path);
        }
    }
    Err(SessionError::SessionFileMissing)
}

fn recent_days(root: &Path, budget: &mut DiscoveryBudget) -> Result<Vec<PathBuf>> {
    let mut days = Vec::new();
    for year in newest_directories(root, 2, budget)? {
        for month in newest_directories(&year, 2, budget)? {
            days.extend(newest_directories(&month, CODEX_FALLBACK_DAYS, budget)?);
        }
    }
    days.sort();
    days.reverse();
    days.truncate(CODEX_FALLBACK_DAYS);
    Ok(days)
}

/// How much of the end of Codex's `session_index.jsonl` is read for a
/// session's `thread_name`; the newest entries are last.
const CODEX_INDEX_TAIL_BYTES: u64 = 64 * 1024;

/// Codex's name for the session, from the newest `session_index.jsonl`
/// entry for its id; `None` when it has none or the index cannot be read.
fn thread_name(
    accounts: &Accounts,
    request: &LabelTranscriptRequest,
    path: &Path,
) -> Option<String> {
    let id = if request.reference_kind == "id" {
        request.reference_value.clone()
    } else {
        id_from_file_name(path)?
    };
    let index = accounts
        .place(Agent::Codex, AccountPath::State)?
        .join("session_index.jsonl");
    let tail = crate::read_tail(&index, CODEX_INDEX_TAIL_BYTES).ok()?;
    tail.records_newest_first().find_map(|line| {
        let entry = serde_json::from_str::<serde_json::Value>(line).ok()?;
        (entry.get("id")?.as_str()? == id)
            .then(|| {
                entry
                    .get("thread_name")?
                    .as_str()
                    .map(str::trim)
                    .map(str::to_owned)
            })
            .flatten()
            .filter(|name| !name.is_empty())
    })
}

/// A rollout file is `rollout-<time>-<uuid>.jsonl`, and the uuid is the id.
fn id_from_file_name(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    (id.len() == 36
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-'))
    .then(|| id.to_owned())
}
