//! Carrying a session's conversation from one account of an agent to another
//! of the same agent on the same node, so the agent resumes it there by its
//! own id (with-hide/hide#3359): an account that reached its usage limit
//! hands its conversation to a profile of the agent that has room left.
//!
//! Only the conversation moves: the session's file, for Claude Code and omp
//! the folder named after it beside the file (its subagents and tool
//! results), and for Grok the folder of its own the file is in.
//! Nothing else of either account is read or written, so a sign-in, a
//! credential or a setting never crosses accounts. The file lands at the
//! place relative to the target account's sessions folder that it had in
//! the source's, so the agent's own resume finds it as it finds its own.
//!
//! A carry never loses a turn: a file already at the target is replaced only
//! when the source holds everything it holds and more (an earlier carry the
//! source went on from); one that went on by itself is refused
//! ([`DIVERGED`]) and left as it is. Where a conversation is a folder, its
//! file, which the agent only appends to, says so for the whole folder,
//! whose other files the agent rewrites. Every file is written beside its place
//! and renamed over it, private to the account, so an agent reading the
//! target never sees half a file.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use hide_agent_adapter::AccountKey;
use hide_agent_adapter::definition::Carries;
use serde::{Deserialize, Serialize};

use crate::{Accounts, Agent, ReadRefusal, SessionIdentity, SessionLocator};

/// The agent keeps no file per session that its own resume finds in an
/// account folder by id (its definition's `[session] carries` is left out).
pub const UNSUPPORTED: &str = "session_carry_unsupported";
/// The target account already holds a different version of the session,
/// one that went on by itself; nothing was written.
pub const DIVERGED: &str = "session_carry_diverged";
/// The session's file was not found in the source account.
pub const MISSING: &str = "session_carry_missing";
/// The target account's sessions folder could not be made or proven, or a
/// file could not be written there.
pub const UNWRITABLE: &str = "session_carry_unwritable";
/// The session's companion folder holds more entries than a carry copies.
pub const TOO_LARGE: &str = "session_carry_too_large";

/// The most entries a carry copies from a session's folder, and how deep it
/// walks it.
const COMPANION_ENTRIES: usize = 4096;
const COMPANION_DEPTH: usize = 4;
/// What the name of a file still being written has, before the writer's pid:
/// one a carry that died left behind is no part of a conversation.
const STAGED: &str = ".hide-carry-";

/// The session `session_id` of `agent`, run in `cwd`, to carry from the
/// account `from` to the account `to`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCarryRequest {
    pub agent: Agent,
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    pub from: AccountKey,
    pub to: AccountKey,
}

/// What a carry did: how many files it wrote (none when the target already
/// held the session as it is).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCarried {
    pub written: usize,
}

/// One file to carry: its source and its place in the target.
struct Planned {
    source: PathBuf,
    target: PathBuf,
}

/// Carries the session `request` names; see the module documentation.
pub fn carry(
    accounts: &Accounts,
    request: &SessionCarryRequest,
) -> Result<SessionCarried, ReadRefusal> {
    let agent = request.agent;
    let carries = agent.carries().ok_or(UNSUPPORTED)?;
    if !crate::valid_plain_id(&request.session_id) {
        return Err("session_id_invalid".into());
    }
    if request.from == request.to {
        return Ok(SessionCarried { written: 0 });
    }
    let source_accounts = accounts.reading(agent, &request.from)?;
    let target_accounts = accounts.reading(agent, &request.to)?;
    let source_root = source_accounts.root(agent).ok_or(UNSUPPORTED)?.clone();
    let target_root = target_accounts.root(agent).ok_or(UNSUPPORTED)?.clone();

    let found = SessionLocator::new(&source_accounts)
        .locate(
            "session-carry",
            agent,
            Some(&SessionIdentity::Id(request.session_id.clone())),
            request.cwd.as_deref(),
        )
        .map_err(|_| ReadRefusal::from(MISSING))?;
    let source = crate::inside_session_root(&source_accounts, &[agent], &found)
        .map_err(|refusal| ReadRefusal::from(refusal.reason()))?;
    let source_place = hide_platform::fs::identity::canonical(&source_root.place)
        .map_err(|_| ReadRefusal::from(MISSING))?;
    let relative = hide_platform::path::strip_prefix(&source_place, &source)
        .map_err(|_| ReadRefusal::from(MISSING))?
        .to_path_buf();
    let conversation = Planned {
        target: target_root.place.join(&relative),
        source,
    };

    // Every file is weighed before any is written, so a refusal writes
    // nothing.
    let mut writes = Vec::new();
    match carries {
        Carries::File | Carries::FileAndFolder => {
            let mut plan = Vec::new();
            let companion = conversation.source.with_extension("");
            if carries == Carries::FileAndFolder
                && fs::symlink_metadata(&companion).is_ok_and(|meta| meta.is_dir())
            {
                let target = conversation.target.with_extension("");
                folder_files(&companion, &target, &mut plan)?;
            }
            plan.insert(0, conversation);
            for planned in plan {
                if behind(&planned)? {
                    writes.push(planned);
                }
            }
        }
        Carries::Folder => {
            let (Some(from), Some(to)) =
                (conversation.source.parent(), conversation.target.parent())
            else {
                return Err(MISSING.into());
            };
            if from.file_name() != Some(OsStr::new(&request.session_id)) {
                return Err(MISSING.into());
            }
            if behind(&conversation)? {
                folder_files(from, to, &mut writes)?;
                // Last, so a carry that stopped halfway is behind still.
                writes.sort_by_key(|planned| planned.source == conversation.source);
            }
        }
    }
    for planned in &writes {
        write_into(&target_accounts, agent, &target_root.place, planned)?;
    }
    Ok(SessionCarried {
        written: writes.len(),
    })
}

