use crate::account::{Accounts, Root};
use crate::file_cache;
use crate::{
    Agent, ConversationCheckpoint, ConversationCursor, ConversationEvent, EventKind, ParsedSession,
    SESSION_READ_LIMIT_BYTES, SessionError, parse_events, read_bounded,
};
use hide_agent_adapter::AccountKey;
use hide_project::ProjectIdentity;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Most sessions one agent store gives a catalog read, and most rows of one
/// project's answer.
///
/// It counts sessions, what use adds: a session file, never the directory
/// entries walked to find them. Nothing in a store is in use by the catalog, so past the cap a
/// read keeps the newest, by modification time, and says so with one
/// [`SessionStoreRefusal`] whose reason is [`SESSIONS_CUT`] for each agent it cut;
/// a read is never refused whole at the cap.
pub const SESSION_DISCOVERY_LIMIT: usize = 10_000;

/// Why an agent's older sessions are left out of a read past
/// [`SESSION_DISCOVERY_LIMIT`], or past [`SESSION_WALK_LIMIT`].
pub const SESSIONS_CUT: &str = "only the newest sessions were read";

/// Most directory entries the walk of one agent's stores looks at, a bound
/// on the work of one read and on the paths it holds, apart from the cap on
/// sessions: ten times that cap, so a store whose folders hold other files
/// beside its sessions still reaches it. Past it the walk stops with what it
/// found and the read says it was cut ([`SESSIONS_CUT`]), never failing.
const SESSION_WALK_LIMIT: usize = 10 * SESSION_DISCOVERY_LIMIT;

/// How an agent's sessions reach a catalog read, as its store answers
/// (`crate::store::Store::catalog`).
#[allow(clippy::type_complexity)] // a question reads best with its whole signature
pub(crate) enum Catalog {
    /// A file per session, walked and read into the project's sessions and
    /// the folders agents worked in.
    Files(Files),
    /// No file per session (agy's index, Hermes's database): the folders its
    /// sessions in one account worked in since a time, each with when, and no
    /// project's sessions.
    Folders(fn(root: &Root, since_unix_ms: u64) -> Result<Vec<(PathBuf, u64)>, String>),
}

/// The session files a catalog read walks.
#[allow(clippy::type_complexity)] // a question reads best with its whole signature
pub(crate) struct Files {
    /// The session files below one account's place.
    pub(crate) walk: fn(
        place: &Path,
        found: &mut Vec<PathBuf>,
        walk: &mut Walk,
    ) -> Result<(), SessionCatalogError>,
    /// The folder a session file names, or why it names none.
    pub(crate) folder: fn(accounts: &Accounts, path: &Path) -> Result<Option<PathBuf>, HeaderError>,
    /// One session's row, read on from what its last listing kept.
    pub(crate) row: fn(
        accounts: &Accounts,
        path: &Path,
        cwd: &Path,
        kept: Option<file_cache::Listed>,
    ) -> Option<file_cache::Listed>,
    /// Whether a row kept of a file whose stamp holds may still answer for
    /// it, for an agent whose facts come from that file alone; `None` for one
    /// that keeps some beside it, whose files are read each time.
    pub(crate) kept:
        Option<fn(accounts: &Accounts, kept: &ProjectSession, stamp: Option<&str>) -> bool>,
}

/// The agents that keep a file per session, in the order the walk reads them.
fn file_agents() -> impl Iterator<Item = (Agent, &'static Files)> {
    Agent::supported().filter_map(|agent| match &crate::store::of(agent).catalog {
        Catalog::Files(files) => Some((agent, files)),
        Catalog::Folders(_) => None,
    })
}

/// Why an agent the folder search had not reached by its deadline is left out.
const LATE: &str = "the search ran out of time";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionAvailability {
    Available,
    Unavailable { reason: String },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProjectSession {
    pub id: String,
    pub agent: Agent,
    pub locator: PathBuf,
    pub checkout_path: PathBuf,
    pub first_human_request: Option<String>,
    pub started_at_unix_ms: Option<u64>,
    pub updated_at_unix_ms: u64,
    pub title: Option<String>,
    pub event_count: usize,
    pub availability: SessionAvailability,
    /// The session file's stamp (`stamp::stamp_at`) when the listing read it,
    /// for a reader that compares two listings; `None` for a file whose stamp
    /// could not be read, and every row of a node that predates the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamp: Option<String>,
    /// The account the session was kept in (`crate::Accounts`), which a
    /// resume of it starts in; left out for the agent's default account and
    /// by a node that predates the field.
    #[serde(default, skip_serializing_if = "AccountKey::is_default")]
    pub account: AccountKey,
}

#[derive(Debug)]
pub enum SessionCatalogError {
    Io {
        operation: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },
}

impl Display for SessionCatalogError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io {
                operation,
                path,
                source,
            } => {
                write!(
                    formatter,
                    "session_catalog_{operation}:{}:{source}",
                    path.display()
                )
            }
        }
    }
}

impl Error for SessionCatalogError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
        }
    }
}

/// What one catalog read found: the project's sessions, and each agent
/// store that contributed none because it could not be read, with why. A
/// refusal never takes the other agents' sessions with it; it reaches the
/// core's log, since the operator cannot act on it from the archive.
#[derive(Debug, Default)]
pub struct ProjectSessions {
    pub sessions: Vec<ProjectSession>,
    pub refusals: Vec<SessionStoreRefusal>,
}

/// One agent store the catalog could not read, or read only its newest
/// part of ([`SESSIONS_CUT`]), or a session in it whose header it refuses by rule
/// (Codex's `session_meta` over the record cap, once per reason). It rides the node's session list as a row of its own
/// (`{"agent", "store_refused"}`), which a core that does not know the
/// shape counts as one refused row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStoreRefusal {
    pub agent: Agent,
    #[serde(rename = "store_refused")]
    pub reason: String,
}

/// A folder one agent worked in, and when its newest session there last
/// changed (PRD device-add-project D-10).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkedFolder {
    pub agent: Agent,
    pub cwd: PathBuf,
    pub active_at_unix_ms: u64,
}

/// What [`SessionCatalog::worked_folders`] found: the folders, newest first,
/// and each store that could not be read, with why.
#[derive(Debug, Default)]
pub struct WorkedFolders {
    pub folders: Vec<WorkedFolder>,
    pub refusals: Vec<SessionStoreRefusal>,
}

pub struct SessionCatalog {
    accounts: Accounts,
    device_id: String,
    /// [`SESSION_DISCOVERY_LIMIT`], smaller in a test.
    limit: usize,
    /// [`SESSION_WALK_LIMIT`], smaller in a test.
    walk_limit: usize,
}

impl SessionCatalog {
    /// A catalog of the sessions every account of `accounts` keeps.
    pub fn new(accounts: &Accounts, device_id: impl Into<String>) -> Self {
        Self {
            accounts: accounts.clone(),
            device_id: device_id.into(),
            limit: SESSION_DISCOVERY_LIMIT,
            walk_limit: SESSION_WALK_LIMIT,
        }
    }

    #[cfg(test)]
    fn with_limit(self, limit: usize) -> Self {
        Self { limit, ..self }
    }

    #[cfg(test)]
    fn with_walk_limit(self, walk_limit: usize) -> Self {
        Self { walk_limit, ..self }
    }

