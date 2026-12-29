//! Sessions kept as rows of one database (Hermes, OpenCode), read on row by
//! row: what a reader asks of such a session and what one read answers. Which
//! rows are a session's, and what one says, is the agent's own (its
//! store's `Records::Rows`); where a read starts and stops, and how a session
//! of such a store is found and proven, is the same for each and told here.
//!
//! A row becomes one record whose offset is the row's place, a number that
//! only grows within a session, so the conversation, turn, tool, link and
//! thread readers read it as they read a line of a session file.

use std::path::{Path, PathBuf};

use anyhow::anyhow;
use hide_agent_adapter::{AccountKey, LaunchChoice};
use serde_json::Value;

use crate::account::{Accounts, Root};
use crate::label_owner::valid_native_id;
use crate::source::FileIdentity;
use crate::source::facts::Header;
use crate::{
    Agent, ConfirmedLabelSession, ReadRefusal, RootRefusal, SessionError, SessionIdentity,
};

/// One read of the session a path names.
pub(crate) type Read = fn(path: &Path, ask: &Ask<'_>) -> Result<Page, ReadRefusal>;

/// One message of a session: its row's place and what the row says, in the
/// one shape every reader of the agent's records takes.
pub(crate) struct Record {
    pub(crate) at: u64,
    pub(crate) value: Value,
}

/// Which messages of a session a read takes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Span {
    /// From this place on, oldest first.
    From(u64),
    /// Up to this place, the newest of them that fit.
    Before(u64),
}

impl Span {
    fn place(self) -> u64 {
        match self {
            Self::From(place) | Self::Before(place) => place,
        }
    }
}

/// What one read asks for.
pub(crate) struct Ask<'a> {
    pub(crate) span: Span,
    /// The session's incarnation when the span's place was taken from it,
    /// `None` for a place taken from no earlier read.
    pub(crate) taken: Option<&'a str>,
    /// The most bytes of rows it takes, one message at least.
    pub(crate) budget: u64,
    /// The longest text one record keeps; a longer one is left out of the
    /// record, which says so.
    pub(crate) limit: usize,
}

impl Ask<'_> {
    /// The span to read, once the session says whether a place taken from it
    /// earlier `stands`: from the session's start for one that does not.
    pub(crate) fn stand<E>(
        &self,
        stands: impl FnOnce(&str, u64) -> Result<bool, E>,
    ) -> Result<(Span, bool), E> {
        let moved = match self.taken {
            Some(taken) => !stands(taken, self.span.place())?,
            None => false,
        };
        Ok(if moved {
            (Span::From(0), true)
        } else {
            (self.span, false)
        })
    }
}

/// What a session's own row says of it to every reader.
pub(crate) struct Held {
    /// It changes when the messages a place was taken after change.
    pub(crate) identity: FileIdentity,
    /// The title the agent gave and the one the operator gave, the one that is
    /// not set empty.
    pub(crate) titles: (String, String),
    /// The model and the effort the session runs with now.
    pub(crate) choice: LaunchChoice,
}

/// The messages one read took.
pub(crate) struct Page {
    pub(crate) held: Held,
    /// In the order they were written.
    pub(crate) records: Vec<Record>,
    /// The message the agent is still writing, after every record: read again
    /// by each read until it is whole, so the page ends before it.
    pub(crate) open: Option<Record>,
    /// The place the read began at, 0 where the session begins.
    pub(crate) start: u64,
    /// Where the next read goes on.
    pub(crate) end: u64,
    /// The read's budget ended before the messages it was asked for did.
    pub(crate) more: bool,
    pub(crate) bytes: u64,
    /// The place asked for no longer stands, so this reads from the start.
    pub(crate) moved: bool,
}

impl Page {
    /// Gathers the messages `next` gives in the span's order, each with its
    /// cost, until `budget` is spent.
    pub(crate) fn gather<E>(
        held: Held,
        (span, moved): (Span, bool),
        budget: u64,
        mut next: impl FnMut() -> Result<Option<(Record, u64)>, E>,
    ) -> Result<Self, E> {
        let edge = span.place();
        let mut page = Self {
            held,
            records: Vec::new(),
            open: None,
            start: edge,
            end: edge,
            more: false,
            bytes: 0,
            moved,
        };
        while let Some((record, cost)) = next()? {
            if !page.records.is_empty() && page.bytes + cost > budget {
                page.more = true;
                break;
            }
            page.bytes += cost;
            page.records.push(record);
        }
        match span {
            Span::From(_) => {
                if let Some(last) = page.records.last() {
                    page.end = last.at + 1;
                }
            }
            Span::Before(before) => {
                page.records.reverse();
                page.start = match page.records.first() {
                    Some(first) if page.more => first.at,
                    _ => 0,
                };
                if before == u64::MAX {
                    page.end = page.records.last().map_or(0, |last| last.at + 1);
                }
            }
        }
        Ok(page)
    }
}