/// Whether the session files `left` and `right`, each named as its agent
/// reports it, are one conversation's in two accounts: a carry keeps the file's
/// folder and name, and an agent that names a conversation by its file (Pi,
/// omp) puts the moment it began and its id in that name.
pub fn same_conversation(left: &str, right: &str) -> bool {
    let place = |path: &str| {
        let mut parts = path.rsplit(['/', '\\']);
        let file = parts.next().filter(|file| file.ends_with(".jsonl"))?;
        let folder = parts.next().filter(|folder| !folder.is_empty())?;
        Some((folder.to_owned(), file.to_owned()))
    };
    place(left).is_some_and(|left| place(right) == Some(left))
}

/// Whether `planned`'s target lacks what its source holds. A target ahead of
/// its source is an earlier carry the agent went on from in that account: it
/// already holds every turn.
fn behind(planned: &Planned) -> Result<bool, ReadRefusal> {
    match compare(&planned.source, &planned.target)? {
        Holding::Same | Holding::Ahead => Ok(false),
        Holding::Behind => Ok(true),
        Holding::Diverged => Err(DIVERGED.into()),
    }
}

/// Every regular file below the folder `from`, planned to the same place
/// below `to`. A link is skipped, never followed.
fn folder_files(from: &Path, to: &Path, plan: &mut Vec<Planned>) -> Result<(), ReadRefusal> {
    let mut pending = vec![(from.to_path_buf(), to.to_path_buf(), 0usize)];
    let mut seen = 0usize;
    while let Some((folder, target, depth)) = pending.pop() {
        let entries = fs::read_dir(&folder).map_err(|_| ReadRefusal::from(MISSING))?;
        for entry in entries {
            let entry = entry.map_err(|_| ReadRefusal::from(MISSING))?;
            seen += 1;
            if seen > COMPANION_ENTRIES {
                return Err(TOO_LARGE.into());
            }
            let kind = entry.file_type().map_err(|_| ReadRefusal::from(MISSING))?;
            let name = entry.file_name();
            if name.to_string_lossy().contains(STAGED) {
                continue;
            }
            if kind.is_dir() {
                if depth + 1 >= COMPANION_DEPTH {
                    return Err(TOO_LARGE.into());
                }
                pending.push((entry.path(), target.join(&name), depth + 1));
            } else if kind.is_file() {
                plan.push(Planned {
                    source: entry.path(),
                    target: target.join(&name),
                });
            }
        }
    }
    Ok(())
}

/// What the target holds of a source file.
#[derive(Debug, PartialEq, Eq)]
enum Holding {
    /// The same bytes, or the source is the target's own file.
    Same,
    /// Nothing, or a beginning of the source: the source may replace it.
    Behind,
    /// More than the source, beginning with all of it.
    Ahead,
    /// Something the source does not begin with.
    Diverged,
}

fn compare(source: &Path, target: &Path) -> Result<Holding, ReadRefusal> {
    let held = match fs::symlink_metadata(target) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Err(UNWRITABLE.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Holding::Behind),
        Err(_) => return Err(UNWRITABLE.into()),
    };
    let unreadable = |_| ReadRefusal::from(MISSING);
    let given = fs::metadata(source).map_err(unreadable)?;
    if let (Ok(left), Ok(right)) = (
        hide_platform::fs::identity::file_id(source),
        hide_platform::fs::identity::file_id(target),
    ) && left == right
    {
        return Ok(Holding::Same);
    }
    let unwritable = |_| ReadRefusal::from(UNWRITABLE);
    let mut left = fs::File::open(source).map_err(unreadable)?;
    let mut right = fs::File::open(target).map_err(unwritable)?;
    let mut remaining = held.len().min(given.len());
    let slot = title_slot(&mut left).map_err(unreadable)?;
    if slot != 0 && title_slot(&mut right).map_err(unwritable)? == slot {
        remaining -= slot;
    } else {
        left.rewind().map_err(unreadable)?;
        right.rewind().map_err(unwritable)?;
    }
    let mut left = io::BufReader::new(left);
    let mut right = io::BufReader::new(right);
    let mut a = [0u8; 64 * 1024];
    let mut b = [0u8; 64 * 1024];
    while remaining > 0 {
        let want = usize::try_from(remaining.min(a.len() as u64)).unwrap_or(a.len());
        left.read_exact(&mut a[..want]).map_err(unreadable)?;
        right.read_exact(&mut b[..want]).map_err(unwritable)?;
        if a[..want] != b[..want] {
            return Ok(Holding::Diverged);
        }
        remaining -= want as u64;
    }
    Ok(match held.len().cmp(&given.len()) {
        std::cmp::Ordering::Equal => Holding::Same,
        std::cmp::Ordering::Less => Holding::Behind,
        std::cmp::Ordering::Greater => Holding::Ahead,
    })
}