    pub fn project_sessions(
        &self,
        project: &ProjectIdentity,
    ) -> Result<ProjectSessions, SessionCatalogError> {
        let mut refusals = Vec::new();
        let mut files = Vec::new();
        for (agent, listing) in file_agents() {
            let (found, cut) = self.agent_files(agent, listing)?;
            if cut {
                refuse_once(
                    &mut refusals,
                    SessionStoreRefusal {
                        agent,
                        reason: SESSIONS_CUT.to_owned(),
                    },
                );
            }
            files.extend(found.into_iter().map(|path| (agent, listing, path)));
        }

        let mut sessions = Vec::new();
        // Every listed file is one this call saw, so a kept fact for any
        // other file is for a file that left the listing.
        let listed = files
            .iter()
            .map(|(_, _, path)| path.clone())
            .collect::<HashSet<_>>();
        for (agent, listing, path) in files {
            if agent.requires_native_file_proof()
                && crate::native_file::inside_root(&self.accounts, agent, &path).is_err()
            {
                continue;
            }
            let account = self
                .accounts
                .account_of(agent, &path)
                .cloned()
                .unwrap_or_default();
            // Taken before the bytes are read: a change during the read
            // leaves a stamp older than the bytes, so the next call reads again.
            let stamp = crate::stamp::stamp_at(&path);
            // `None` for an agent whose files are read each time, so nothing
            // of them is kept.
            let kept_stamp = listing.kept.and(stamp.clone());
            let cwd = match self.file_cwd(listing, &path, kept_stamp.clone()) {
                Ok(Some(cwd)) => cwd,
                Ok(None) | Err(HeaderError::Unreadable(_) | HeaderError::NoFolder) => continue,
                // A file whose header is refused belongs to no Project the
                // listing can name, so its refusal is the store's, once.
                Err(HeaderError::Refused(reason)) => {
                    refuse_once(&mut refusals, SessionStoreRefusal { agent, reason });
                    continue;
                }
            };
            let Ok(identity) = hide_project::resolve(&cwd, &self.device_id) else {
                continue;
            };
            if identity.id != project.id {
                continue;
            }
            let session = file_cache::session(
                &path,
                kept_stamp,
                |kept| {
                    listing
                        .kept
                        .is_some_and(|holds| holds(&self.accounts, kept, stamp.as_deref()))
                },
                |earlier| (listing.row)(&self.accounts, &path, &cwd, earlier),
            )
            .map(|session| ProjectSession {
                stamp,
                account,
                ..session
            });
            if let Some(session) = session {
                sessions.push(session);
            }
        }
        for (agent, _) in file_agents() {
            for store in stores(&self.accounts, agent) {
                file_cache::retain(&store, &listed);
            }
        }
        sessions.sort_by(|left, right| {
            right
                .updated_at_unix_ms
                .cmp(&left.updated_at_unix_ms)
                .then_with(|| left.id.cmp(&right.id))
        });
        // A refusal is a row of the node's answer, under the same cap, so a
        // cut leaves room for one row per agent it cut.
        if sessions.len() + refusals.len() > self.limit {
            let room = self
                .limit
                .saturating_sub(refusals.len() + file_agents().count());
            for session in sessions.split_off(room) {
                refuse_once(
                    &mut refusals,
                    SessionStoreRefusal {
                        agent: session.agent,
                        reason: SESSIONS_CUT.to_owned(),
                    },
                );
            }
        }
        Ok(ProjectSessions { sessions, refusals })
    }

    /// The session files of one agent of [`file_agents`], in the one walk
    /// both the project's sessions and the folders agents worked in read, so
    /// an agent whose sessions Hide learns to read shows in both (PRD
    /// device-add-project D-10): at most the catalog's limit, the newest by
    /// modification time, and `true` when some were left out, older ones or
    /// ones the walk did not reach by its bound ([`SESSION_WALK_LIMIT`]).
    fn agent_files(
        &self,
        agent: Agent,
        listing: &Files,
    ) -> Result<(Vec<PathBuf>, bool), SessionCatalogError> {
        let mut files = Vec::new();
        let mut walk = Walk {
            left: self.walk_limit,
            stopped: false,
        };
        for root in stores(&self.accounts, agent) {
            (listing.walk)(&root, &mut files, &mut walk)?;
        }
        if files.len() <= self.limit {
            return Ok((files, walk.stopped));
        }
        let mut dated = files
            .into_iter()
            .map(|path| (modified_ms(&path).unwrap_or(0), path))
            .collect::<Vec<_>>();
        dated.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        dated.truncate(self.limit);
        Ok((dated.into_iter().map(|(_, path)| path).collect(), true))
    }

    /// The working directory session file `path` names, kept while it holds
    /// `stamp` for an agent whose headers are kept.
    fn file_cwd(
        &self,
        listing: &Files,
        path: &Path,
        stamp: Option<String>,
    ) -> Result<Option<PathBuf>, HeaderError> {
        file_cache::header_cwd(path, stamp, || (listing.folder)(&self.accounts, path))
    }

    /// The folders agents worked in on this machine since `since_unix_ms`,
    /// each agent's folder once with when its newest session there last
    /// changed, read from the same walk as [`Self::project_sessions`] plus
    /// the stores that keep no file per session (Antigravity's index and
    /// Hermes's database). Only a session file changed since then is
    /// opened. Each agent is read on its own, its newest sessions up to
    /// [`SESSION_DISCOVERY_LIMIT`]: one whose store cannot be listed, or
    /// whose session files cannot be read, is a refusal beside what the
    /// others found, one cut to its newest says so ([`SESSIONS_CUT`]) beside what it
    /// found, and every agent not reached
    /// by `deadline` is refused as late, so the call ends by then. A session
    /// file that names no folder a session could be placed in (Hide's own
    /// label session, a subagent's, a folder that cannot be confirmed) is
    /// skipped, as it is work in no folder. The kept
    /// headers of each store listed whole are pruned to that listing, as a
    /// project's listing prunes them, whatever another store did.
    pub fn worked_folders(&self, since_unix_ms: u64, deadline: Instant) -> WorkedFolders {
        let mut newest = std::collections::HashMap::<(Agent, PathBuf), u64>::new();
        let mut refusals = Vec::<SessionStoreRefusal>::new();
        let mut refuse = |agent: Agent, reason: String| {
            // One line per agent: its first reason says why it fell short.
            if !refusals.iter().any(|refusal| refusal.agent == agent) {
                refusals.push(SessionStoreRefusal { agent, reason });
            }
        };
        let late = || Instant::now() >= deadline;
        for (agent, listing) in file_agents() {
            if late() {
                refuse(agent, LATE.to_owned());
                continue;
            }
            let files = match self.agent_files(agent, listing) {
                Ok((files, cut)) => {
                    if cut {
                        refuse(agent, SESSIONS_CUT.to_owned());
                    }
                    files
                }
                Err(error) => {
                    refuse(agent, error.to_string());
                    continue;
                }
            };
            let listed = files.iter().cloned().collect();
            for store in stores(&self.accounts, agent) {
                file_cache::retain(&store, &listed);
            }
            for path in files {
                if late() {
                    refuse(agent, LATE.to_owned());
                    continue;
                }
                if agent.requires_native_file_proof()
                    && crate::native_file::inside_root(&self.accounts, agent, &path).is_err()
                {
                    continue;
                }
                let Some(changed) = modified_ms(&path) else {
                    continue;
                };
                if changed < since_unix_ms {
                    continue;
                }
                let kept_stamp = listing.kept.and_then(|_| crate::stamp::stamp_at(&path));
                match self.file_cwd(listing, &path, kept_stamp) {
                    Ok(Some(cwd)) => {
                        let entry = newest.entry((agent, cwd)).or_insert(changed);
                        *entry = (*entry).max(changed);
                    }
                    Ok(None) => {}
                    // A file that names no folder to place a session in is no
                    // work in any folder, so it is neither one nor a refusal.
                    Err(HeaderError::NoFolder) => {}
                    Err(HeaderError::Refused(reason) | HeaderError::Unreadable(reason)) => {
                        refuse(agent, format!("a session file could not be read: {reason}"));
                    }
                }
            }
        }
        for agent in Agent::supported() {
            let Catalog::Folders(worked) = &crate::store::of(agent).catalog else {
                continue;
            };
            for (_, root) in self.accounts.roots(agent) {
                let rows = if late() {
                    Err(LATE.to_owned())
                } else {
                    worked(root, since_unix_ms)
                };
                match rows {
                    Ok(rows) => {
                        for (cwd, at) in rows {
                            let entry = newest.entry((agent, cwd)).or_insert(at);
                            *entry = (*entry).max(at);
                        }
                    }
                    Err(reason) => refuse(agent, reason),
                }
            }
        }
        let mut folders = newest
            .into_iter()
            .map(|((agent, cwd), active_at_unix_ms)| WorkedFolder {
                agent,
                cwd,
                active_at_unix_ms,
            })
            .collect::<Vec<_>>();
        folders.sort_by(|left, right| {
            right
                .active_at_unix_ms
                .cmp(&left.active_at_unix_ms)
                .then_with(|| left.cwd.cmp(&right.cwd))
                .then_with(|| (left.agent as u8).cmp(&(right.agent as u8)))
        });
        WorkedFolders { folders, refusals }
    }
}