/// The database a session's path lies below, and the session's id: a session
/// kept as rows has no file, so a reader names it as a path below its
/// database, `<...>/<database>/<session id>`. Every reader that takes a
/// session by its path takes this one the same way, in the account the
/// database lies in, and no such file is ever opened.
pub(crate) fn split(path: &Path) -> Option<(&Path, &str)> {
    let id = path
        .file_name()?
        .to_str()
        .filter(|id| valid_native_id(id))?;
    Some((path.parent()?, id))
}

/// `path` resolved, refused unless it names a session directly below the
/// database of the account `root`, with no link on the way to it.
pub(crate) fn checked_path(root: &Root, path: &Path) -> Result<PathBuf, RootRefusal> {
    let (database, id) = split(path).ok_or(RootRefusal::Outside)?;
    let checked = crate::native_file::checked_path_under(&root.anchor, root.suffix(), &root.place)?;
    if database != root.place && canonical(database).as_ref() != Some(&checked) {
        return Err(RootRefusal::Outside);
    }
    Ok(checked.join(id))
}

fn canonical(path: &Path) -> Option<PathBuf> {
    hide_platform::fs::identity::canonical(path).ok()
}

/// What a session's own row proves of it.
pub(crate) struct Facts {
    pub(crate) identity: FileIdentity,
    /// The place after its newest message.
    pub(crate) reach: u64,
    /// The folder it ran in, `None` where the agent records none.
    pub(crate) cwd: Option<String>,
    pub(crate) started_ms: u64,
}

/// Proves that `path` names a session of the operator's, from the session's
/// own row. An agent that opens a conversation from any folder proves it by
/// the id its pane reports alone, as it resumes it alone: the pane that took
/// it over can stand in another folder. With no id reported the session has
/// to have run in `cwd`. Its reach counts messages by their places, as its
/// conversation read does. It has no file of its own to watch, so none is
/// named.
pub(crate) fn prove(
    agent: Agent,
    path: &Path,
    reported_id: Option<&str>,
    cwd: Option<&str>,
    facts: impl FnOnce(&Path) -> Result<Facts, ReadRefusal>,
) -> anyhow::Result<ConfirmedLabelSession> {
    let (_, id) = split(path).ok_or_else(|| anyhow!("label_session_id_invalid"))?;
    if reported_id.is_some_and(|reported| reported != id) {
        return Err(anyhow!("label_session_id_mismatch"));
    }
    let session = facts(path).map_err(anyhow::Error::new)?;
    if reported_id.is_none() {
        let unconfirmed = || anyhow!("label_session_cwd_unconfirmed");
        let cwd = cwd.ok_or_else(unconfirmed)?;
        let own = session.cwd.as_deref().ok_or_else(unconfirmed)?;
        let own_folder = || canonical(Path::new(own));
        if own != cwd && own_folder().is_none_or(|own| Some(own) != canonical(Path::new(cwd))) {
            return Err(anyhow!("label_session_cwd_mismatch"));
        }
    }
    Ok(ConfirmedLabelSession {
        owner: crate::label_owner::reference_token(agent, "id", id)
            .ok_or_else(|| anyhow!("label_session_id_invalid"))?,
        native_session_id: Some(id.to_owned()),
        source_path: None,
        incarnation: session.identity.incarnation(),
        bytes: session.reach,
    })
}

/// The id, folder and start of the session `path` names.
pub(crate) fn header(
    path: &Path,
    facts: impl FnOnce(&Path) -> Result<Facts, ReadRefusal>,
) -> anyhow::Result<Header> {
    let (_, id) = split(path).ok_or_else(|| anyhow!("label_session_id_invalid"))?;
    let session = facts(path).map_err(anyhow::Error::new)?;
    Ok(Header {
        id: id.to_owned(),
        cwd: session
            .cwd
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("label_session_cwd_unconfirmed"))?,
        opened_at_unix_ms: Some(session.started_ms),
    })
}