/// The length of the title an agent keeps at the head of its file and rewrites
/// in place (`pi::title_slot`), so a copy whose title alone differs holds the
/// same conversation; 0 for a file that begins otherwise. The file is left
/// standing behind it.
fn title_slot(file: &mut fs::File) -> io::Result<u64> {
    let mut head = Vec::with_capacity(crate::pi::TITLE_SLOT_BYTES);
    file.take(crate::pi::TITLE_SLOT_BYTES as u64)
        .read_to_end(&mut head)?;
    let slot = if crate::pi::title_slot(&head) {
        crate::pi::TITLE_SLOT_BYTES as u64
    } else {
        0
    };
    file.seek(SeekFrom::Start(slot))
}

/// Makes `folder`, below the target account's sessions folder `place`, one
/// folder at a time, each proven inside the account before the next is
/// made below it, so a link inside the account never leads the carry
/// elsewhere.
fn make_proven(
    target_accounts: &Accounts,
    agent: Agent,
    place: &Path,
    folder: &Path,
) -> Result<(), ReadRefusal> {
    let refused = |_| ReadRefusal::from(UNWRITABLE);
    hide_platform::fs::private::create_dir_all(place).map_err(refused)?;
    let below = hide_platform::path::strip_prefix(place, folder)
        .map_err(|_| ReadRefusal::from(UNWRITABLE))?;
    let mut made = place.to_path_buf();
    for part in below.components() {
        let std::path::Component::Normal(part) = part else {
            return Err(UNWRITABLE.into());
        };
        made.push(part);
        match hide_platform::fs::private::create_dir(&made) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(UNWRITABLE.into()),
        }
        crate::inside_session_root(target_accounts, &[agent], &made)
            .map_err(|_| ReadRefusal::from(UNWRITABLE))?;
        if !fs::symlink_metadata(&made).is_ok_and(|meta| meta.is_dir()) {
            return Err(UNWRITABLE.into());
        }
    }
    Ok(())
}

/// Writes `planned`'s source beside its target, private, and renames it
/// over the target, once the target's folder is proven inside the target
/// account's sessions folder `place`.
fn write_into(
    target_accounts: &Accounts,
    agent: Agent,
    place: &Path,
    planned: &Planned,
) -> Result<(), ReadRefusal> {
    let unwritable = |_| ReadRefusal::from(UNWRITABLE);
    let folder = planned.target.parent().ok_or(UNWRITABLE)?;
    make_proven(target_accounts, agent, place, folder)?;
    let name = planned.target.file_name().ok_or(UNWRITABLE)?;
    let staged = folder.join(format!(
        ".{}{STAGED}{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    // A staged file a carry that died left behind, under a pid used again.
    let _ = fs::remove_file(&staged);
    let written = (|| -> io::Result<()> {
        let mut out = hide_platform::fs::private::create_new_file(&staged)?;
        let mut input = fs::File::open(&planned.source)?;
        io::copy(&mut input, &mut out)?;
        out.flush()?;
        out.sync_all()?;
        hide_platform::fs::atomic::replace_file(&staged, &planned.target).map(|_| ())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&staged);
    }
    written.map_err(unwritable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_behind_ahead_or_diverged_by_what_it_holds_of_the_source() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let target = root.path().join("target");
        fs::write(&source, "one\ntwo\n").unwrap();

        assert_eq!(compare(&source, &target).unwrap(), Holding::Behind);
        fs::write(&target, "one\n").unwrap();
        assert_eq!(compare(&source, &target).unwrap(), Holding::Behind);
        fs::write(&target, "one\ntwo\n").unwrap();
        assert_eq!(compare(&source, &target).unwrap(), Holding::Same);
        fs::write(&target, "one\nthree\n").unwrap();
        assert_eq!(compare(&source, &target).unwrap(), Holding::Diverged);
        fs::write(&target, "one\ntwo\nthree\n").unwrap();
        assert_eq!(compare(&source, &target).unwrap(), Holding::Ahead);
        fs::write(&target, "one\nzwei\nthree\n").unwrap();
        assert_eq!(compare(&source, &target).unwrap(), Holding::Diverged);
    }
}