/// The folders `agent` keeps its session files in, one per account the node
/// registered: each proven down from its account's folder for an agent whose
/// session is proven by its own file, and for Claude Code and Codex the
/// default account's as it is, a link followed (`crate::session_roots`).
pub(crate) fn stores(accounts: &Accounts, agent: Agent) -> Vec<PathBuf> {
    if agent.requires_native_file_proof() {
        crate::native_file::roots(accounts, agent)
    } else {
        crate::session_roots(accounts, agent)
    }
}

/// The work bound of one agent's walk: how many more entries it may look
/// at, and whether it stopped for want of more.
pub(crate) struct Walk {
    left: usize,
    stopped: bool,
}

impl Walk {
    /// Takes one entry, or answers `false` once the bound is spent.
    pub(crate) fn visit(&mut self) -> bool {
        if self.left == 0 {
            self.stopped = true;
            return false;
        }
        self.left -= 1;
        true
    }
}

/// Whether `path` is named as a session's JSONL file.
pub(crate) fn is_jsonl(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "jsonl")
}

/// A JSONL session file as it is listed, for [`collect`].
pub(crate) fn jsonl(path: PathBuf) -> Option<PathBuf> {
    is_jsonl(&path).then_some(path)
}

/// The sessions below `root` that `listed` names an entry as, in folders at
/// most `depth` down. `follow` takes a link as what it leads to; an agent whose session is
/// proven by its own file has none on the way.
pub(crate) fn collect(
    root: &Path,
    depth: usize,
    follow: bool,
    listed: impl Fn(PathBuf) -> Option<PathBuf> + Copy,
    output: &mut Vec<PathBuf>,
    walk: &mut Walk,
) -> Result<(), SessionCatalogError> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(source) => {
            return Err(SessionCatalogError::Io {
                operation: "read_directory",
                path: root.to_path_buf(),
                source,
            });
        }
    };
    for entry in entries {
        if !walk.visit() {
            return Ok(());
        }
        let path = entry
            .map_err(|source| SessionCatalogError::Io {
                operation: "read_entry",
                path: root.to_path_buf(),
                source,
            })?
            .path();
        if !follow && fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            continue;
        }
        if path.is_dir() && depth > 0 {
            collect(&path, depth - 1, follow, listed, output, walk)?;
        } else {
            output.extend(listed(path));
        }
    }
    Ok(())
}

/// Why a session file's header named no folder: refused by rule for its
/// bytes (Codex's `session_meta` over the record cap), which holds while the
/// file does, or not read at all (the file could not be opened, or its
/// header is not one), which is tried again on the next listing, or read
/// whole and naming no folder a session could be placed in: not a session of
/// the operator's (Hide's own label session, a subagent's), or a folder that
/// cannot be confirmed. Such a file is no refusal of its store: it is work in
/// no folder, whichever walk reads it.
#[derive(Clone, Debug)]
pub(crate) enum HeaderError {
    Refused(String),
    Unreadable(String),
    NoFolder,
}

impl HeaderError {
    pub(crate) fn unreadable(error: impl Display) -> Self {
        Self::Unreadable(error.to_string())
    }
}

/// The folder `header` names, or why it named none.
pub(crate) fn header_folder(
    header: anyhow::Result<crate::source::facts::Header>,
) -> Result<Option<PathBuf>, HeaderError> {
    header.map(|header| Some(header.cwd)).map_err(|error| {
        if crate::source::facts::places_in_no_folder(&error.to_string()) {
            HeaderError::NoFolder
        } else {
            HeaderError::unreadable(error)
        }
    })
}

/// Whether `kept`, a Pi or omp file's session, may still answer for the file
/// at its path: the whole native file proof, made again as a read makes it,
/// still names that session and checkout. The proof reads the header, so a
/// file whose stamp says it is unchanged but which names another session is
/// not listed as the kept one; no record past the header is read. The stamp
/// is looked at again after the proof, so a file replaced meanwhile is read
/// instead.
pub(crate) fn still_proven(
    accounts: &Accounts,
    kept: &ProjectSession,
    stamp: Option<&str>,
) -> bool {
    crate::confirm_session_file(
        accounts,
        kept.agent,
        &kept.locator,
        Some(&kept.id),
        kept.checkout_path.to_str(),
    )
    .is_ok()
        && crate::stamp::stamp_at(&kept.locator).as_deref() == stamp
}

/// A session whose own file proves it (Pi, omp, Grok), read whole. `opened`
/// adds what the agent keeps of the session apart from its records and says
/// when the session itself was made, where its agent says so: a Pi or Grok
/// fork copies its parent's records with their own times, so its first record
/// tells the parent's start, not its own.
pub(crate) fn read_whole(
    accounts: &Accounts,
    agent: Agent,
    path: &Path,
    cwd: &Path,
    opened: fn(&Path, &str, &mut ParsedSession) -> Option<u64>,
) -> Option<file_cache::Listed> {
    let metadata = fs::metadata(path).ok();
    let updated_at_unix_ms = metadata
        .as_ref()
        .and_then(|value| value.modified().ok())
        .and_then(system_time_ms)
        .unwrap_or_default();
    let header = crate::store::of(agent).header?;
    let id = header(accounts, path).ok()?.id;
    let before = crate::confirm_session_file(accounts, agent, path, Some(&id), cwd.to_str());
    let stamp = crate::stamp::stamp_at(path);
    let mut opened_at_unix_ms = None;
    let (mut parsed, mut unavailable) = match (&before, metadata) {
        (Err(reason), _) => (None, Some(reason.to_string())),
        (_, Some(metadata)) if metadata.len() > SESSION_READ_LIMIT_BYTES => {
            (None, Some("session_too_large".to_owned()))
        }
        (_, Some(_)) => match read_bounded(path, SESSION_READ_LIMIT_BYTES) {
            Ok(contents) => {
                let mut parsed = parse_events(agent, &contents);
                parsed.coalesce();
                opened_at_unix_ms = opened(path, &contents, &mut parsed);
                let unavailable = (parsed.events.is_empty() && parsed.skipped_lines > 0)
                    .then(|| "session_malformed".to_owned());
                (Some(parsed), unavailable)
            }
            Err(_) => (None, Some("session_unreadable".to_owned())),
        },
        (_, None) => (None, Some("session_missing".to_owned())),
    };
    if let Ok(before) = before {
        let after = crate::confirm_session_file(accounts, agent, path, Some(&id), cwd.to_str());
        if !after
            .map(|after| {
                crate::label_owner::same_read(agent, path, &before, &after, stamp.as_deref())
            })
            .unwrap_or(false)
        {
            parsed = None;
            unavailable = Some("label_session_read_changed".to_owned());
        }
    }
    let events = parsed
        .as_ref()
        .map(|value| value.events.as_slice())
        .unwrap_or_default();
    let session = ProjectSession {
        id,
        agent,
        locator: path.to_path_buf(),
        checkout_path: cwd.to_path_buf(),
        first_human_request: first_human(events).map(compact_snippet),
        started_at_unix_ms: opened_at_unix_ms
            .filter(|_| parsed.is_some())
            .or_else(|| events.first().map(|event| event.at_unix_ms)),
        updated_at_unix_ms: events
            .last()
            .map(|event| event.at_unix_ms)
            .unwrap_or(updated_at_unix_ms),
        title: parsed.as_ref().and_then(|value| {
            value
                .custom_title
                .as_ref()
                .filter(|title| !title.trim().is_empty())
                .cloned()
                .or_else(|| value.title.clone().filter(|title| !title.trim().is_empty()))
        }),
        event_count: events.len(),
        availability: unavailable.map_or(SessionAvailability::Available, |reason| {
            SessionAvailability::Unavailable { reason }
        }),
        stamp: None,
        account: AccountKey::Default,
    };
    Some((session, None))
}