/// The path of the reported session, or with none reported of the one
/// `newest` finds in the agent's database for `cwd`.
pub(crate) fn locate(
    accounts: &Accounts,
    agent: Agent,
    identity: Option<&SessionIdentity>,
    cwd: Option<&str>,
    newest: fn(database: &Path, cwd: &str) -> Result<Option<String>, ReadRefusal>,
) -> crate::Result<PathBuf> {
    let database = &accounts
        .root(agent)
        .ok_or(SessionError::SessionFileMissing)?
        .place;
    let cwd = cwd.ok_or(SessionError::CwdUnavailable)?;
    let (path, reported_id) = match identity {
        Some(SessionIdentity::Path(path)) => (path.clone(), None),
        Some(SessionIdentity::Id(id)) if valid_native_id(id) => {
            (database.join(id), Some(id.as_str()))
        }
        Some(_) => return Err(SessionError::SessionFileMissing),
        None => {
            let newest = newest(database, cwd)
                .map_err(|refusal| SessionError::unproven(&anyhow::Error::new(refusal)))?
                .ok_or(SessionError::SessionFileMissing)?;
            (database.join(newest), None)
        }
    };
    crate::confirm_session_file(accounts, agent, &path, reported_id, Some(cwd))
        .map_err(|error| SessionError::unproven(&error))?;
    Ok(path)
}

/// One of the operator's sessions as a listing names it.
pub(crate) struct Listed {
    pub(crate) id: String,
    pub(crate) cwd: Option<String>,
    /// When its newest message was written, else when it began.
    pub(crate) written_ms: u64,
    /// It changes with the session's messages.
    pub(crate) stamp: String,
}

/// The newest of the `listed` sessions, the newest first, that ran in `cwd`.
pub(crate) fn newest_in(
    cwd: &str,
    listed: impl FnOnce() -> Result<Vec<Listed>, ReadRefusal>,
) -> Result<Option<String>, ReadRefusal> {
    let expected = canonical(Path::new(cwd)).ok_or("session_cwd_unavailable")?;
    Ok(listed()?
        .into_iter()
        .find(|session| {
            valid_native_id(&session.id)
                && session
                    .cwd
                    .as_deref()
                    .is_some_and(|own| canonical(Path::new(own)).as_ref() == Some(&expected))
        })
        .map(|session| session.id))
}

/// The `listed` sessions of `database` as a listing for links names them: each
/// its path, its stamp and when it was last written. One that names no folder
/// is left out: only the pane that shows it proves whose it is.
pub(crate) fn changed(database: &Path, listed: Vec<Listed>) -> Vec<(PathBuf, String, u64)> {
    listed
        .into_iter()
        .filter(|session| session.cwd.is_some() && valid_native_id(&session.id))
        .map(|session| (database.join(session.id), session.stamp, session.written_ms))
        .collect()
}

/// The folders the `listed` sessions worked in, each session's with when it
/// was last written.
pub(crate) fn worked(listed: Vec<Listed>) -> Vec<(PathBuf, u64)> {
    listed
        .into_iter()
        .filter_map(|session| Some((PathBuf::from(session.cwd?), session.written_ms)))
        .filter(|(cwd, _)| cwd.is_absolute())
        .collect()
}

/// The account whose database `keeps` session `id`, each database asked once
/// however many accounts name it. One that is not there keeps none; one that
/// cannot be read refuses the answer rather than naming another account.
pub(crate) fn account(
    accounts: &Accounts,
    agent: Agent,
    id: &str,
    keeps: fn(database: &Path, id: &str) -> Result<bool, ReadRefusal>,
) -> Result<AccountKey, ReadRefusal> {
    if !valid_native_id(id) {
        return Err("session_id_invalid".into());
    }
    let mut asked = Vec::new();
    let mut holding = None;
    for (key, root) in accounts.roots(agent) {
        let database = canonical(&root.place).unwrap_or_else(|| root.place.clone());
        if asked.contains(&database) {
            continue;
        }
        if keeps(&database, id)? && holding.replace(key.clone()).is_some() {
            return Err(crate::session_account::AMBIGUOUS.into());
        }
        asked.push(database);
    }
    holding.ok_or_else(|| RootRefusal::Missing.reason().into())
}