/// What a Claude or Codex transcript's records said so far, and where the
/// read that said it stopped. The read is the label and Memory readers' own
/// [`ConversationCursor`], so an appended file is read on from its
/// checkpoint, a file that got shorter or was replaced is read from its start
/// (the cursor's rule), and a torn last record is read again whole once its
/// rest is written. A listing that starts with nothing kept reads the same
/// way from byte zero, so a continued read lists what a cold one lists.
#[derive(Clone, Debug, Default)]
pub(crate) struct Transcript {
    checkpoint: ConversationCheckpoint,
    first_human_request: Option<String>,
    started_at_unix_ms: Option<u64>,
    last_event_at_unix_ms: Option<u64>,
    events: usize,
    skipped_lines: usize,
    title: Option<String>,
    custom_title: Option<String>,
}

impl Transcript {
    /// Adds one read's records. Claude Code and Codex write each message as
    /// one record, so no event of this read continues one of an earlier read.
    fn add(&mut self, parsed: ParsedSession) {
        if parsed.rescan_reason.is_some() {
            *self = Self::default();
        }
        debug_assert!(parsed.events.iter().all(|event| event.part().is_none()));
        if self.first_human_request.is_none() {
            self.first_human_request = first_human(&parsed.events).map(compact_snippet);
        }
        if let Some(first) = parsed.events.first() {
            self.started_at_unix_ms.get_or_insert(first.at_unix_ms);
        }
        if let Some(last) = parsed.events.last() {
            self.last_event_at_unix_ms = Some(last.at_unix_ms);
        }
        self.events += parsed.events.len();
        self.skipped_lines += parsed.skipped_lines;
        if parsed.title.is_some() {
            self.title = parsed.title;
        }
        if parsed.custom_title.is_some() {
            self.custom_title = parsed.custom_title;
        }
    }

    /// Reads `path` on from this transcript's checkpoint up to at least
    /// `length`, the size its stamp saw, one cursor window at a time; bytes
    /// written after that wait for the next listing, whose stamp moved.
    fn read_on(mut self, agent: Agent, path: &Path, length: u64) -> Result<Self, SessionError> {
        let mut cursor = ConversationCursor::restore(std::mem::take(&mut self.checkpoint));
        loop {
            let before = cursor.checkpoint().offset();
            self.add(cursor.read(agent, path)?);
            let after = cursor.checkpoint().offset();
            if !cursor.has_more() || after >= length || after == before {
                break;
            }
        }
        self.checkpoint = cursor.checkpoint();
        Ok(self)
    }
}

/// The listed facts of a Claude or Codex transcript, read on from `kept`,
/// what its last listing read, and where this read stopped, named by `id`. A
/// file past the size cap is answered from its size alone, so nothing of it is
/// kept.
pub(crate) fn list_transcript(
    agent: Agent,
    path: &Path,
    cwd: &Path,
    kept: Option<file_cache::Listed>,
    id: fn(&Path) -> String,
) -> file_cache::Listed {
    let metadata = crate::source::metadata(path).ok();
    let modified_unix_ms = metadata
        .as_ref()
        .and_then(|value| value.modified().ok())
        .and_then(system_time_ms)
        .unwrap_or_default();
    let read = match &metadata {
        None => Err("session_missing".to_owned()),
        Some(metadata) if metadata.len() > SESSION_READ_LIMIT_BYTES => {
            Err("session_too_large".to_owned())
        }
        Some(metadata) => kept
            .and_then(|(_, kept)| kept)
            .unwrap_or_default()
            .read_on(agent, path, metadata.len())
            .map_err(|error| format!("session_unreadable:{error}")),
    };
    let transcript = read.as_ref().ok();
    let session = ProjectSession {
        id: id(path),
        agent,
        locator: path.to_path_buf(),
        checkout_path: cwd.to_path_buf(),
        first_human_request: transcript.and_then(|read| read.first_human_request.clone()),
        started_at_unix_ms: transcript.and_then(|read| read.started_at_unix_ms),
        updated_at_unix_ms: transcript
            .and_then(|read| read.last_event_at_unix_ms)
            .unwrap_or(modified_unix_ms),
        title: transcript.and_then(|read| {
            read.custom_title
                .as_ref()
                .filter(|title| !title.trim().is_empty())
                .or(read.title.as_ref().filter(|title| !title.trim().is_empty()))
                .cloned()
        }),
        event_count: transcript.map_or(0, |read| read.events),
        availability: match &read {
            Ok(read) if read.events == 0 && read.skipped_lines > 0 => {
                SessionAvailability::Unavailable {
                    reason: "session_malformed".to_owned(),
                }
            }
            Ok(_) => SessionAvailability::Available,
            Err(reason) => SessionAvailability::Unavailable {
                reason: reason.clone(),
            },
        },
        stamp: None,
        account: AccountKey::Default,
    };
    (session, read.ok())
}

pub(crate) fn first_human(events: &[ConversationEvent]) -> Option<&str> {
    events
        .iter()
        .find(|event| event.kind == EventKind::Human)
        .map(|event| event.text.as_str())
}

pub(crate) fn compact_snippet(value: &str) -> String {
    let compact = value.split_whitespace().collect::<Vec<_>>().join(" ");
    compact.chars().take(160).collect()
}

/// Adds `refusal` to `refusals` unless it is there.
fn refuse_once(refusals: &mut Vec<SessionStoreRefusal>, refusal: SessionStoreRefusal) {
    if !refusals.contains(&refusal) {
        refusals.push(refusal);
    }
}

/// When the file at `path` last changed, in Unix milliseconds.
fn modified_ms(path: &Path) -> Option<u64> {
    crate::source::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(system_time_ms)
}

fn system_time_ms(value: SystemTime) -> Option<u64> {
    value
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn mixed_provider_catalog_folds_linked_worktrees_newest_first() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let project_root = root.path().join("project");
        fs::create_dir_all(home.join(".claude/projects/p")).unwrap();
        fs::create_dir_all(home.join(".codex/sessions/2026/09/21")).unwrap();
        fs::create_dir_all(&project_root).unwrap();
        let project = hide_project::resolve(&project_root, "local").unwrap();
        fs::write(
            home.join(".claude/projects/p/claude-1.jsonl"),
            format!("{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-09-21T01:00:00Z\",\"userType\":\"external\",\"promptId\":\"prompt-1\",\"message\":{{\"role\":\"user\",\"content\":\"alpha request\"}}}}\n", serde_json::to_string(&project_root).unwrap()),
        ).unwrap();
        fs::write(
            home.join(".codex/sessions/2026/09/21/rollout.jsonl"),
            format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"codex-1\",\"cwd\":{}}}}}\n{{\"type\":\"response_item\",\"timestamp\":\"2026-09-21T02:00:00Z\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"beta request\"}}]}}}}\n", serde_json::to_string(&project_root).unwrap()),
        ).unwrap();
        let catalog = SessionCatalog::new(&Accounts::new(&home), "local");
        let sessions = catalog.project_sessions(&project).unwrap().sessions;
        assert_eq!(
            sessions
                .iter()
                .map(|session| session.id.as_str())
                .collect::<Vec<_>>(),
            vec!["codex-1", "claude-1"]
        );
        assert_eq!(
            sessions[1].first_human_request.as_deref(),
            Some("alpha request")
        );
    }

    /// The folders agents worked in come from the walk the project's
    /// sessions read, once per agent and folder with its newest change, and
    /// leave out a session older than the window and a store that cannot be
    /// read without taking the others with it (PRD device-add-project D-10,
    /// D-11, B27).
    #[test]
    fn worked_folders_lists_each_agent_folder_once_within_the_window() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let (alpha, beta, old) = (
            root.path().join("alpha"),
            root.path().join("beta"),
            root.path().join("old"),
        );
        for folder in [&alpha, &beta, &old] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::create_dir_all(home.join(".claude/projects/p")).unwrap();
        fs::create_dir_all(home.join(".codex/sessions/2026/11/07")).unwrap();
        let claude = |name: &str, cwd: &Path| {
            let path = home.join(format!(".claude/projects/p/{name}.jsonl"));
            fs::write(
                &path,
                format!("{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-11-07T01:00:00Z\",\"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n", serde_json::to_string(cwd).unwrap()),
            )
            .unwrap();
            path
        };
        claude("one", &alpha);
        claude("two", &alpha);
        let stale = claude("three", &old);
        fs::write(
            home.join(".codex/sessions/2026/11/07/rollout.jsonl"),
            format!(
                "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"codex-1\",\"cwd\":{}}}}}\n",
                serde_json::to_string(&beta).unwrap()
            ),
        )
        .unwrap();
        // agy's conversation index, which lists the folders its sessions ran in.
        let index = home.join(".gemini/antigravity-cli/conversation_summaries.db");
        fs::create_dir_all(index.parent().unwrap()).unwrap();
        fs::write(&index, "not a database").unwrap();
        let now = SystemTime::now();
        let window = std::time::Duration::from_secs(30 * 24 * 60 * 60);
        fs::File::options()
            .write(true)
            .open(&stale)
            .unwrap()
            .set_modified(now - window - window)
            .unwrap();

        let since = system_time_ms(now - window).unwrap();
        let read = SessionCatalog::new(&Accounts::new(&home), "local")
            .worked_folders(since, far_deadline());
        let mut found = read
            .folders
            .iter()
            .map(|folder| (folder.agent, folder.cwd.clone()))
            .collect::<Vec<_>>();
        found.sort_by(|left, right| left.1.cmp(&right.1));
        assert_eq!(found, vec![(Agent::Claude, alpha), (Agent::Codex, beta)]);
        assert_eq!(
            read.refusals,
            vec![SessionStoreRefusal {
                agent: Agent::Antigravity,
                reason: "antigravity_db_unreadable".to_owned(),
            }]
        );
    }

    fn far_deadline() -> Instant {
        Instant::now() + std::time::Duration::from_secs(60)
    }

    fn codex_session(home: &Path, name: &str, cwd: &Path) -> PathBuf {
        let path = home.join(format!(".codex/sessions/2026/11/07/{name}.jsonl"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!(
                "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{name}\",\"cwd\":{}}}}}\n",
                serde_json::to_string(cwd).unwrap()
            ),
        )
        .unwrap();
        path
    }

    #[test]
    fn a_store_that_cannot_be_listed_is_refused_beside_the_folders_other_agents_found() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let beta = root.path().join("beta");
        fs::create_dir_all(&beta).unwrap();
        // Claude's store cannot be listed (here a file stands where its
        // folder should, which fails the same listing a folder without
        // read permission does, on every system and under any user).
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join(".claude/projects"), "").unwrap();
        codex_session(&home, "codex-1", &beta);
        // A Codex file that is no file cannot be read and is said, once.
        #[cfg(unix)]
        {
            let pipe = home.join(".codex/sessions/2026/11/07/pipe.jsonl");
            let name = std::ffi::CString::new(pipe.as_os_str().as_encoded_bytes()).unwrap();
            assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        }

        let catalog = SessionCatalog::new(&Accounts::new(&home), "local");
        let read = catalog.worked_folders(0, far_deadline());
        let found = read
            .folders
            .iter()
            .map(|folder| (folder.agent, folder.cwd.clone()))
            .collect::<Vec<_>>();
        assert_eq!(found, vec![(Agent::Codex, beta)]);
        let refused = read
            .refusals
            .iter()
            .map(|refusal| refusal.agent)
            .collect::<Vec<_>>();
        let mut expected = vec![Agent::Claude];
        if cfg!(unix) {
            expected.push(Agent::Codex);
        }
        assert_eq!(refused, expected);

        // A search whose deadline has passed reads nothing and says so for every agent.
        let late = catalog.worked_folders(0, Instant::now());
        assert!(late.folders.is_empty());
        assert!(late.refusals.iter().all(|refusal| refusal.reason == LATE));
        // Antigravity's index and Hermes's database are searched beside the
        // agents' files.
        assert_eq!(late.refusals.len(), Agent::supported().count());
    }

    /// A Claude session of `cwd` named `name`, written at `minute` past
    /// 01:00 on 2026-09-21 and last changed then.
    fn claude_session(home: &Path, name: &str, cwd: &Path, minute: u64) {
        let folder = home.join(".claude/projects/p");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{name}.jsonl"));
        fs::write(
            &path,
            format!(
                "{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-09-21T01:{minute:02}:00Z\",\"origin\":{{\"kind\":\"human\"}},\"message\":{{\"role\":\"user\",\"content\":\"{name} request\"}}}}\n",
                serde_json::to_string(cwd).unwrap()
            ),
        )
        .unwrap();
        let at = UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000 + minute * 60);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    #[test]
    fn a_claude_store_past_its_cap_gives_its_newest_folders_and_says_it_was_cut() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let folders = ["old", "mid", "new", "beta"].map(|name| root.path().join(name));
        for folder in &folders {
            fs::create_dir_all(folder).unwrap();
        }
        let [old, mid, new, beta] = folders;
        claude_session(&home, "old", &old, 1);
        claude_session(&home, "mid", &mid, 2);
        claude_session(&home, "new", &new, 3);
        codex_session(&home, "codex-1", &beta);

        let read = SessionCatalog::new(&Accounts::new(&home), "local")
            .with_limit(2)
            .worked_folders(0, far_deadline());
        let found = read
            .folders
            .iter()
            .map(|folder| (folder.agent, folder.cwd.clone()))
            .collect::<Vec<_>>();
        // Newest first: the Codex file was written now.
        assert_eq!(
            found,
            vec![
                (Agent::Codex, beta),
                (Agent::Claude, new),
                (Agent::Claude, mid),
            ]
        );
        assert_eq!(
            read.refusals,
            vec![SessionStoreRefusal {
                agent: Agent::Claude,
                reason: SESSIONS_CUT.to_owned(),
            }]
        );
    }

    #[test]
    fn a_second_folder_search_keeps_no_header_of_a_session_file_that_left() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let beta = root.path().join("beta");
        fs::create_dir_all(&beta).unwrap();
        // Claude's store can never be listed; Codex's is pruned all the same.
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join(".claude/projects"), "").unwrap();
        let first = codex_session(&home, "one", &beta);
        codex_session(&home, "two", &beta);
        let catalog = SessionCatalog::new(&Accounts::new(&home), "local");
        catalog.worked_folders(0, far_deadline());
        assert_eq!(crate::file_cache::kept(&home), (2, 0));

        fs::remove_file(first).unwrap();
        codex_session(&home, "three", &beta);
        catalog.worked_folders(0, far_deadline());
        assert_eq!(crate::file_cache::kept(&home), (2, 0));
    }

    #[test]
    fn claude_catalog_skips_a_malformed_line_before_the_cwd_record() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let project_root = root.path().join("project");
        let sessions_root = home.join(".claude/projects/p");
        fs::create_dir_all(&sessions_root).unwrap();
        fs::create_dir_all(&project_root).unwrap();
        let project = hide_project::resolve(&project_root, "local").unwrap();
        fs::write(
            sessions_root.join("claude-malformed.jsonl"),
            format!(
                "not-json\n{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-09-21T01:00:00Z\",\"origin\":{{\"kind\":\"human\"}},\"message\":{{\"content\":\"recover me\"}}}}\n",
                serde_json::to_string(&project_root).unwrap()
            ),
        )
        .unwrap();

        let sessions = SessionCatalog::new(&Accounts::new(&home), "local")
            .project_sessions(&project)
            .unwrap()
            .sessions;

        assert_eq!(sessions.len(), 1);
        assert_eq!(
            sessions[0].first_human_request.as_deref(),
            Some("recover me")
        );
    }

    #[test]
    fn a_store_past_its_cap_counts_session_files_and_answers_the_newest() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let project_root = root.path().join("project");
        let elsewhere = root.path().join("elsewhere");
        fs::create_dir_all(&project_root).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        let project = hide_project::resolve(&project_root, "local").unwrap();
        // Entries that are no session are walked, never counted.
        let other = home.join(".claude/projects/p/tool-results");
        fs::create_dir_all(&other).unwrap();
        for index in 0..30 {
            fs::write(other.join(format!("result-{index}.txt")), "").unwrap();
        }
        // The project's oldest and newest session around ten of another folder.
        claude_session(&home, "first", &project_root, 0);
        for minute in 1..=10 {
            claude_session(&home, &format!("other-{minute}"), &elsewhere, minute);
        }
        claude_session(&home, "last", &project_root, 11);

        let read = SessionCatalog::new(&Accounts::new(&home), "local")
            .with_limit(10)
            .project_sessions(&project)
            .unwrap();

        let ids = read
            .sessions
            .iter()
            .map(|session| session.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(ids, vec!["last"]);
        assert_eq!(
            read.refusals,
            vec![SessionStoreRefusal {
                agent: Agent::Claude,
                reason: SESSIONS_CUT.to_owned(),
            }]
        );
    }

    #[test]
    fn a_walk_past_its_bound_answers_what_it_found_and_says_it_was_cut() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let project_root = root.path().join("project");
        fs::create_dir_all(&project_root).unwrap();
        let project = hide_project::resolve(&project_root, "local").unwrap();
        claude_session(&home, "only", &project_root, 1);
        // A folder wide with other files, walked after the session's.
        let other = home.join(".claude/projects/q");
        fs::create_dir_all(&other).unwrap();
        for index in 0..30 {
            fs::write(other.join(format!("result-{index}.txt")), "").unwrap();
        }
        let catalog = SessionCatalog::new(&Accounts::new(&home), "local");

        let whole = catalog.project_sessions(&project).unwrap();
        assert!(whole.refusals.is_empty(), "{:?}", whole.refusals);

        let read = SessionCatalog::new(&Accounts::new(&home), "local")
            .with_walk_limit(3)
            .project_sessions(&project)
            .unwrap();
        assert_eq!(
            read.refusals,
            vec![SessionStoreRefusal {
                agent: Agent::Claude,
                reason: SESSIONS_CUT.to_owned(),
            }]
        );
        assert!(read.sessions.len() <= 1);
    }

    #[test]
    fn an_answer_past_the_cap_keeps_its_newest_sessions_and_a_row_saying_so() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let project_root = root.path().join("project");
        fs::create_dir_all(&project_root).unwrap();
        let project = hide_project::resolve(&project_root, "local").unwrap();
        for minute in 1..=12 {
            claude_session(&home, &format!("claude-{minute:02}"), &project_root, minute);
        }
        let limit = 11;

        let read = SessionCatalog::new(&Accounts::new(&home), "local")
            .with_limit(limit)
            .project_sessions(&project)
            .unwrap();

        assert!(read.sessions.len() + read.refusals.len() <= limit);
        let ids = read
            .sessions
            .iter()
            .map(|session| session.id.as_str())
            .collect::<Vec<_>>();
        // One row of the eleven says the store was cut, and seven are kept for
        // the agents a cut of the answer could name.
        assert_eq!(ids, vec!["claude-12", "claude-11", "claude-10"]);
        assert_eq!(
            read.refusals,
            vec![SessionStoreRefusal {
                agent: Agent::Claude,
                reason: SESSIONS_CUT.to_owned(),
            }]
        );
    }

    #[test]
    fn a_claude_transcript_keeps_its_facts_until_its_stamp_moves() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let project_root = root.path().join("project");
        let folder = home.join(".claude/projects/p");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&project_root).unwrap();
        let project = hide_project::resolve(&project_root, "local").unwrap();
        let file = folder.join("claude-cache.jsonl");
        let record = |content: &str| {
            format!(
                "{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-09-21T01:00:00Z\",\"userType\":\"external\",\"promptId\":\"prompt-1\",\"message\":{{\"role\":\"user\",\"content\":\"{content}\"}}}}\n",
                serde_json::to_string(&project_root).unwrap()
            )
        };
        fs::write(&file, record("alpha request")).unwrap();
        let modified = fs::metadata(&file).unwrap().modified().unwrap();
        let catalog = SessionCatalog::new(&Accounts::new(&home), "local");
        let first = catalog.project_sessions(&project).unwrap().sessions;
        assert_eq!(
            first[0].first_human_request.as_deref(),
            Some("alpha request")
        );

        // The same length and the same modification time keep the stamp, so
        // the transcript is not read again and its kept facts still answer.
        fs::write(&file, record("omega request")).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        let kept = catalog.project_sessions(&project).unwrap().sessions;
        assert_eq!(
            kept[0].first_human_request.as_deref(),
            Some("alpha request")
        );

        // An appended record moves the length, so the file is read again and
        // the new record is counted.
        let mut appended = fs::OpenOptions::new().append(true).open(&file).unwrap();
        std::io::Write::write_all(&mut appended, record("beta request").as_bytes()).unwrap();
        let grown = catalog.project_sessions(&project).unwrap().sessions;
        assert!(grown[0].event_count > first[0].event_count);
    }

    #[cfg(unix)]
    #[test]
    fn a_transcript_that_could_not_be_read_is_listed_once_it_can_be() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let project_root = root.path().join("project");
        fs::create_dir_all(home.join(".claude/projects/p")).unwrap();
        fs::create_dir_all(home.join(".codex/sessions/2026/09/21")).unwrap();
        fs::create_dir_all(&project_root).unwrap();
        let project = hide_project::resolve(&project_root, "local").unwrap();
        let cwd = serde_json::to_string(&project_root).unwrap();
        let claude = home.join(".claude/projects/p/claude-unreadable.jsonl");
        let codex = home.join(".codex/sessions/2026/09/21/rollout-unreadable.jsonl");
        fs::write(
            &claude,
            format!("{{\"type\":\"user\",\"cwd\":{cwd},\"timestamp\":\"2026-09-21T01:00:00Z\",\"userType\":\"external\",\"promptId\":\"prompt-1\",\"message\":{{\"role\":\"user\",\"content\":\"alpha request\"}}}}\n"),
        )
        .unwrap();
        fs::write(
            &codex,
            format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"codex-unreadable\",\"cwd\":{cwd}}}}}\n{{\"type\":\"response_item\",\"timestamp\":\"2026-09-21T02:00:00Z\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"beta request\"}}]}}}}\n"),
        )
        .unwrap();
        let catalog = SessionCatalog::new(&Accounts::new(&home), "local");
        let set_mode = |mode: u32| {
            for path in [&claude, &codex] {
                fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
            }
        };

        // Unreadable on this listing: nothing is listed, and nothing is kept.
        set_mode(0o000);
        let unreadable = catalog.project_sessions(&project).unwrap().sessions;
        assert!(unreadable.is_empty());
        assert_eq!(crate::file_cache::kept(&home), (0, 0));

        // Readable on the next: both transcripts are listed with their requests,
        // as a cold read answers them.
        set_mode(0o644);
        let readable = catalog.project_sessions(&project).unwrap().sessions;
        let mut requests = readable
            .iter()
            .map(|session| session.first_human_request.clone())
            .collect::<Vec<_>>();
        requests.sort();
        assert_eq!(
            requests,
            vec![
                Some("alpha request".to_owned()),
                Some("beta request".to_owned())
            ]
        );
    }

    /// A Claude Code session that opens with a pasted screenshot is listed
    /// by the cwd of a record after it; a Codex `session_meta`, the only
    /// record that names its cwd, over the record cap is a refusal row of
    /// the listing, not a session that silently goes missing.
    #[test]
    fn an_oversized_first_record_is_passed_over_or_refused_never_silently_dropped() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let project_root = root.path().join("project");
        fs::create_dir_all(home.join(".claude/projects/p")).unwrap();
        fs::create_dir_all(home.join(".codex/sessions/2026/09/21")).unwrap();
        fs::create_dir_all(&project_root).unwrap();
        let project = hide_project::resolve(&project_root, "local").unwrap();
        let cwd = serde_json::to_string(&project_root).unwrap();
        let screenshot = "A".repeat(2 * crate::SESSION_LINE_LIMIT_BYTES);
        fs::write(
            home.join(".claude/projects/p/claude-screenshot.jsonl"),
            format!(
                "{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"image\",\"source\":{{\"data\":\"{screenshot}\"}}}}]}}}}\n{{\"type\":\"user\",\"cwd\":{cwd},\"timestamp\":\"2026-09-21T01:00:00Z\",\"userType\":\"external\",\"promptId\":\"prompt-1\",\"message\":{{\"role\":\"user\",\"content\":\"alpha request\"}}}}\n"
            ),
        )
        .unwrap();
        // A session_meta past the record cap but within the naming cap is
        // read; one past the naming cap is refused for its size.
        let meta = |id: &str, instructions: &str| {
            format!(
                "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"cwd\":{cwd},\"instructions\":\"{instructions}\"}}}}\n"
            )
        };
        fs::write(
            home.join(".codex/sessions/2026/09/21/rollout-long-meta.jsonl"),
            meta("codex-long", &screenshot),
        )
        .unwrap();
        let naming = crate::source::facts::NAMING_RECORD_LIMIT_BYTES;
        fs::write(
            home.join(".codex/sessions/2026/09/21/rollout-huge-meta.jsonl"),
            meta("codex-huge", &"A".repeat(naming + 1)),
        )
        .unwrap();

        let listed = SessionCatalog::new(&Accounts::new(&home), "local")
            .project_sessions(&project)
            .unwrap();
        let mut agents = listed
            .sessions
            .iter()
            .map(|session| (session.agent.as_str(), session.id.as_str()))
            .collect::<Vec<_>>();
        agents.sort();
        assert_eq!(
            agents,
            [("claude", "claude-screenshot"), ("codex", "codex-long")]
        );
        assert_eq!(
            listed.refusals,
            vec![SessionStoreRefusal {
                agent: Agent::Codex,
                reason: format!("session_capacity:line_bytes:{naming}"),
            }]
        );
    }

    #[test]
    fn a_listing_forgets_the_facts_of_a_file_it_no_longer_finds() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let project_root = root.path().join("project");
        let folder = home.join(".claude/projects/p");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&project_root).unwrap();
        let project = hide_project::resolve(&project_root, "local").unwrap();
        let record = |content: &str| {
            format!(
                "{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-09-21T01:00:00Z\",\"userType\":\"external\",\"promptId\":\"prompt-1\",\"message\":{{\"role\":\"user\",\"content\":\"{content}\"}}}}\n",
                serde_json::to_string(&project_root).unwrap()
            )
        };
        let kept_file = folder.join("claude-kept.jsonl");
        let removed_file = folder.join("claude-removed.jsonl");
        fs::write(&kept_file, record("alpha request")).unwrap();
        fs::write(&removed_file, record("beta request")).unwrap();
        let catalog = SessionCatalog::new(&Accounts::new(&home), "local");
        assert_eq!(
            catalog.project_sessions(&project).unwrap().sessions.len(),
            2
        );
        assert_eq!(crate::file_cache::kept(&home), (2, 2));

        fs::remove_file(&removed_file).unwrap();
        let listed = catalog.project_sessions(&project).unwrap().sessions;
        assert_eq!(listed.len(), 1);
        assert_eq!(
            listed[0].first_human_request.as_deref(),
            Some("alpha request")
        );
        assert_eq!(crate::file_cache::kept(&home), (1, 1));
    }

    #[test]
    fn a_listing_forgets_a_pi_or_omp_session_whose_file_it_no_longer_finds() {
        for folders in [&crate::pi::PI_FOLDERS, &crate::pi::OMP_FOLDERS] {
            let agent = folders.agent;
            let root = tempdir().unwrap();
            // The walk names these files below the resolved home.
            let home = hide_platform::fs::identity::canonical(root.path()).unwrap();
            let checkout = home.join("project");
            fs::create_dir_all(&checkout).unwrap();
            let project = hide_project::resolve(&checkout, "local").unwrap();
            let accounts = Accounts::new(&home);
            let folder = (folders.folder)(accounts.root(agent).unwrap(), &home, &checkout).unwrap();
            fs::create_dir_all(&folder).unwrap();
            let file = |id: &str| {
                let path = folder.join(format!("{id}.jsonl"));
                let header = serde_json::json!({"type": "session", "version": 3, "id": id,
                    "timestamp": "2026-10-03T01:00:00.000Z", "cwd": checkout});
                let request = serde_json::json!({"type": "message", "id": "a1", "parentId": null,
                    "timestamp": "2026-10-03T01:00:01.000Z",
                    "message": {"role": "user", "content": [{"type": "text", "text": id}]}});
                fs::write(&path, format!("{header}\n{request}\n")).unwrap();
                path
            };
            file("kept");
            let removed = file("removed");
            let catalog = SessionCatalog::new(&accounts, "local");
            assert_eq!(
                catalog.project_sessions(&project).unwrap().sessions.len(),
                2
            );
            assert_eq!(crate::file_cache::kept(&home), (2, 2), "{agent:?}");

            fs::remove_file(&removed).unwrap();
            let listed = catalog.project_sessions(&project).unwrap().sessions;
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].id, "kept");
            assert_eq!(crate::file_cache::kept(&home), (1, 1), "{agent:?}");
        }
    }

    /// A home with one project, whose Claude and Codex transcripts a test
    /// writes and lists; a cold listing forgets what earlier ones kept.
    struct Transcripts {
        _root: tempfile::TempDir,
        home: PathBuf,
        cwd: String,
        project: ProjectIdentity,
    }

    const ONE_AM: u64 = 1_789_952_400_000;
    const HOUR: u64 = 3_600_000;

    impl Transcripts {
        fn new() -> Self {
            let root = tempdir().unwrap();
            let home = root.path().join("home");
            let project_root = root.path().join("project");
            fs::create_dir_all(home.join(".claude/projects/p")).unwrap();
            fs::create_dir_all(home.join(".codex/sessions/2026/09/21")).unwrap();
            fs::create_dir_all(&project_root).unwrap();
            let project = hide_project::resolve(&project_root, "local").unwrap();
            Self {
                cwd: serde_json::to_string(&project_root).unwrap(),
                _root: root,
                home,
                project,
            }
        }

        fn claude_file(&self) -> PathBuf {
            self.home.join(".claude/projects/p/claude-grows.jsonl")
        }

        fn codex_file(&self) -> PathBuf {
            self.home
                .join(".codex/sessions/2026/09/21/rollout-grows.jsonl")
        }

        /// A Claude Code record of the operator's (`user`) or the agent's,
        /// written at `hour` o'clock.
        fn claude(&self, role: &str, hour: u64, text: &str) -> String {
            format!(
                "{{\"type\":\"{role}\",\"cwd\":{},\"timestamp\":\"2026-09-21T0{hour}:00:00Z\",\"userType\":\"external\",\"promptId\":\"prompt-{hour}\",\"message\":{{\"role\":\"{role}\",\"content\":{}}}}}\n",
                self.cwd,
                serde_json::to_string(text).unwrap()
            )
        }

        fn codex_meta(&self) -> String {
            format!(
                "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"codex-grows\",\"cwd\":{}}}}}\n",
                self.cwd
            )
        }

        fn codex(&self, role: &str, hour: u64, text: &str) -> String {
            let kind = if role == "user" {
                "input_text"
            } else {
                "output_text"
            };
            format!(
                "{{\"type\":\"response_item\",\"timestamp\":\"2026-09-21T0{hour}:00:00Z\",\"payload\":{{\"type\":\"message\",\"role\":\"{role}\",\"content\":[{{\"type\":\"{kind}\",\"text\":{}}}]}}}}\n",
                serde_json::to_string(text).unwrap()
            )
        }

        fn append(path: &Path, text: &str) {
            let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
            std::io::Write::write_all(&mut file, text.as_bytes()).unwrap();
        }

        fn list(&self) -> Vec<ProjectSession> {
            SessionCatalog::new(&crate::Accounts::new(&self.home), "local")
                .project_sessions(&self.project)
                .unwrap()
                .sessions
        }

        /// The listing a process that never listed this home would make.
        fn cold(&self) -> Vec<ProjectSession> {
            file_cache::retain(&self.home, &HashSet::new());
            assert_eq!(file_cache::kept(&self.home), (0, 0));
            self.list()
        }

        /// The listing after a change, checked against a cold one.
        fn list_as_cold(&self) -> Vec<ProjectSession> {
            let warm = self.list();
            assert_eq!(warm, self.cold());
            warm
        }
    }

    /// What the Sessions list shows of one session: its request, how many
    /// events, its last activity and its title.
    type Shown<'a> = (Agent, Option<&'a str>, usize, u64, Option<&'a str>);

    fn shown(sessions: &[ProjectSession]) -> Vec<Shown<'_>> {
        sessions
            .iter()
            .map(|session| {
                (
                    session.agent,
                    session.first_human_request.as_deref(),
                    session.event_count,
                    session.updated_at_unix_ms,
                    session.title.as_deref(),
                )
            })
            .collect()
    }

    #[test]
    fn an_appended_transcript_lists_what_a_cold_read_lists() {
        let home = Transcripts::new();
        let (claude, codex) = (home.claude_file(), home.codex_file());
        fs::write(&claude, home.claude("user", 1, "alpha request")).unwrap();
        fs::write(
            &codex,
            home.codex_meta() + &home.codex("user", 2, "beta request"),
        )
        .unwrap();
        assert_eq!(
            shown(&home.list_as_cold()),
            vec![
                (Agent::Codex, Some("beta request"), 1, ONE_AM + HOUR, None),
                (Agent::Claude, Some("alpha request"), 1, ONE_AM, None),
            ]
        );

        Transcripts::append(
            &claude,
            &(home.claude("assistant", 3, "done")
                + "{\"type\":\"ai-title\",\"aiTitle\":\"Alpha work\"}\n"
                + &home.claude("user", 4, "gamma request")),
        );
        Transcripts::append(&codex, &home.codex("assistant", 3, "answered"));
        assert_eq!(
            shown(&home.list_as_cold()),
            vec![
                (
                    Agent::Claude,
                    Some("alpha request"),
                    3,
                    ONE_AM + 3 * HOUR,
                    Some("Alpha work")
                ),
                (
                    Agent::Codex,
                    Some("beta request"),
                    2,
                    ONE_AM + 2 * HOUR,
                    None
                ),
            ]
        );
    }

    #[test]
    fn a_shorter_or_replaced_transcript_is_listed_from_its_start() {
        let home = Transcripts::new();
        let claude = home.claude_file();
        fs::write(
            &claude,
            home.claude("user", 1, "alpha request") + &home.claude("user", 2, "beta request"),
        )
        .unwrap();
        assert_eq!(shown(&home.list())[0].2, 2);

        // Cut short in place: the same file, fewer bytes than were read.
        fs::write(&claude, home.claude("user", 3, "gamma")).unwrap();
        assert_eq!(
            shown(&home.list_as_cold()),
            vec![(Agent::Claude, Some("gamma"), 1, ONE_AM + 2 * HOUR, None)]
        );

        // Replaced by another file at the same path, longer than the first.
        let next = claude.with_extension("next");
        fs::write(
            &next,
            home.claude("user", 4, "delta request") + &home.claude("assistant", 4, "ok"),
        )
        .unwrap();
        fs::rename(&next, &claude).unwrap();
        assert_eq!(
            shown(&home.list_as_cold()),
            vec![(
                Agent::Claude,
                Some("delta request"),
                2,
                ONE_AM + 3 * HOUR,
                None
            )]
        );
    }

    #[test]
    fn a_transcript_replaced_by_one_of_the_same_size_is_listed_from_its_start() {
        let home = Transcripts::new();
        let claude = home.claude_file();
        fs::write(&claude, home.claude("user", 1, "alpha request")).unwrap();
        assert_eq!(shown(&home.list())[0].1, Some("alpha request"));

        // Another file renamed over it, byte for byte as long: only its
        // identity says it is not the file that was read.
        let next = claude.with_extension("next");
        fs::write(&next, home.claude("user", 1, "gamma request")).unwrap();
        assert_eq!(
            fs::metadata(&next).unwrap().len(),
            fs::metadata(&claude).unwrap().len()
        );
        fs::rename(&next, &claude).unwrap();
        assert_eq!(
            shown(&home.list_as_cold()),
            vec![(Agent::Claude, Some("gamma request"), 1, ONE_AM, None)]
        );
    }

    #[test]
    fn a_record_longer_than_one_read_window_is_read_past() {
        let home = Transcripts::new();
        let claude = home.claude_file();
        let long = home.claude(
            "assistant",
            2,
            &"x".repeat(crate::SESSION_INCREMENT_READ_LIMIT_BYTES as usize + 4096),
        );
        assert!(long.len() as u64 > crate::SESSION_INCREMENT_READ_LIMIT_BYTES);
        fs::write(&claude, home.claude("user", 1, "alpha request") + &long).unwrap();
        let listed = home.list_as_cold();
        assert_eq!(shown(&listed)[0].1, Some("alpha request"));

        // The record after it is read on from where the long one ended.
        Transcripts::append(&claude, &home.claude("user", 3, "beta request"));
        let grown = home.list_as_cold();
        assert_eq!(grown[0].event_count, listed[0].event_count + 1);
        assert_eq!(grown[0].updated_at_unix_ms, ONE_AM + 2 * HOUR);
    }

    #[test]
    fn a_record_appended_in_two_writes_is_counted_once_it_is_whole() {
        let home = Transcripts::new();
        let codex = home.codex_file();
        let record = home.codex("user", 2, "second request");
        let (head, tail) = record.split_at(record.len() / 2);
        fs::write(
            &codex,
            home.codex_meta() + &home.codex("user", 1, "first request") + head,
        )
        .unwrap();
        // The torn record is not a session event yet.
        assert_eq!(
            shown(&home.list_as_cold()),
            vec![(Agent::Codex, Some("first request"), 1, ONE_AM, None)]
        );

        Transcripts::append(&codex, tail);
        assert_eq!(
            shown(&home.list_as_cold()),
            vec![(Agent::Codex, Some("first request"), 2, ONE_AM + HOUR, None)]
        );
    }

    #[test]
    fn a_transcript_longer_than_one_read_window_is_listed_whole() {
        let home = Transcripts::new();
        let claude = home.claude_file();
        let filler = "x".repeat(1000);
        let records = (0..1500)
            .map(|_| home.claude("assistant", 2, &filler))
            .collect::<String>();
        assert!(records.len() as u64 > crate::SESSION_INCREMENT_READ_LIMIT_BYTES);
        fs::write(&claude, home.claude("user", 1, "alpha request") + &records).unwrap();
        assert_eq!(
            shown(&home.list_as_cold()),
            vec![(
                Agent::Claude,
                Some("alpha request"),
                1501,
                ONE_AM + HOUR,
                None
            )]
        );
        Transcripts::append(&claude, &records);
        assert_eq!(shown(&home.list_as_cold())[0].2, 3001);
    }

    #[test]
    fn an_appended_transcript_is_read_on_from_where_its_last_read_stopped() {
        let home = Transcripts::new();
        let claude = home.claude_file();
        let first = home.claude("user", 1, "alpha request");
        fs::write(&claude, &first).unwrap();
        assert_eq!(shown(&home.list())[0].1, Some("alpha request"));

        // Bytes already read are not read again: overwriting them in place,
        // which no agent does, changes nothing a continued listing shows,
        // while the record appended after them is counted.
        let mut file = fs::OpenOptions::new().write(true).open(&claude).unwrap();
        std::io::Write::write_all(&mut file, &vec![b'x'; first.len() - 1]).unwrap();
        drop(file);
        Transcripts::append(&claude, &home.claude("user", 2, "beta request"));
        assert_eq!(
            shown(&home.list()),
            vec![(Agent::Claude, Some("alpha request"), 2, ONE_AM + HOUR, None)]
        );
    }
}
