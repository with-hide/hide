//! `links.sqlite3`: the link record's one file (D-22, D-39).
//!
//! Nodes are projects, repositories, pull requests, worktrees and sessions;
//! edges carry their source and their first and last time. Every write is an
//! upsert on a natural key, so a file read twice, a backfill run again or a
//! restart converge on the same rows (B37). Only the link worker writes;
//! panels and `hide links` open it read-only.

use super::pr_cache::{PrCache, SummaryLine};
use super::{
    CREATED_AFTER_MS, CREATED_BEFORE_MS, DAY_MS, FileState, IssueSource, LinkedIssue, LinkedParent,
    LinkedSession, MADE_BEFORE_MS, OPEN_EXCEPTION_MS, PANEL_SESSION_LIMIT, PaneFact, ParentFact,
    ProjectFacts, ProjectLinkSummary, ReviewFact, SESSION_NAMED_LIMIT, SESSION_PR_LIMIT,
    STORE_PAGE_LIMIT, SUMMARY_SESSION_LIMIT, SessionPrChip, SessionRole, WorktreeFact, within,
};
use crate::links::ledger::SessionIdentity;
use hide_session::ConversationCheckpoint;
use hide_session::links::ReadAnswer;
use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[path = "ledger_store.rs"]
mod ledger;
#[path = "session_store.rs"]
mod session_reads;
pub(crate) use ledger::{goal_command, main_flow};
pub use session_reads::{ListedSession, MainFlow, SessionFile, SessionPage, named_by_goal};

const SCHEMA_VERSION: i64 = 20;

const SCHEMA: &str = "
CREATE TABLE projects(key TEXT PRIMARY KEY, device TEXT NOT NULL, root TEXT NOT NULL,
    repo TEXT, name TEXT, seen_at INTEGER NOT NULL);
CREATE TABLE repo_names(name TEXT PRIMARY KEY, repo TEXT NOT NULL);
CREATE TABLE prs(repo TEXT NOT NULL, number INTEGER NOT NULL, project TEXT NOT NULL,
    branch TEXT NOT NULL, title TEXT NOT NULL, url TEXT NOT NULL, created_at INTEGER,
    closed_at INTEGER, merged_at INTEGER, seen_at INTEGER NOT NULL, PRIMARY KEY(repo, number));
CREATE INDEX prs_project ON prs(project, number);
CREATE INDEX prs_branch ON prs(repo, branch);
CREATE TABLE pr_issues(repo TEXT NOT NULL, number INTEGER NOT NULL, issue TEXT NOT NULL,
    source TEXT NOT NULL, start_at INTEGER NOT NULL, end_at INTEGER,
    PRIMARY KEY(repo, number, issue, source));
CREATE INDEX pr_issues_issue ON pr_issues(issue);
CREATE TABLE worktrees(project TEXT NOT NULL, path TEXT NOT NULL, branch TEXT NOT NULL,
    first_seen INTEGER NOT NULL, last_seen INTEGER NOT NULL, PRIMARY KEY(project, path, branch));
CREATE TABLE sessions(device TEXT NOT NULL, agent TEXT NOT NULL, id TEXT NOT NULL, path TEXT,
    cwd TEXT, interactive INTEGER, started_at INTEGER, ended_at INTEGER, first_parent_uuid TEXT,
    last_uuid TEXT, continues TEXT, forked_from TEXT, last_request TEXT, last_request_at INTEGER,
    file_gone INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(device, agent, id));
CREATE INDEX sessions_last_uuid ON sessions(device, agent, last_uuid);
CREATE INDEX sessions_path ON sessions(device, path);
CREATE TABLE session_branches(device TEXT NOT NULL, agent TEXT NOT NULL, id TEXT NOT NULL,
    file TEXT NOT NULL, branch TEXT NOT NULL, first_at INTEGER NOT NULL, last_at INTEGER NOT NULL,
    last_request TEXT, last_request_at INTEGER,
    PRIMARY KEY(device, agent, id, file, branch, first_at));
CREATE INDEX session_branches_branch ON session_branches(branch, last_at);
CREATE TABLE session_prs(device TEXT NOT NULL, agent TEXT NOT NULL, id TEXT NOT NULL,
    file TEXT NOT NULL, repo_name TEXT NOT NULL, number INTEGER NOT NULL, at INTEGER NOT NULL,
    request TEXT, PRIMARY KEY(device, agent, id, repo_name, number));
CREATE INDEX session_prs_pr ON session_prs(repo_name, number);
CREATE TABLE session_parents(device TEXT NOT NULL, agent TEXT NOT NULL, id TEXT NOT NULL,
    parent_agent TEXT NOT NULL, parent_id TEXT NOT NULL, parent_name TEXT NOT NULL,
    PRIMARY KEY(device, agent, id));
CREATE TABLE cursors(device TEXT NOT NULL, path TEXT NOT NULL, agent TEXT NOT NULL,
    stamp TEXT NOT NULL, checkpoint TEXT, session TEXT, last_branch TEXT,
    subagent INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(device, path));
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

/// A session joined to a pull request: its role, its request, and whether
/// it worked on the pull request's branch rather than only printing it.
type Member = (SessionRow, SessionRole, Option<String>, bool);

/// The file `pane` in `session_branches`: a span a Hide pane's place said.
const PANE_FILE: &str = "pane";

/// How the store came to be open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opened {
    Fresh,
    Existing,
    /// The file failed its integrity check and was set aside as
    /// `links.sqlite3.corrupt`; this one is new and fills again (B38).
    Rebuilt,
}

pub struct LinkStore {
    connection: Connection,
    issue_capacity: RefCell<CapacityCrossings>,
    /// Whether the store reported that a write found it full with nothing
    /// left to drop; cleared by the next write that fits, so a store that
    /// stays full logs one line, not one per write.
    full_reported: bool,
    /// What the worker last said is in use, which making room never drops.
    in_use: InUse,
    /// Whether making room removed sessions since the worker last took it:
    /// their projects' summaries no longer hold.
    evicted: bool,
}

/// The sessions in use that making room never drops, as the worker last
/// handed them. `None` is not handed yet in this process; until both are,
/// every session a pane ever carried is kept instead (an archive's members
/// were carried by panes too).
#[derive(Clone, Debug, Default)]
pub struct InUse {
    /// The sessions Hide panes carry now.
    pub carried: Option<std::sync::Arc<Vec<PaneFact>>>,
    /// The sessions a session archive record still holds.
    pub archived: Option<std::sync::Arc<ArchiveFacts>>,
}

/// What the session archive tells the link record: the closed members its
/// retention answers for, and every member a record still holds, in any
/// phase, which making room keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArchiveFacts {
    pub retention: Vec<ArchivedSession>,
    pub held: Vec<SessionIdentity>,
}

/// A session's pull request lines (`LinkStore::pr_reach`).
#[derive(Default)]
struct PrReach {
    open: bool,
    latest_end: Option<u64>,
}

/// The code of a write that found the file at its page cap.
const STORE_FULL: &str = "links_store_full";

/// How many sessions one step of making room drops before it measures again.
const ROOM_BATCH: usize = 64;

/// The keys whose capacity diagnostic is already reported. A key enters once
/// when its count crosses the cap and leaves when it falls back under, so a
/// steady over-cap state logs one line, not one per call.
#[derive(Default)]
pub(super) struct CapacityCrossings(BTreeSet<String>);

impl CapacityCrossings {
    /// True only on the crossing, the first call while `key` is over its cap.
    pub(super) fn enter(&mut self, key: &str) -> bool {
        self.0.insert(key.to_owned())
    }

    /// Clears `key` once its count is back under the cap.
    pub(super) fn leave(&mut self, key: &str) {
        self.0.remove(key);
    }

    /// Keeps only the keys the runtime still publishes, so a project that is
    /// dropped from publishing loses its state and is reported when it returns.
    pub(super) fn keep(&mut self, current: &BTreeSet<&str>) {
        self.0.retain(|key| current.contains(key.as_str()));
    }
}

enum OpenFailure {
    Corrupt,
    Newer,
    Failed(String),
}

/// A failure's code: what a caller words or logs, never a path or content.
pub fn code(error: &rusqlite::Error) -> &'static str {
    match error.sqlite_error_code() {
        Some(ErrorCode::DiskFull) => STORE_FULL,
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => "links_store_busy",
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => "links_store_corrupt",
        _ => "links_store_failed",
    }
}

fn failed(error: rusqlite::Error) -> String {
    code(&error).to_owned()
}

/// A device move's failure, worded with what it moved, except a full file:
/// that one keeps its code, so the move makes room and runs again.
fn moving(error: rusqlite::Error, what: &str) -> String {
    match code(&error) {
        STORE_FULL => STORE_FULL.to_owned(),
        _ => format!("{what} failed: {error}"),
    }
}

fn classify(error: rusqlite::Error) -> OpenFailure {
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => OpenFailure::Corrupt,
        _ => OpenFailure::Failed(code(&error).to_owned()),
    }
}

/// Where a corrupt file is set aside; one copy, the newest.
pub fn corrupt_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".corrupt");
    path.with_file_name(name)
}

/// A path spelled for an SQLite `file:` URI: everything but unreserved
/// characters and `/` escaped.
fn uri_path(path: &Path) -> String {
    const ESCAPED: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'/')
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');
    percent_encoding::utf8_percent_encode(&path.to_string_lossy(), ESCAPED).to_string()
}

fn sidecars(path: &Path) -> [PathBuf; 2] {
    ["-wal", "-shm"].map(|suffix| {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        path.with_file_name(name)
    })
}

/// Which of the asked paths the store's own node still holds.
pub type FilesPresent<'a> = dyn FnMut(&[String]) -> Result<BTreeSet<String>, String> + 'a;

/// Which of the asked paths this machine's node still holds, asked without
/// changing anything.
pub type FilesHeld<'a> = dyn Fn(&[String]) -> Result<BTreeSet<String>, String> + 'a;

/// This machine's device id and how to ask its node which session files it
/// still holds, for the reads that show a session's file state.
#[derive(Clone, Copy)]
pub struct LocalFiles<'a> {
    pub device: &'a str,
    pub present: &'a FilesHeld<'a>,
}

/// Whether a session row's path names a file its device can be asked about:
/// an absolute path, in either system's spelling. Builds before 1.3.0
/// recorded an OpenCode session, which lived in OpenCode's database, as
/// `opencode/<id>`, which names none.
fn names_file(path: &str) -> bool {
    hide_platform::path::is_wire_absolute(&path.replace('\\', "/"))
}

impl LinkStore {
    /// Moves whenever a row of the file changes, through this connection or
    /// another, so a reader can tell that an answer it derived still stands.
    pub fn revision(&self) -> Result<(u64, i64), String> {
        let version = self
            .connection
            .query_row("PRAGMA data_version", [], |row| row.get(0))
            .map_err(failed)?;
        Ok((self.connection.total_changes(), version))
    }

    /// Opens the writer's connection, making the file private when it is
    /// new. A file that fails its integrity check is set aside once and made
    /// again; a file of a newer schema is refused and left as it is.
    pub fn open(path: &Path) -> Result<(Self, Opened), String> {
        let existed = path.exists();
        match Self::open_writer(path) {
            Ok(store) => Ok((
                store,
                if existed {
                    Opened::Existing
                } else {
                    Opened::Fresh
                },
            )),
            Err(OpenFailure::Newer) => Err("links_store_newer".to_owned()),
            Err(OpenFailure::Failed(code)) => Err(code),
            Err(OpenFailure::Corrupt) => {
                std::fs::rename(path, corrupt_path(path))
                    .map_err(|_| "links_store_set_aside_failed".to_owned())?;
                for sidecar in sidecars(path) {
                    let _ = std::fs::remove_file(sidecar);
                }
                match Self::open_writer(path) {
                    Ok(store) => Ok((store, Opened::Rebuilt)),
                    Err(OpenFailure::Failed(code)) => Err(code),
                    Err(_) => Err("links_store_corrupt".to_owned()),
                }
            }
        }
    }

    fn open_writer(path: &Path) -> Result<Self, OpenFailure> {
        hide_platform::fs::private::open_or_create_file(path)
            .map_err(|_| OpenFailure::Failed("links_store_unavailable".to_owned()))?;
        let connection = Connection::open(path).map_err(classify)?;
        connection
            .busy_timeout(Duration::from_secs(2))
            .map_err(classify)?;
        connection
            .execute_batch(&format!(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA secure_delete=ON; \
                 PRAGMA max_page_count={STORE_PAGE_LIMIT};"
            ))
            .map_err(classify)?;
        let check: String = connection
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(classify)?;
        if check != "ok" {
            return Err(OpenFailure::Corrupt);
        }
        migrate(&connection)?;
        // Observations before a stopped writer cannot prove which connection
        // an unobserved historical session started under.
        connection
            .execute("DELETE FROM ledger_project_connections", [])
            .map_err(classify)?;
        Ok(Self {
            connection,
            issue_capacity: RefCell::default(),
            full_reported: false,
            in_use: InUse::default(),
            evicted: false,
        })
    }

    /// A reader's connection: the panel and `hide links` never write.
    pub fn open_read_only(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Err("links_store_missing".to_owned());
        }
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(failed)?;
        connection
            .busy_timeout(Duration::from_millis(500))
            .map_err(failed)?;
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(failed)?;
        if version != SCHEMA_VERSION {
            return Err("links_store_unavailable".to_owned());
        }
        Ok(Self {
            connection,
            issue_capacity: RefCell::default(),
            full_reported: false,
            in_use: InUse::default(),
            evicted: false,
        })
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>, String> {
        self.connection
            .query_row("SELECT value FROM meta WHERE key=?1", [key], |row| {
                row.get(0)
            })
            .optional()
            .map_err(failed)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        self.connection
            .execute(
                "INSERT INTO meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                [key, value],
            )
            .map(|_| ())
            .map_err(failed)
    }

    pub fn delete_meta(&self, key: &str) -> Result<(), String> {
        self.connection
            .execute("DELETE FROM meta WHERE key=?1", [key])
            .map(|_| ())
            .map_err(failed)
    }

    /// Whether any row still names `device` (PRD core-host-node B2).
    pub fn has_device(&self, device: &str) -> Result<bool, String> {
        self.connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE device=?1) \
                 OR EXISTS(SELECT 1 FROM sessions WHERE device=?1) \
                 OR EXISTS(SELECT 1 FROM cursors WHERE device=?1) \
                 OR EXISTS(SELECT 1 FROM session_parents WHERE parent_device=?1)",
                [device],
                |row| row.get(0),
            )
            .map_err(failed)
    }

    /// A consistent copy of the whole file at `destination`, which must not
    /// exist yet; the writer runs in WAL mode, so the main file alone may
    /// miss committed rows.
    pub fn copy_to(&self, destination: &Path) -> Result<(), String> {
        let destination = destination.to_str().ok_or("links_copy_path_not_utf8")?;
        self.connection
            .execute("VACUUM INTO ?1", [destination])
            .map(|_| ())
            .map_err(failed)
    }

    /// Moves every row of device `from` to `to` in one transaction: each
    /// table's `device` column and each project key, a digest of device and
    /// root (PRD core-host-node B2). A row the move would land on fails the
    /// whole move. Returns how many projects moved.
    pub fn convert_device(&mut self, from: &str, to: &str) -> Result<usize, String> {
        self.with_room(|store| store.try_convert_device(from, to))
    }

    fn try_convert_device(&mut self, from: &str, to: &str) -> Result<usize, String> {
        let tx = self.connection.transaction().map_err(failed)?;
        let projects = {
            let mut statement = tx
                .prepare("SELECT key, root FROM projects WHERE device=?1")
                .map_err(failed)?;
            statement
                .query_map([from], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(failed)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(failed)?
        };
        for (old, root) in &projects {
            let new = hide_project::project_id(to, Path::new(root));
            tx.execute(
                "UPDATE projects SET key=?1, device=?2 WHERE key=?3",
                params![new, to, old],
            )
            .map_err(|error| moving(error, &format!("moving project {old} to {new}")))?;
            for table in ["prs", "worktrees", "ledger_project_connections"] {
                tx.execute(
                    &format!("UPDATE {table} SET project=?1 WHERE project=?2"),
                    params![new, old],
                )
                .map_err(|error| moving(error, &format!("moving {table} of {old} to {new}")))?;
            }
        }
        // Every other table that names a device, read from the schema so a
        // table added later cannot keep the old name.
        let tables = {
            let mut statement = tx
                .prepare(
                    "SELECT m.name FROM sqlite_master m WHERE m.type='table' \
                     AND m.name!='projects' AND EXISTS(SELECT 1 FROM \
                     pragma_table_info(m.name) c WHERE c.name='device')",
                )
                .map_err(failed)?;
            statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(failed)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(failed)?
        };
        for table in tables {
            tx.execute(
                &format!("UPDATE \"{table}\" SET device=?1 WHERE device=?2"),
                [to, from],
            )
            .map_err(|error| moving(error, &format!("moving {table} to {to}")))?;
        }
        tx.execute(
            "UPDATE session_parents SET parent_device=?1 WHERE parent_device=?2",
            [to, from],
        )
        .map_err(|_| "links_parent_device_move_failed".to_owned())?;
        tx.commit().map_err(failed)?;
        Ok(projects.len())
    }

    /// Records that each `(old, new)` project id is now `new`, for the
    /// retention the old session search file names under `old`. An alias
    /// that pointed at `old` follows it to `new`. Answers how many aliases
    /// changed; ids already recorded count none.
    pub fn alias_retention(&mut self, pairs: &[(String, String)]) -> Result<usize, String> {
        self.with_room(|store| store.try_alias_retention(pairs))
    }

    /// Whether [`Self::alias_retention`] of `pairs` would change a row: an
    /// alias points at an old id, or an old id is not yet recorded as its
    /// new one.
    pub fn retention_pending(&self, pairs: &[(String, String)]) -> Result<bool, String> {
        for (old, new) in pairs.iter().filter(|(old, new)| old != new) {
            let pending: bool = self
                .connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM retention_aliases WHERE new=?1) \
                     OR NOT EXISTS(SELECT 1 FROM retention_aliases WHERE old=?1 AND new=?2)",
                    [old, new],
                    |row| row.get(0),
                )
                .map_err(failed)?;
            if pending {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn try_alias_retention(&mut self, pairs: &[(String, String)]) -> Result<usize, String> {
        let tx = self.connection.transaction().map_err(failed)?;
        let mut moved = 0;
        for (old, new) in pairs.iter().filter(|(old, new)| old != new) {
            moved += tx
                .execute(
                    "UPDATE retention_aliases SET new=?2 WHERE new=?1",
                    [old, new],
                )
                .map_err(failed)?;
            // A second conversion of the same ids changes nothing.
            moved += tx
                .execute(
                    "INSERT INTO retention_aliases(old, new) VALUES(?1, ?2) \
                     ON CONFLICT(old) DO UPDATE SET new=excluded.new \
                     WHERE new != excluded.new",
                    [old, new],
                )
                .map_err(failed)?;
        }
        tx.commit().map_err(failed)?;
        Ok(moved)
    }

    /// Each project's Copied history days, read from the old session search
    /// file's `policy` through a read-only ATTACH (D-22, D-20); a project
    /// with no row keeps the default. The file is only ever read: no file,
    /// or a file without the table, is no policy. A row under an id a
    /// conversion or a move replaced (`retention_aliases`) is that project's
    /// under its new id, unless the new id has a row of its own.
    pub fn policies(&self, search: &Path) -> Result<HashMap<String, u16>, String> {
        if !search.is_file() {
            return Ok(HashMap::new());
        }
        let uri = format!("file:{}?mode=ro", uri_path(search));
        self.connection
            .execute("ATTACH DATABASE ?1 AS search", [uri])
            .map_err(|_| "links_policy_unreadable".to_owned())?;
        let read = (|| {
            let has_table: bool = self.connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM search.sqlite_master \
                 WHERE type='table' AND name='policy')",
                [],
                |row| row.get(0),
            )?;
            if !has_table {
                return Ok(Vec::new());
            }
            let mut statement = self
                .connection
                .prepare("SELECT project, days FROM search.policy")?;
            let rows = statement
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, rusqlite::Error>(rows)
        })();
        let detached = self.connection.execute("DETACH DATABASE search", []);
        let rows = read.map_err(|_| "links_policy_unreadable".to_owned())?;
        detached.map_err(failed)?;
        let aliases: HashMap<String, String> = {
            let mut statement = self
                .connection
                .prepare("SELECT old, new FROM retention_aliases")
                .map_err(failed)?;
            statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(failed)?
                .collect::<Result<_, _>>()
                .map_err(failed)?
        };
        let days = |days: i64| u16::try_from(days).unwrap_or(u16::MAX);
        let mut policies: HashMap<String, u16> = rows
            .iter()
            .map(|(project, value)| (project.clone(), days(*value)))
            .collect();
        for (project, value) in &rows {
            if let Some(new) = aliases.get(project) {
                policies.entry(new.clone()).or_insert(days(*value));
            }
        }
        Ok(policies)
    }

    /// A project as the runtime knows it now: its repository, worktrees, and
    /// the pull requests GitHub answered with their issues (D-27, D-35).
    pub fn apply_project(&mut self, project: &ProjectFacts, now: u64) -> Result<(), String> {
        self.with_room(|store| store.try_apply_project(project, now))
    }

    fn try_apply_project(&mut self, project: &ProjectFacts, now: u64) -> Result<(), String> {
        let tx = self.connection.transaction().map_err(failed)?;
        let repo = match project.repository.as_deref() {
            Some(name) => Some(name_repo(&tx, name, project.repository_id.as_deref())?),
            None => None,
        };
        tx.execute(
            "INSERT INTO projects VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(key) DO UPDATE SET \
             root=excluded.root, repo=COALESCE(excluded.repo, projects.repo), \
             name=COALESCE(excluded.name, projects.name), seen_at=excluded.seen_at",
            params![
                project.key,
                project.device_id,
                project.root,
                repo,
                project.repository.as_deref().map(str::to_ascii_lowercase),
                now as i64
            ],
        )
        .map_err(failed)?;
        // A repository observation can prove ownership only for sessions
        // started after that connection was known. A later historical file
        // must not inherit today's repository from its cwd.
        tx.execute("INSERT INTO ledger_project_connections(project,repository,since_at,epoch) VALUES(?1,?2,?3,?4) ON CONFLICT(project) DO UPDATE SET since_at=CASE WHEN repository IS NOT excluded.repository OR epoch!=excluded.epoch THEN excluded.since_at ELSE since_at END,repository=excluded.repository,epoch=excluded.epoch",
            params![project.key,project.repository.as_deref().map(str::to_ascii_lowercase),now as i64,project.connection_epoch as i64]).map_err(failed)?;
        for worktree in &project.worktrees {
            let Some(branch) = worktree.branch.as_deref() else {
                continue;
            };
            tx.execute(
                "INSERT INTO worktrees VALUES(?1,?2,?3,?4,?4) ON CONFLICT(project,path,branch) \
                 DO UPDATE SET last_seen=excluded.last_seen",
                params![project.key, worktree.path, branch, now as i64],
            )
            .map_err(failed)?;
        }
        if project.prs_read {
            for pr in &project.prs {
                let repo = repo_of_name(&tx, &pr.repository)?;
                tx.execute(
                    "INSERT INTO prs VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) \
                     ON CONFLICT(repo,number) DO UPDATE SET project=excluded.project, \
                     branch=excluded.branch, title=excluded.title, url=excluded.url, \
                     created_at=COALESCE(excluded.created_at, prs.created_at), \
                     closed_at=excluded.closed_at, merged_at=excluded.merged_at, \
                     seen_at=excluded.seen_at",
                    params![
                        repo,
                        pr.number as i64,
                        project.key,
                        pr.branch,
                        pr.title,
                        pr.url,
                        pr.created_at.map(|at| at as i64),
                        pr.closed_at.map(|at| at as i64),
                        pr.merged_at.map(|at| at as i64),
                        now as i64,
                    ],
                )
                .map_err(failed)?;
                for source in [IssueSource::Closes, IssueSource::Hide] {
                    if source == IssueSource::Hide && !pr.hide_issue_known {
                        continue;
                    }
                    let current = pr
                        .issues
                        .iter()
                        .filter(|(_, from)| *from == source)
                        .map(|(key, _)| super::issue_key(key))
                        .collect::<BTreeSet<_>>();
                    // The source says the link is gone: close it at this
                    // pass, never delete it (B27).
                    let open = issues_open(&tx, &repo, pr.number, source)?;
                    for issue in open.iter().filter(|issue| !current.contains(*issue)) {
                        tx.execute(
                            "UPDATE pr_issues SET end_at=?5 WHERE repo=?1 AND number=?2 \
                             AND issue=?3 AND source=?4",
                            params![repo, pr.number as i64, issue, source.as_str(), now as i64],
                        )
                        .map_err(failed)?;
                    }
                    for issue in current {
                        tx.execute(
                            "INSERT INTO pr_issues VALUES(?1,?2,?3,?4,?5,NULL) \
                             ON CONFLICT(repo,number,issue,source) DO UPDATE SET end_at=NULL",
                            params![repo, pr.number as i64, issue, source.as_str(), now as i64],
                        )
                        .map_err(failed)?;
                    }
                }
            }
        }
        ledger::apply_output_facts(&tx, &project.outputs)?;
        tx.commit().map_err(failed)
    }

    /// The stamps of the files already read on a device, so a listing reads
    /// only what changed since.
    pub fn stamps(&self, device: &str) -> Result<HashMap<String, String>, String> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT path, stamp FROM cursors WHERE device=?1")
            .map_err(failed)?;
        statement
            .query_map([device], |row| Ok((row.get(0)?, row.get(1)?)))
            .and_then(Iterator::collect)
            .map_err(failed)
    }

    /// The session a file's cursor names, a subagent's file naming the
    /// session it adds to; `None` before a read named one.
    pub(super) fn file_session(
        &self,
        device: &str,
        path: &str,
    ) -> Result<Option<SessionIdentity>, String> {
        self.connection
            .query_row(
                "SELECT agent, session FROM cursors WHERE device=?1 AND path=?2 \
                 AND session IS NOT NULL",
                [device, path],
                |row| {
                    Ok(SessionIdentity {
                        device_id: device.to_owned(),
                        agent: row.get(0)?,
                        session_id: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(failed)
    }

    /// Where the last read of a file stopped.
    pub fn checkpoint(
        &self,
        device: &str,
        path: &str,
    ) -> Result<Option<ConversationCheckpoint>, String> {
        let stored: Option<Option<String>> = self
            .connection
            .query_row(
                "SELECT checkpoint FROM cursors WHERE device=?1 AND path=?2",
                [device, path],
                |row| row.get(0),
            )
            .optional()
            .map_err(failed)?;
        Ok(stored
            .flatten()
            .and_then(|json| serde_json::from_str(&json).ok()))
    }

    /// One file's read: its facts join the session it names, and the cursor
    /// moves to where the read stopped. `stamp` is recorded only once the
    /// file has been read to its end, so a partly read file is read again.
    #[cfg(test)]
    pub fn apply_answer(
        &mut self,
        device: &str,
        answer: &ReadAnswer,
        stamp: &str,
    ) -> Result<(), String> {
        self.apply_answer_observed(device, answer, stamp, Some(u64::MAX))
    }

    /// Only a current project observation may certify a native birth, and
    /// that birth must precede the node read that witnessed it.
    pub fn apply_answer_observed(
        &mut self,
        device: &str,
        answer: &ReadAnswer,
        stamp: &str,
        origin_before: Option<u64>,
    ) -> Result<(), String> {
        self.with_room(|store| store.try_apply_answer(device, answer, stamp, origin_before))
    }

    fn try_apply_answer(
        &mut self,
        device: &str,
        answer: &ReadAnswer,
        stamp: &str,
        origin_before: Option<u64>,
    ) -> Result<(), String> {
        // Takes the write lock at the start: a deferred transaction that reads
        // and then writes after another connection committed fails busy at once,
        // without the busy timeout, where this one waits for that writer.
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(failed)?;
        let path = answer.path.as_str();
        if let Some(error) = answer.error.as_deref() {
            if error == "session_file_missing" {
                tx.execute(
                    "UPDATE sessions SET file_gone=1 WHERE device=?1 AND path=?2",
                    [device, path],
                )
                .map_err(failed)?;
                tx.execute(
                    "DELETE FROM cursors WHERE device=?1 AND path=?2",
                    [device, path],
                )
                .map_err(failed)?;
            } else {
                // Recorded as read, so the same failure is not retried until
                // the file changes; the worker logs the code.
                tx.execute(
                    "INSERT INTO cursors(device,path,agent,stamp) VALUES(?1,?2,?3,?4) \
                     ON CONFLICT(device,path) DO UPDATE SET stamp=excluded.stamp",
                    params![device, path, answer.agent.as_str(), stamp],
                )
                .map_err(failed)?;
            }
            return tx.commit().map_err(failed);
        }
        let previous: Option<CursorRow> = tx
            .query_row(
                "SELECT checkpoint, last_branch, session, subagent FROM cursors \
                 WHERE device=?1 AND path=?2",
                [device, path],
                |row| {
                    Ok(CursorRow {
                        checkpoint: row.get(0)?,
                        last_branch: row.get(1)?,
                        session: row.get(2)?,
                        subagent: row.get::<_, i64>(3)? != 0,
                    })
                },
            )
            .optional()
            .map_err(failed)?;
        let named_before = previous.as_ref().and_then(|row| row.session.clone());
        let continuing = !answer.rescanned
            && previous
                .as_ref()
                .is_some_and(|row| row.checkpoint.is_some());
        if !continuing {
            // Read from the start: what this file said before is said again.
            tx.execute(
                "DELETE FROM session_branches WHERE device=?1 AND file=?2",
                [device, path],
            )
            .map_err(failed)?;
            tx.execute(
                "DELETE FROM session_prs WHERE device=?1 AND file=?2",
                [device, path],
            )
            .map_err(failed)?;
            tx.execute(
                "DELETE FROM session_named_prs WHERE device=?1 AND file=?2",
                [device, path],
            )
            .map_err(failed)?;
        }
        let seen_session = previous.as_ref().and_then(|row| row.session.clone());
        let previous = previous.filter(|_| continuing);
        // A Codex file names its session only in its first record: a later
        // read of it belongs to the session the cursor recorded.
        let mut owned = answer.facts.clone();
        if owned.session_id.is_none()
            && let Some(row) = previous.as_ref()
        {
            owned.session_id.clone_from(&row.session);
            owned.subagent = row.subagent;
        }
        let facts = &owned;
        let agent = answer.agent.as_str();
        let mut last_branch = previous.and_then(|row| row.last_branch);
        if let Some(id) = facts.session_id.as_deref() {
            // A chunk that printed an address before any request of its own
            // continues the request an earlier read recorded.
            let before: Option<String> = if continuing {
                tx.query_row(
                    "SELECT last_request FROM sessions WHERE device=?1 AND agent=?2 AND id=?3",
                    [device, agent, id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(failed)?
                .flatten()
            } else {
                None
            };
            if named_before.as_deref() != Some(id) {
                name_file(&tx, device, agent, path, id)?;
            }
            upsert_session(&tx, device, agent, id, path, facts)?;
            if !facts.subagent {
                ledger::capture_session_origin(
                    &tx,
                    &crate::links::ledger::SessionIdentity {
                        device_id: device.into(),
                        agent: agent.into(),
                        session_id: id.into(),
                    },
                    facts.cwd.as_deref(),
                    facts.first_at_unix_ms.filter(|at| {
                        !continuing
                            && seen_session.as_deref() != Some(id)
                            && origin_before.is_some_and(|before| *at < before)
                    }),
                )?;
                ledger::apply_reader(&tx, device, agent, id, facts)?;
            }
            for (index, span) in facts.spans.iter().enumerate() {
                let stated = if span.inherited {
                    last_branch.clone()
                } else {
                    span.branch.clone()
                };
                let Some(branch) = stated.as_deref() else {
                    last_branch = None;
                    continue;
                };
                let extend = index == 0 && last_branch.as_deref() == Some(branch);
                let extended = extend
                    && tx
                        .execute(
                            "UPDATE session_branches SET last_at=MAX(last_at,?6), \
                             last_request=COALESCE(?7,last_request), \
                             last_request_at=CASE WHEN ?7 IS NULL THEN last_request_at ELSE ?6 END \
                             WHERE rowid=(SELECT rowid FROM session_branches WHERE device=?1 \
                             AND agent=?2 AND id=?3 AND file=?4 AND branch=?5 \
                             ORDER BY first_at DESC LIMIT 1)",
                            params![
                                device,
                                agent,
                                id,
                                path,
                                branch,
                                span.last_at_unix_ms as i64,
                                span.last_request,
                            ],
                        )
                        .map_err(failed)?
                        > 0;
                if !extended {
                    tx.execute(
                        "INSERT INTO session_branches VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) \
                         ON CONFLICT(device,agent,id,file,branch,first_at) DO UPDATE SET \
                         last_at=MAX(last_at,excluded.last_at), \
                         last_request=COALESCE(excluded.last_request,last_request), \
                         last_request_at=COALESCE(excluded.last_request_at,last_request_at)",
                        params![
                            device,
                            agent,
                            id,
                            path,
                            branch,
                            span.first_at_unix_ms as i64,
                            span.last_at_unix_ms as i64,
                            span.last_request,
                            span.last_request
                                .as_ref()
                                .map(|_| span.last_at_unix_ms as i64),
                        ],
                    )
                    .map_err(failed)?;
                }
                last_branch = Some(branch.to_owned());
            }
            let mut held: i64 = tx
                .query_row(
                    "SELECT count(*) FROM session_prs WHERE device=?1 AND agent=?2 AND id=?3",
                    [device, agent, id],
                    |row| row.get(0),
                )
                .map_err(failed)?;
            for mark in &facts.prs {
                let known = tx
                    .query_row(
                        "SELECT 1 FROM session_prs WHERE device=?1 AND agent=?2 AND id=?3 \
                         AND repo_name=?4 AND number=?5",
                        params![
                            device,
                            agent,
                            id,
                            mark.repository.to_ascii_lowercase(),
                            mark.number as i64
                        ],
                        |_| Ok(()),
                    )
                    .optional()
                    .map_err(failed)?
                    .is_some();
                if !known && held >= SESSION_PR_LIMIT as i64 {
                    crate::diagnostic!(serde_json::json!({
                        "component": "links", "kind": "session.pr_limit",
                        "device_id": device, "agent": agent, "session_id": id,
                    }));
                    break;
                }
                // The first sighting stands: it is the one GitHub's creation
                // time is matched against (D-44). A sighting its creating call
                // gave back marks the making for good.
                tx.execute(
                    "INSERT INTO session_prs VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) \
                     ON CONFLICT(device,agent,id,repo_name,number) DO UPDATE SET \
                     request=CASE WHEN excluded.at < at THEN excluded.request ELSE request END, \
                     at=MIN(at, excluded.at), made=MAX(made, excluded.made)",
                    params![
                        device,
                        agent,
                        id,
                        path,
                        mark.repository.to_ascii_lowercase(),
                        mark.number as i64,
                        mark.at_unix_ms as i64,
                        mark.request.as_ref().or(before.as_ref()),
                        mark.made,
                    ],
                )
                .map_err(failed)?;
                if !known {
                    held += 1;
                }
            }
            apply_named(&tx, device, agent, id, path, facts, before.as_ref())?;
            link_continuations(&tx, device)?;
        }
        let checkpoint = answer
            .checkpoint
            .as_ref()
            .map(|checkpoint| serde_json::to_string(checkpoint).unwrap_or_default());
        let stamp = if answer.has_more { "" } else { stamp };
        tx.execute(
            "INSERT INTO cursors VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(device,path) DO UPDATE SET \
             agent=excluded.agent, stamp=excluded.stamp, checkpoint=excluded.checkpoint, \
             session=COALESCE(excluded.session,session), last_branch=excluded.last_branch, \
             subagent=excluded.subagent",
            params![
                device,
                path,
                agent,
                stamp,
                checkpoint,
                facts.session_id,
                last_branch,
                facts.subagent
            ],
        )
        .map_err(failed)?;
        if !facts.prs.is_empty() || !facts.issues.is_empty() {
            ledger::refresh_outputs(&tx)?;
        }
        tx.commit().map_err(failed)
    }

    /// The sessions Hide panes carry now, with where each works: a span on
    /// the pane's branch that grows while the pane stays (D-15). Answers the
    /// sessions no pane had carried before, which `pane_first_at` keeps across
    /// restarts until retention or a delete removes the row.
    pub fn apply_panes(
        &mut self,
        panes: &[PaneFact],
        now: u64,
    ) -> Result<Vec<SessionIdentity>, String> {
        self.with_room(|store| store.try_apply_panes(panes, now))
    }

    fn try_apply_panes(
        &mut self,
        panes: &[PaneFact],
        now: u64,
    ) -> Result<Vec<SessionIdentity>, String> {
        let tx = self.connection.transaction().map_err(failed)?;
        let mut first = Vec::new();
        for pane in panes {
            let agent = pane.agent.as_str();
            let seen: Option<Option<i64>> = tx
                .query_row(
                    "SELECT pane_first_at FROM sessions WHERE device=?1 AND agent=?2 AND id=?3",
                    params![pane.device_id, agent, pane.session_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(failed)?;
            if seen.flatten().is_none() {
                first.push(SessionIdentity {
                    device_id: pane.device_id.clone(),
                    agent: pane.agent.clone(),
                    session_id: pane.session_id.clone(),
                });
            }
            tx.execute(
                "INSERT INTO sessions(device,agent,id,cwd,interactive,started_at,ended_at,pane_first_at) \
                 VALUES(?1,?2,?3,?4,1,?5,?5,?5) ON CONFLICT(device,agent,id) DO UPDATE SET \
                 cwd=COALESCE(cwd,excluded.cwd), interactive=COALESCE(interactive,1), \
                 ended_at=MAX(COALESCE(ended_at,0),excluded.ended_at), \
                 pane_first_at=COALESCE(pane_first_at,excluded.pane_first_at)",
                params![pane.device_id, agent, pane.session_id, pane.cwd, now as i64],
            )
            .map_err(failed)?;
            let Some(branch) = pane.branch.as_deref() else {
                continue;
            };
            let latest: Option<String> = tx
                .query_row(
                    "SELECT branch FROM session_branches WHERE device=?1 AND agent=?2 AND id=?3 \
                     AND file=?4 ORDER BY last_at DESC LIMIT 1",
                    params![pane.device_id, agent, pane.session_id, PANE_FILE],
                    |row| row.get(0),
                )
                .optional()
                .map_err(failed)?;
            if latest.as_deref() == Some(branch) {
                tx.execute(
                    "UPDATE session_branches SET last_at=MAX(last_at,?5) WHERE rowid=(SELECT rowid \
                     FROM session_branches WHERE device=?1 AND agent=?2 AND id=?3 AND file=?4 \
                     ORDER BY last_at DESC LIMIT 1)",
                    params![
                        pane.device_id,
                        agent,
                        pane.session_id,
                        PANE_FILE,
                        now as i64
                    ],
                )
                .map_err(failed)?;
            } else {
                tx.execute(
                    "INSERT OR IGNORE INTO session_branches(device,agent,id,file,branch,first_at,last_at) \
                     VALUES(?1,?2,?3,?4,?5,?6,?6)",
                    params![
                        pane.device_id,
                        agent,
                        pane.session_id,
                        PANE_FILE,
                        branch,
                        now as i64
                    ],
                )
                .map_err(failed)?;
            }
        }
        tx.commit().map_err(failed)?;
        Ok(first)
    }

    /// Which session `hide agent spawn` started for which (D-27), and the
    /// name the record gives each child: a fact can name a session by the
    /// file the engine reported for it, the record by its reader's name.
    pub fn apply_parents(
        &mut self,
        parents: &[ParentFact],
    ) -> Result<Vec<SessionIdentity>, String> {
        self.with_room(|store| store.try_apply_parents(parents))
    }

    fn try_apply_parents(
        &mut self,
        parents: &[ParentFact],
    ) -> Result<Vec<SessionIdentity>, String> {
        let tx = self.connection.transaction().map_err(failed)?;
        let mut children = Vec::with_capacity(parents.len());
        for parent in parents {
            let child = SessionIdentity {
                device_id: parent.device_id.clone(),
                agent: parent.agent.clone(),
                session_id: session_name(
                    &tx,
                    &parent.device_id,
                    &parent.agent,
                    &parent.session_id,
                )?,
            };
            let named = Parent {
                device: parent.parent_device_id.clone(),
                agent: parent.parent_agent.clone(),
                id: session_name(
                    &tx,
                    &parent.parent_device_id,
                    &parent.parent_agent,
                    &parent.parent_session_id,
                )?,
                name: parent.parent_name.clone(),
            };
            record_parent(&tx, &child, &named)?;
            children.push(child);
        }
        tx.commit().map_err(failed)?;
        Ok(children)
    }

    /// Records each session a pull request's pre-check started (PRD
    /// pr-review-status D-11, D-17). The first time a session is seen
    /// reviewing a pull request stands; a fact handed again changes nothing.
    pub fn apply_reviews(&mut self, reviews: &[ReviewFact], now: u64) -> Result<(), String> {
        self.with_room(|store| store.try_apply_reviews(reviews, now))
    }

    fn try_apply_reviews(&mut self, reviews: &[ReviewFact], now: u64) -> Result<(), String> {
        let tx = self.connection.transaction().map_err(failed)?;
        for review in reviews {
            let id = session_name(&tx, &review.device_id, &review.agent, &review.session_id)?;
            tx.execute(
                "INSERT OR IGNORE INTO session_reviews(device, agent, id, repo_name, number, at) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    review.device_id,
                    review.agent,
                    id,
                    review.repo_name.to_ascii_lowercase(),
                    review.number as i64,
                    now as i64
                ],
            )
            .map_err(failed)?;
        }
        tx.commit().map_err(failed)
    }

    /// Per session on a line of a project's pull request: whether one of
    /// them is still open, and the latest end among the closed ones.
    fn pr_reach(&self, projects: &[ProjectRow]) -> Result<HashMap<SessionKey, PrReach>, String> {
        let mut reach: HashMap<SessionKey, PrReach> = HashMap::new();
        for project in projects {
            let pass = self.pass_of(project)?;
            for pr in self.candidate_prs(&project.key)? {
                let end = pr.end();
                for line in self.pr_lines_in(&pass, &pr, None)? {
                    for id in &line.ids {
                        let held = reach
                            .entry(SessionKey {
                                device: line.device_id.clone(),
                                agent: line.agent.clone(),
                                id: id.clone(),
                            })
                            .or_default();
                        match end {
                            None => held.open = true,
                            Some(end) => {
                                held.latest_end =
                                    Some(held.latest_end.map_or(end, |at| at.max(end)))
                            }
                        }
                    }
                }
            }
        }
        Ok(reach)
    }

    /// Removes the sessions their project's Copied history no longer keeps
    /// (D-18, D-25, B33). `days` answers a project key's policy (0 is Off,
    /// None the default 90); `file_exists` says whether a local file is
    /// still there. Returns the sessions that left, which the session
    /// archive drops too (PRD session-archive B31).
    pub fn prune(
        &mut self,
        days: &dyn Fn(&str) -> Option<u16>,
        local_device: &str,
        files_present: &mut FilesPresent<'_>,
        now: u64,
    ) -> Result<Vec<SessionIdentity>, String> {
        let projects = self.projects()?;
        let mut owner: HashMap<SessionKey, usize> = HashMap::new();
        let sessions = self.all_sessions()?;
        // The project whose place is the deepest one holding the session's
        // folder owns it, so a project inside the home folder keeps its own
        // sessions' retention (PRD home-folder-project D-07).
        let mut places: Vec<(String, DevicePath)> = Vec::new();
        for project in &projects {
            for path in self.project_paths(project)? {
                places.push((project.key.clone(), path));
            }
        }
        for session in &sessions {
            let Some(key) = session
                .cwd
                .as_deref()
                .and_then(|cwd| deepest_owner(&places, &session.key.device, cwd))
            else {
                continue;
            };
            if let Some(index) = projects.iter().position(|project| project.key == *key) {
                owner.insert(session.key.clone(), index);
            }
        }
        let reach = self.pr_reach(&projects)?;
        // A Hide Bot thread's conversation has no file and no end: it lives
        // with its thread, and once the thread went, as long as the default
        // keeps an ended session's (PRD bot-thread-analysis D-14).
        let threads_gone: HashMap<(String, String), u64> = self
            .connection
            .prepare_cached("SELECT device,id,gone FROM ledger_threads")
            .map_err(failed)?
            .query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))
            .map_err(failed)?
            .collect::<Result<_, _>>()
            .map_err(failed)?;
        let policy = |session: &SessionRow| {
            owner
                .get(&session.key)
                .and_then(|index| days(&projects[*index].key))
                .unwrap_or(90)
        };
        // This machine's files are asked about once, together; a path that
        // names no file ([`names_file`]) keeps what was last read of it.
        fn checked<'a>(session: &'a SessionRow, local_device: &str) -> Option<&'a str> {
            session
                .path
                .as_deref()
                .filter(|path| session.key.device == local_device && names_file(path))
        }
        let asked = sessions
            .iter()
            .filter(|session| policy(session) == 0)
            .filter_map(|session| checked(session, local_device).map(str::to_owned))
            .collect::<Vec<_>>();
        let present = if asked.is_empty() {
            BTreeSet::new()
        } else {
            files_present(&asked)?
        };
        let mut gone = Vec::new();
        for session in &sessions {
            let policy = policy(session);
            let ended = session.ended_at.unwrap_or(0);
            let keep = if session.key.conversation().thread().is_some() {
                threads_gone
                    .get(&(session.key.device.clone(), session.key.id.clone()))
                    .is_none_or(|gone| *gone == 0 || now.saturating_sub(*gone) < 90 * DAY_MS)
            } else if policy == 0 {
                match (checked(session, local_device), session.path.as_deref()) {
                    (Some(path), _) => present.contains(path),
                    (None, Some(_)) => !session.file_gone,
                    (None, None) => true,
                }
            } else {
                let cutoff = now.saturating_sub(u64::from(policy) * DAY_MS);
                ended >= cutoff
                    || (now.saturating_sub(ended) < OPEN_EXCEPTION_MS
                        && reach.get(&session.key).is_some_and(|reach| {
                            reach.open || reach.latest_end.is_some_and(|end| end >= cutoff)
                        }))
            };
            if !keep {
                gone.push(session.key.clone());
            }
        }
        self.remove_sessions(&gone)?;
        Ok(gone.into_iter().map(SessionKey::identity).collect())
    }

    /// Removes Hide's record lines of the named sessions, and nothing of the
    /// agents' own conversation files (PRD session-archive D-15, B29).
    pub fn delete_sessions(&mut self, sessions: &[SessionIdentity]) -> Result<(), String> {
        let keys = sessions
            .iter()
            .map(|session| SessionKey {
                device: session.device_id.clone(),
                agent: session.agent.clone(),
                id: session.session_id.clone(),
            })
            .collect::<Vec<_>>();
        self.remove_sessions(&keys)
    }

    /// The sessions of `sessions` the record still holds, whose record a
    /// press can open; the rest were pruned or never read.
    pub fn held(&self, sessions: &[SessionIdentity]) -> Result<BTreeSet<SessionIdentity>, String> {
        let mut held = BTreeSet::new();
        for session in sessions {
            let key = SessionKey {
                device: session.device_id.clone(),
                agent: session.agent.clone(),
                id: session.session_id.clone(),
            };
            if self.session(&key)?.is_some() {
                held.insert(session.clone());
            }
        }
        Ok(held)
    }

    /// The archived sessions the record holds no line for whose project's
    /// Copied history has run out since they were archived (D-14, B31): Off
    /// keeps them, an unknown project takes the default 90 days.
    pub fn expired_archived(
        &self,
        archived: &[ArchivedSession],
        days: &dyn Fn(&str) -> Option<u16>,
        now: u64,
    ) -> Result<Vec<SessionIdentity>, String> {
        if archived.is_empty() {
            return Ok(Vec::new());
        }
        let projects = self.projects()?;
        let mut expired = Vec::new();
        for held in archived {
            let key = SessionKey {
                device: held.session.device_id.clone(),
                agent: held.session.agent.clone(),
                id: held.session.session_id.clone(),
            };
            if self.session(&key)?.is_some() {
                continue;
            }
            let policy = projects
                .iter()
                .find(|project| {
                    project.device == held.session.device_id && project.root == held.project_root
                })
                .and_then(|project| days(&project.key))
                .unwrap_or(90);
            if policy != 0
                && held.archived_at_unix_ms < now.saturating_sub(u64::from(policy) * DAY_MS)
            {
                expired.push(held.session.clone());
            }
        }
        Ok(expired)
    }

    /// Runs one write; when it finds the file at its page cap, drops the
    /// oldest ended sessions' records and runs it once more. Only a write
    /// that still finds no room fails, with `links_store_full`, reported
    /// once until a write fits again (principle 15).
    pub(super) fn with_room<T>(
        &mut self,
        mut write: impl FnMut(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let result = match write(self) {
            Err(code) if code == STORE_FULL => match self.make_room() {
                Ok(0) => Err(code),
                Ok(_) => write(self),
                Err(code) => Err(code),
            },
            result => result,
        };
        match &result {
            Err(code) if code == STORE_FULL => {
                if !std::mem::replace(&mut self.full_reported, true) {
                    crate::diagnostic!(serde_json::json!({
                        "component": "links", "kind": "store.full", "code": STORE_FULL,
                    }));
                }
            }
            Ok(_) => self.full_reported = false,
            Err(_) => {}
        }
        result
    }

    /// The pages the file's rows take, the free ones left by a delete aside.
    fn used_pages(&self) -> Result<u32, String> {
        let pages: u32 = self
            .connection
            .pragma_query_value(None, "page_count", |row| row.get(0))
            .map_err(failed)?;
        let free: u32 = self
            .connection
            .pragma_query_value(None, "freelist_count", |row| row.get(0))
            .map_err(failed)?;
        Ok(pages.saturating_sub(free))
    }

    /// Hands the store what is in use now; the worker does this before
    /// every pass of writes, a reopened store included.
    pub fn set_in_use(&mut self, in_use: InUse) {
        self.in_use = in_use;
    }

    /// Whether making room removed sessions since the last call.
    pub fn take_evicted(&mut self) -> bool {
        std::mem::take(&mut self.evicted)
    }

    /// The sessions making room keeps: those `in_use` names (every session
    /// a pane ever carried while it names none), those on a pull request
    /// still open, and, by the query that lists the rest, those with no
    /// time. An error here is the caller's: nothing is dropped on a guess.
    fn kept(&self) -> Result<HashSet<SessionKey>, String> {
        let mut kept: HashSet<SessionKey> = self
            .pr_reach(&self.projects()?)?
            .into_iter()
            .filter(|(_, reach)| reach.open)
            .map(|(key, _)| key)
            .collect();
        let key = |device: &str, agent: &str, id: &str| SessionKey {
            device: device.to_owned(),
            agent: agent.to_owned(),
            id: id.to_owned(),
        };
        if let Some(carried) = &self.in_use.carried {
            kept.extend(
                carried
                    .iter()
                    .map(|pane| key(&pane.device_id, &pane.agent, &pane.session_id)),
            );
        }
        if let Some(archived) = &self.in_use.archived {
            kept.extend(
                archived
                    .held
                    .iter()
                    .map(|held| key(&held.device_id, &held.agent, &held.session_id)),
            );
        }
        if self.in_use.carried.is_none() || self.in_use.archived.is_none() {
            let mut statement = self
                .connection
                .prepare_cached(
                    "SELECT device, agent, id FROM sessions WHERE pane_first_at IS NOT NULL",
                )
                .map_err(failed)?;
            let carried = statement
                .query_map([], |row| {
                    Ok(key(
                        &row.get::<_, String>(0)?,
                        &row.get::<_, String>(1)?,
                        &row.get::<_, String>(2)?,
                    ))
                })
                .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
                .map_err(failed)?;
            kept.extend(carried);
        }
        Ok(kept)
    }

    /// Drops whole sessions that are not kept (`kept`), oldest end first
    /// and `ROOM_BATCH` at a time, until the rows take at most seven eighths
    /// of the page cap, so one making of room lasts many writes, or none is
    /// left to drop. A session's end is its last activity, not a proof it
    /// ended, which is why what is in use is named rather than inferred.
    /// Answers how many sessions it dropped.
    pub(super) fn make_room(&mut self) -> Result<usize, String> {
        let cap: u32 = self
            .connection
            .pragma_query_value(None, "max_page_count", |row| row.get(0))
            .map_err(failed)?;
        let target = cap / 8 * 7;
        let before = self.used_pages()?;
        if before <= target {
            return Ok(0);
        }
        let kept = self.kept()?;
        let droppable = {
            let mut statement = self
                .connection
                .prepare_cached(
                    "SELECT device, agent, id FROM sessions WHERE ended_at IS NOT NULL \
                     ORDER BY ended_at, device, agent, id",
                )
                .map_err(failed)?;
            statement
                .query_map([], |row| {
                    Ok(SessionKey {
                        device: row.get(0)?,
                        agent: row.get(1)?,
                        id: row.get(2)?,
                    })
                })
                .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
                .map_err(failed)?
                .into_iter()
                .filter(|key| !kept.contains(key))
                .collect::<Vec<_>>()
        };
        let mut dropped = 0;
        let mut used = before;
        for batch in droppable.chunks(ROOM_BATCH) {
            if used <= target {
                break;
            }
            // Marked first: a removal that fails after its commit, at the
            // checkpoint, has still removed.
            self.evicted = true;
            self.remove_sessions(batch)?;
            dropped += batch.len();
            used = self.used_pages()?;
        }
        if dropped > 0 {
            crate::diagnostic!(serde_json::json!({
                "component": "links", "kind": "store.room_made", "sessions": dropped,
                "pages_before": before, "pages_after": used,
            }));
        }
        Ok(dropped)
    }

    fn remove_sessions(&mut self, gone: &[SessionKey]) -> Result<(), String> {
        let tx = self.connection.transaction().map_err(failed)?;
        for key in gone {
            for table in [
                "sessions",
                "session_branches",
                "session_prs",
                "session_named_prs",
                "session_parents",
                "session_reviews",
                "ledger_requests",
                "ledger_excluded",
                "ledger_unjudged",
                "ledger_sightings",
                "ledger_titles",
                "ledger_chapters",
                "ledger_missed",
                "ledger_turns",
                "ledger_outputs",
                "ledger_issue_attempts",
                "ledger_session_origins",
                "ledger_plans",
            ] {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE device=?1 AND agent=?2 AND id=?3"),
                    params![key.device, key.agent, key.id],
                )
                .map_err(failed)?;
            }
            if key.conversation().thread().is_some() {
                tx.execute(
                    "DELETE FROM ledger_threads WHERE device=?1 AND id=?2",
                    params![key.device, key.id],
                )
                .map_err(failed)?;
            }
        }
        tx.execute("DELETE FROM ledger_output_facts AS f WHERE NOT EXISTS(SELECT 1 FROM ledger_outputs o WHERE o.repo=f.repo AND o.kind=f.kind AND o.number=f.number) AND NOT EXISTS(SELECT 1 FROM ledger_sightings s WHERE s.repo=f.repo AND s.kind=f.kind AND s.number=f.number) AND NOT EXISTS(SELECT 1 FROM session_prs s WHERE f.kind='pr' AND s.repo_name=f.repo AND s.number=f.number)", []).map_err(failed)?;
        tx.commit().map_err(failed)?;
        if !gone.is_empty() {
            // `secure_delete` clears the main file's pages; the pruned text
            // also leaves the write-ahead log only once it is checkpointed.
            self.connection
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
                .map_err(failed)?;
        }
        Ok(())
    }

    pub fn projects(&self) -> Result<Vec<ProjectRow>, String> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT key, device, root, repo, name FROM projects ORDER BY key")
            .map_err(failed)?;
        statement
            .query_map([], |row| {
                Ok(ProjectRow {
                    key: row.get(0)?,
                    device: row.get(1)?,
                    root: row.get(2)?,
                    repo: row.get(3)?,
                    name: row.get(4)?,
                })
            })
            .and_then(Iterator::collect)
            .map_err(failed)
    }

    pub fn project(&self, key: &str) -> Result<Option<ProjectRow>, String> {
        Ok(self
            .projects()?
            .into_iter()
            .find(|project| project.key == key))
    }

    fn all_sessions(&self) -> Result<Vec<SessionRow>, String> {
        let mut statement = self
            .connection
            .prepare_cached(&format!("SELECT {SESSION_COLUMNS} FROM sessions"))
            .map_err(failed)?;
        statement
            .query_map([], session_row)
            .and_then(Iterator::collect)
            .map_err(failed)
    }

    fn session(&self, key: &SessionKey) -> Result<Option<SessionRow>, String> {
        self.connection
            .query_row(
                &format!(
                    "SELECT {SESSION_COLUMNS} FROM sessions WHERE device=?1 AND agent=?2 AND id=?3"
                ),
                params![key.device, key.agent, key.id],
                session_row,
            )
            .optional()
            .map_err(failed)
    }

    /// The folders a project's sessions work in, each on its device: its
    /// root and the worktrees recorded for it, and where a session that made
    /// one of its pull requests worked, on any device; an address a session
    /// only printed, or a pull request it only named, teaches nothing. The last keeps
    /// a removed worktree's sessions in the project after its checkout is
    /// gone, and joins a device's sessions to the project its repository is
    /// registered as here (D-21). A learned folder that holds a registered
    /// project's place (a home folder, `/`) or lies in another project's
    /// would widen this project over sessions that are not its own, so it is
    /// left out (D-23).
    fn project_paths(&self, project: &ProjectRow) -> Result<Vec<DevicePath>, String> {
        Ok(self.places(project)?.0)
    }

    /// A project's places and the fences that keep its learned places to it,
    /// read together. A pass over the project's pull requests reads both once
    /// through [`LinkStore::pass_of`], not once per pull request.
    fn places(&self, project: &ProjectRow) -> Result<(Vec<DevicePath>, Fences), String> {
        let mut paths = self.registered_paths(project)?;
        let fences = Fences {
            project: project.key.clone(),
            registered: self.registered_places()?,
        };
        if let Some(repo) = project.repo.as_deref() {
            let mut statement = self
                .connection
                .prepare_cached(
                    "SELECT DISTINCT s.device, s.cwd FROM session_prs sp JOIN sessions s \
                     ON s.device=sp.device AND s.agent=sp.agent AND s.id=sp.id \
                     LEFT JOIN repo_names r ON r.name=sp.repo_name \
                     JOIN prs p ON p.repo=COALESCE(r.repo, sp.repo_name) AND p.number=sp.number \
                     WHERE p.repo=?1 AND s.cwd IS NOT NULL AND p.created_at IS NOT NULL \
                     AND sp.at>=p.created_at-CASE WHEN sp.made=1 THEN ?4 ELSE ?2 END \
                     AND sp.at<=p.created_at+?3",
                )
                .map_err(failed)?;
            let learned: Vec<DevicePath> = statement
                .query_map(
                    params![
                        repo,
                        CREATED_BEFORE_MS as i64,
                        CREATED_AFTER_MS as i64,
                        MADE_BEFORE_MS as i64
                    ],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .and_then(Iterator::collect)
                .map_err(failed)?;
            paths.extend(learned.into_iter().filter(|place| fences.admit(place)));
        }
        paths.sort();
        paths.dedup();
        Ok((paths, fences))
    }

    /// The project, read with its places, fences and repository names for one
    /// pass over its pull requests; `None` when the store does not hold it.
    pub(super) fn pass(&self, key: &str) -> Result<Option<ProjectPass>, String> {
        match self.project(key)? {
            Some(project) => self.pass_of(&project).map(Some),
            None => {
                self.issue_capacity.borrow_mut().leave(key);
                Ok(None)
            }
        }
    }

    /// [`LinkStore::pass`] for a project already read.
    pub(super) fn pass_of(&self, project: &ProjectRow) -> Result<ProjectPass, String> {
        let (paths, fences) = self.places(project)?;
        Ok(ProjectPass {
            project: project.clone(),
            paths,
            fences,
            names: self.repo_name_table()?,
        })
    }

    /// Every repository's names, in the table's own order.
    fn repo_name_table(&self) -> Result<BTreeMap<String, Vec<String>>, String> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT name, repo FROM repo_names ORDER BY rowid")
            .map_err(failed)?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(failed)?;
        let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for row in rows {
            let (name, repo) = row.map_err(failed)?;
            names.entry(repo).or_default().push(name);
        }
        Ok(names)
    }

    /// A project's own places: its root and the worktrees recorded for it.
    fn registered_paths(&self, project: &ProjectRow) -> Result<Vec<DevicePath>, String> {
        let mut paths = vec![(project.device.clone(), project.root.clone())];
        let mut statement = self
            .connection
            .prepare_cached("SELECT DISTINCT path FROM worktrees WHERE project=?1")
            .map_err(failed)?;
        let worktrees: Vec<String> = statement
            .query_map([&project.key], |row| row.get(0))
            .and_then(Iterator::collect)
            .map_err(failed)?;
        paths.extend(
            worktrees
                .into_iter()
                .map(|path| (project.device.clone(), path)),
        );
        Ok(paths)
    }

    pub fn pr(&self, project: &str, number: u64) -> Result<Option<PrRow>, String> {
        self.connection
            .query_row(
                &format!(
                    "SELECT {PR_COLUMNS} FROM prs WHERE project=?1 AND number=?2 \
                     ORDER BY seen_at DESC LIMIT 1"
                ),
                params![project, number as i64],
                pr_row,
            )
            .optional()
            .map_err(failed)
    }

    /// The pull requests of a project whose head is `branch`, newest first.
    pub fn prs_on_branch(&self, project: &str, branch: &str) -> Result<Vec<PrRow>, String> {
        let mut statement = self
            .connection
            .prepare_cached(&format!(
                "SELECT {PR_COLUMNS} FROM prs WHERE project=?1 AND branch=?2 \
                 ORDER BY created_at DESC"
            ))
            .map_err(failed)?;
        statement
            .query_map(params![project, branch], pr_row)
            .and_then(Iterator::collect)
            .map_err(failed)
    }

    /// The issues a pull request is linked to now, by any source (B4).
    pub fn pr_issues(&self, pr: &PrRow) -> Result<Vec<LinkedIssue>, String> {
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT issue, source FROM pr_issues WHERE repo=?1 AND number=?2 \
                 AND end_at IS NULL ORDER BY source, issue",
            )
            .map_err(failed)?;
        let rows: Vec<(String, String)> = statement
            .query_map(params![pr.repo, pr.number as i64], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .and_then(Iterator::collect)
            .map_err(failed)?;
        Ok(rows
            .into_iter()
            .filter_map(|(key, source)| {
                IssueSource::parse(&source).map(|source| LinkedIssue { key, source })
            })
            .collect())
    }

    /// The worktrees recorded for a pull request's branch, newest first.
    pub fn pr_worktrees(&self, project: &str, branch: &str) -> Result<Vec<String>, String> {
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT path FROM worktrees WHERE project=?1 AND branch=?2 ORDER BY last_seen DESC",
            )
            .map_err(failed)?;
        statement
            .query_map([project, branch], |row| row.get(0))
            .and_then(Iterator::collect)
            .map_err(failed)
    }

    /// The pull requests an issue is linked to now in a project.
    pub fn issue_prs(&self, project: &str, issue: &str) -> Result<Vec<PrRow>, String> {
        let mut statement = self
            .connection
            .prepare_cached(&format!(
                "SELECT {PR_COLUMNS_P} FROM prs p JOIN pr_issues i ON i.repo=p.repo \
                 AND i.number=p.number WHERE p.project=?1 AND i.issue=?2 AND i.end_at IS NULL \
                 GROUP BY p.repo, p.number ORDER BY p.number DESC"
            ))
            .map_err(failed)?;
        statement
            .query_map([project, issue], pr_row)
            .and_then(Iterator::collect)
            .map_err(failed)
    }

    /// The session lines of one pull request, newest first: a session that
    /// printed its address, and one that worked on its branch in a folder of
    /// the project while it lived (D-15, D-44, B30). A run that is not
    /// interactive makes no line (D-43). `local_device` asks for each file's
    /// presence on this machine; `None` leaves it unknown.
    pub fn pr_lines(
        &self,
        project: &ProjectRow,
        pr: &PrRow,
        local: Option<LocalFiles<'_>>,
    ) -> Result<Vec<LinkedSession>, String> {
        let pass = self.pass_of(project)?;
        self.pr_lines_in(&pass, pr, local)
    }

    /// [`LinkStore::pr_lines`] within a pass, so the project's places, fences
    /// and repository names are not read again for each of its pull requests.
    pub(super) fn pr_lines_in(
        &self,
        pass: &ProjectPass,
        pr: &PrRow,
        local: Option<LocalFiles<'_>>,
    ) -> Result<Vec<LinkedSession>, String> {
        let names = pass.repo_names(&pr.repo);
        let mut printed: BTreeMap<SessionKey, (u64, Option<String>)> = BTreeMap::new();
        let mut made: BTreeSet<SessionKey> = BTreeSet::new();
        {
            let mut statement = self
                .connection
                .prepare_cached(
                    "SELECT device, agent, id, at, request, made FROM session_prs \
                     WHERE repo_name=?1 AND number=?2",
                )
                .map_err(failed)?;
            for name in &names {
                let rows: Vec<(SessionKey, u64, Option<String>, bool)> = statement
                    .query_map(params![name, pr.number as i64], |row| {
                        Ok((
                            SessionKey {
                                device: row.get(0)?,
                                agent: row.get(1)?,
                                id: row.get(2)?,
                            },
                            row.get::<_, i64>(3)? as u64,
                            row.get(4)?,
                            row.get(5)?,
                        ))
                    })
                    .and_then(Iterator::collect)
                    .map_err(failed)?;
                for (key, at, request, by_call) in rows {
                    if by_call {
                        made.insert(key.clone());
                    }
                    let entry = printed.entry(key).or_insert((at, request.clone()));
                    if at < entry.0 {
                        *entry = (at, request);
                    }
                }
            }
        }
        // An address a tool printed is the session's making of the pull
        // request when its call made it, or when GitHub made it then, and
        // nothing else: a listing, a browser's tabs or a log prints
        // addresses of work it never touched.
        let created: BTreeSet<SessionKey> = printed
            .iter()
            .filter(|(key, (at, _))| {
                crate::links::made_by_print(made.contains(*key), *at, pr.created_at)
            })
            .map(|(key, _)| key.clone())
            .collect();
        let named = self.named_sessions(pass, pr, &names)?;
        let reviewed = self.reviewed_sessions(pr, &names)?;
        let start = self.window_start(pr)?;
        let end = pr.end().unwrap_or(u64::MAX);
        let mut paths = pass.paths.clone();
        if !created.is_empty() {
            for key in &created {
                if let Some(cwd) = self.session(key)?.and_then(|session| session.cwd) {
                    let place = (key.device.clone(), cwd);
                    if pass.fences.admit(&place) {
                        paths.push(place);
                    }
                }
            }
        }
        let mut worked: BTreeMap<SessionKey, BranchWork> = BTreeMap::new();
        {
            let mut statement = self
                .connection
                .prepare_cached(
                    "SELECT device, agent, id, first_at, last_at, last_request, last_request_at \
                     FROM session_branches WHERE branch=?1 AND last_at>=?2 AND first_at<=?3",
                )
                .map_err(failed)?;
            let rows: Vec<SpanRow> = statement
                .query_map(
                    params![pr.branch, start as i64, end.min(i64::MAX as u64) as i64],
                    |row| {
                        Ok((
                            SessionKey {
                                device: row.get(0)?,
                                agent: row.get(1)?,
                                id: row.get(2)?,
                            },
                            row.get::<_, i64>(3)? as u64,
                            row.get::<_, i64>(4)? as u64,
                            row.get(5)?,
                            row.get(6)?,
                        ))
                    },
                )
                .and_then(Iterator::collect)
                .map_err(failed)?;
            for (key, first, last, request, request_at) in rows {
                let entry = worked.entry(key).or_insert(BranchWork {
                    first,
                    last,
                    request: None,
                });
                entry.first = entry.first.min(first);
                entry.last = entry.last.max(last);
                if let (Some(request), Some(at)) = (request, request_at) {
                    let at = at as u64;
                    if at <= end && entry.request.as_ref().is_none_or(|(held, _)| at > *held) {
                        entry.request = Some((at, request));
                    }
                }
            }
        }
        let mut members: Vec<Member> = Vec::new();
        let keys = created
            .iter()
            .chain(named.keys())
            .chain(worked.keys())
            .chain(reviewed.iter())
            .cloned()
            .collect::<BTreeSet<_>>();
        for key in keys {
            let Some(session) = self.session(&key)? else {
                continue;
            };
            if session.interactive == Some(false) {
                continue;
            }
            let made = created.contains(&key);
            let review = reviewed.contains(&key);
            if !made && !review && !named.contains_key(&key) && !session.inside(&paths) {
                continue;
            }
            let (role, request) = if made {
                (
                    SessionRole::Created,
                    printed.get(&key).and_then(|(_, request)| request.clone()),
                )
            } else {
                let branch_request = worked
                    .get(&key)
                    .and_then(|work| work.request.clone().map(|(_, text)| text));
                let named_request = named.get(&key).and_then(|(_, request)| request.clone());
                let role = if review {
                    SessionRole::Reviewed
                } else {
                    SessionRole::Worked
                };
                (role, branch_request.or(named_request))
            };
            members.push((session, role, request, worked.contains_key(&key)));
        }
        self.lines(members, pr.number, local)
    }

    /// The sessions a pre-check of `pr` started, by any of its repository's
    /// names.
    fn reviewed_sessions(
        &self,
        pr: &PrRow,
        names: &[String],
    ) -> Result<BTreeSet<SessionKey>, String> {
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT device, agent, id FROM session_reviews WHERE repo_name=?1 AND number=?2",
            )
            .map_err(failed)?;
        let mut reviewed = BTreeSet::new();
        for name in names {
            let rows: Vec<SessionKey> = statement
                .query_map(params![name, pr.number as i64], |row| {
                    Ok(SessionKey {
                        device: row.get(0)?,
                        agent: row.get(1)?,
                        id: row.get(2)?,
                    })
                })
                .and_then(Iterator::collect)
                .map_err(failed)?;
            reviewed.extend(rows);
        }
        Ok(reviewed)
    }

    /// The sessions whose tool calls named `pr` (`hide_session::NamedPr`),
    /// each with its first call's time and the request before it: by the
    /// pull request's repository (`names`), or by its number alone from a
    /// folder that is the pass's project's, the deepest registered place
    /// holding it on the session's device being this project's.
    fn named_sessions(
        &self,
        pass: &ProjectPass,
        pr: &PrRow,
        names: &[String],
    ) -> Result<BTreeMap<SessionKey, (u64, Option<String>)>, String> {
        let project = &pass.project;
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT n.device, n.agent, n.id, n.repo_name, n.folder, n.at, n.request, s.cwd, n.host \
                 FROM session_named_prs n LEFT JOIN sessions s \
                 ON s.device=n.device AND s.agent=n.agent AND s.id=n.id WHERE n.number=?1",
            )
            .map_err(failed)?;
        let rows: Vec<NamedRow> = statement
            .query_map(params![pr.number as i64], |row| {
                Ok(NamedRow {
                    key: SessionKey {
                        device: row.get(0)?,
                        agent: row.get(1)?,
                        id: row.get(2)?,
                    },
                    repo_name: row.get(3)?,
                    folder: row.get(4)?,
                    at: row.get::<_, i64>(5)? as u64,
                    request: row.get(6)?,
                    cwd: row.get(7)?,
                    host: row.get(8)?,
                })
            })
            .and_then(Iterator::collect)
            .map_err(failed)?;
        let mut named: BTreeMap<SessionKey, (u64, Option<String>)> = BTreeMap::new();
        // A number named alone is of the folder's project only when the
        // command that named it is of that project's host: `glab mr view 12`
        // names no GitHub pull request. A project whose name the registry
        // does not read is of the host from before hosts, as every project
        // the record held then.
        let hosts = crate::code_host::CodeHosts::STANDARD;
        let project_host = project
            .name
            .as_deref()
            .and_then(|name| hosts.repository(name))
            .map_or_else(|| hosts.before_hosts(), |(host, _)| host);
        for row in rows {
            let admitted = if row.repo_name.is_empty() {
                if hosts.recorded(Some(&row.host)) != Some(project_host) {
                    continue;
                }
                let place = Some(row.folder)
                    .filter(|folder| !folder.is_empty())
                    .or(row.cwd);
                let Some(place) = place else {
                    continue;
                };
                deepest_owner(&pass.fences.registered, &row.key.device, &place)
                    == Some(&project.key)
            } else {
                names.contains(&row.repo_name)
            };
            if !admitted {
                continue;
            }
            let entry = named
                .entry(row.key)
                .or_insert((row.at, row.request.clone()));
            if row.at < entry.0 {
                *entry = (row.at, row.request);
            }
        }
        Ok(named)
    }

    /// Every project's registered places, each with its project's key.
    fn registered_places(&self) -> Result<Vec<(String, DevicePath)>, String> {
        #[cfg(test)]
        PLACES_READ.with(|count| count.set(count.get() + 1));
        let mut places = Vec::new();
        for project in self.projects()? {
            for place in self.registered_paths(&project)? {
                places.push((project.key.clone(), place));
            }
        }
        Ok(places)
    }

    /// Joins sessions that continue one another into one line each (B17),
    /// newest first, with their parent and file state.
    fn lines(
        &self,
        members: Vec<Member>,
        pr: u64,
        local: Option<LocalFiles<'_>>,
    ) -> Result<Vec<LinkedSession>, String> {
        let mut groups: BTreeMap<SessionKey, Vec<Member>> = BTreeMap::new();
        for member in members {
            let root = self.chain_root(&member.0)?;
            groups.entry(root).or_default().push(member);
        }
        let mut groups = groups.into_values().collect::<Vec<_>>();
        for group in &mut groups {
            group.sort_by_key(|(session, _, _, _)| session.started_at.unwrap_or(0));
        }
        // This machine's files are asked about once, together, through its
        // node; a path that names no file ([`names_file`]) is not asked.
        let held = |session: &SessionRow| -> Option<String> {
            let local = local?;
            session.path.clone().filter(|path| {
                session.key.device == local.device && !session.file_gone && names_file(path)
            })
        };
        let asked = groups
            .iter()
            .filter_map(|group| held(&group[group.len() - 1].0))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let present = match local {
            Some(local) if !asked.is_empty() => Some((local.present)(&asked)),
            _ => None,
        };
        let mut lines = Vec::new();
        for group in groups {
            let last = &group[group.len() - 1].0;
            let role = group
                .iter()
                .map(|(_, role, _, _)| *role)
                .max_by_key(|role| role.rank())
                .unwrap_or(SessionRole::Worked);
            let request = group
                .iter()
                .rev()
                .find(|(_, member_role, request, _)| *member_role == role && request.is_some())
                .and_then(|(_, _, request, _)| request.clone());
            let file = match (last.path.as_deref(), local) {
                (None, _) => FileState::Unknown,
                (Some(_), _) if last.file_gone => FileState::Missing,
                (Some(path), Some(local)) if last.key.device == local.device => {
                    match (held(last), &present) {
                        (None, _) => FileState::Present,
                        (Some(_), Some(Ok(present))) if present.contains(path) => {
                            FileState::Present
                        }
                        (Some(_), Some(Ok(_))) => FileState::Missing,
                        (Some(_), _) => FileState::Unknown,
                    }
                }
                (Some(_), _) => FileState::Unknown,
            };
            let parent = self.parent(&last.key)?;
            lines.push(LinkedSession {
                agent: last.key.agent.clone(),
                id: last.key.id.clone(),
                ids: group
                    .iter()
                    .map(|(session, _, _, _)| session.key.id.clone())
                    .collect(),
                device_id: last.key.device.clone(),
                role,
                pr,
                request,
                started_at_unix_ms: group.iter().filter_map(|(s, _, _, _)| s.started_at).min(),
                ended_at_unix_ms: group.iter().filter_map(|(s, _, _, _)| s.ended_at).max(),
                path: last.path.clone().filter(|path| names_file(path)),
                cwd: last.cwd.clone(),
                file,
                parent,
                on_branch: group.iter().any(|(_, _, _, on_branch)| *on_branch),
            });
        }
        lines.sort_by(|left, right| {
            right
                .ended_at_unix_ms
                .cmp(&left.ended_at_unix_ms)
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(lines)
    }

    fn chain_root(&self, session: &SessionRow) -> Result<SessionKey, String> {
        let mut key = session.key.clone();
        let mut next = session.continues.clone();
        for _ in 0..20 {
            let Some(id) = next else { break };
            let previous = SessionKey {
                device: key.device.clone(),
                agent: key.agent.clone(),
                id,
            };
            if previous == session.key {
                break;
            }
            next = self.session(&previous)?.and_then(|row| row.continues);
            key = previous;
        }
        Ok(key)
    }

    fn parent(&self, key: &SessionKey) -> Result<Option<LinkedParent>, String> {
        let row: Option<(String, String, String, String)> = self
            .connection
            .query_row(
                "SELECT parent_agent, parent_id, parent_name, parent_device FROM session_parents \
                 WHERE device=?1 AND agent=?2 AND id=?3",
                params![key.device, key.agent, key.id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(failed)?;
        let Some((agent, session_id, name, device)) = row else {
            return Ok(None);
        };
        let available = self
            .session(&SessionKey {
                device,
                agent: agent.clone(),
                id: session_id.clone(),
            })?
            .is_some();
        Ok(Some(LinkedParent {
            name,
            agent,
            session_id,
            available,
        }))
    }

    /// When a pull request's life began: when the previous one on its
    /// branch closed, or from the start (D-44).
    fn window_start(&self, pr: &PrRow) -> Result<u64, String> {
        let Some(created) = pr.created_at else {
            return Ok(0);
        };
        let previous: Option<i64> = self
            .connection
            .query_row(
                "SELECT MAX(COALESCE(merged_at, closed_at)) FROM prs WHERE repo=?1 AND branch=?2 \
                 AND number<>?3 AND created_at<?4",
                params![pr.repo, pr.branch, pr.number as i64, created as i64],
                |row| row.get(0),
            )
            .map_err(failed)?;
        Ok(previous.map_or(0, |at| at as u64))
    }

    /// The pull request panel's sessions, capped at [`PANEL_SESSION_LIMIT`],
    /// with the full count (B6).
    pub fn pr_panel(
        &self,
        project: &str,
        number: u64,
        local: Option<LocalFiles<'_>>,
    ) -> Result<Option<PrLinks>, String> {
        let Some(project) = self.project(project)? else {
            return Ok(None);
        };
        let Some(pr) = self.pr(&project.key, number)? else {
            return Ok(None);
        };
        let mut sessions = self.pr_lines(&project, &pr, local)?;
        let total = sessions.len();
        sessions.truncate(PANEL_SESSION_LIMIT);
        Ok(Some(PrLinks {
            issues: self.pr_issues(&pr)?,
            worktrees: self.pr_worktrees(&project.key, &pr.branch)?,
            pr,
            sessions,
            total,
        }))
    }

    /// The issue panel's sessions: the lines of every pull request the issue
    /// is linked to now, one per session, a created role winning (B34).
    pub fn issue_panel(
        &self,
        project: &str,
        issue: &str,
        local: Option<LocalFiles<'_>>,
    ) -> Result<IssueLinks, String> {
        let Some(project) = self.project(project)? else {
            return Ok(IssueLinks::default());
        };
        let prs = self.issue_prs(&project.key, &super::issue_key(issue))?;
        let pass = self.pass_of(&project)?;
        let mut sessions: Vec<LinkedSession> = Vec::new();
        for pr in &prs {
            for line in self.pr_lines_in(&pass, pr, local)? {
                match sessions.iter_mut().find(|held| {
                    held.device_id == line.device_id
                        && held.agent == line.agent
                        && held.id == line.id
                }) {
                    Some(held) => {
                        if line.role.rank() > held.role.rank() {
                            *held = line;
                        }
                    }
                    None => sessions.push(line),
                }
            }
        }
        sessions.sort_by(|left, right| {
            right
                .ended_at_unix_ms
                .cmp(&left.ended_at_unix_ms)
                .then_with(|| left.id.cmp(&right.id))
        });
        let total = sessions.len();
        sessions.truncate(PANEL_SESSION_LIMIT);
        Ok(IssueLinks {
            prs: prs.iter().map(|pr| pr.number).collect(),
            sessions,
            total,
        })
    }

    /// The pull requests a session made or worked on in a project, newest
    /// first, for its chips and `hide links session`.
    pub fn session_prs(
        &self,
        project: &ProjectRow,
        session_id: &str,
    ) -> Result<Vec<(PrRow, LinkedSession)>, String> {
        let mut found = Vec::new();
        let pass = self.pass_of(project)?;
        for pr in self.candidate_prs(&project.key)? {
            if let Some(line) = self
                .pr_lines_in(&pass, &pr, None)?
                .into_iter()
                .find(|line| line.ids.iter().any(|id| id == session_id))
            {
                found.push((pr, line));
            }
        }
        found.sort_by_key(|(pr, _)| std::cmp::Reverse(pr.number));
        Ok(found)
    }

    /// The pull requests of a project that any session could be linked to:
    /// printed or named by one, or on a branch one worked on.
    fn candidate_prs(&self, project: &str) -> Result<Vec<PrRow>, String> {
        // Each kind of evidence is read once as a set, so the answer costs one
        // pass over the evidence rather than one per pull request.
        let mut statement = self
            .connection
            .prepare_cached(&format!(
                "SELECT {PR_COLUMNS_P} FROM prs p WHERE p.project=?1 AND (\
                 p.branch IN (SELECT branch FROM session_branches) OR \
                 (p.repo, p.number) IN (SELECT COALESCE(r.repo, s.repo_name), s.number \
                 FROM session_prs s LEFT JOIN repo_names r ON r.name=s.repo_name) OR \
                 p.number IN (SELECT number FROM session_named_prs WHERE repo_name='') OR \
                 (p.repo, p.number) IN (SELECT COALESCE(r.repo, n.repo_name), n.number \
                 FROM session_named_prs n LEFT JOIN repo_names r ON r.name=n.repo_name)) \
                 ORDER BY p.number"
            ))
            .map_err(failed)?;
        statement
            .query_map([project], pr_row)
            .and_then(Iterator::collect)
            .map_err(failed)
    }

    /// The sessions that worked on a branch in a project at any time, and
    /// the pull requests made from it, for `hide links branch`.
    pub fn branch_links(
        &self,
        project: &str,
        branch: &str,
        local: Option<LocalFiles<'_>>,
    ) -> Result<Option<BranchLinks>, String> {
        let Some(row) = self.project(project)? else {
            return Ok(None);
        };
        let prs = self.prs_on_branch(project, branch)?;
        // The branch's whole life: no window, no address.
        let whole = PrRow {
            repo: row.repo.clone().unwrap_or_default(),
            number: 0,
            branch: branch.to_owned(),
            title: String::new(),
            url: String::new(),
            created_at: None,
            closed_at: None,
            merged_at: None,
        };
        let sessions = self.pr_lines(&row, &whole, local)?;
        if prs.is_empty() && sessions.is_empty() {
            return Ok(None);
        }
        Ok(Some((prs, sessions)))
    }

    /// One session's own line in a project and the pull requests it made or
    /// worked on, for `hide links session`; none when the session never
    /// worked in the project.
    pub fn session_links(
        &self,
        project: &str,
        session_id: &str,
        local: Option<LocalFiles<'_>>,
    ) -> Result<Option<SessionLinks>, String> {
        let Some(row) = self.project(project)? else {
            return Ok(None);
        };
        let prs = self.session_prs(&row, session_id)?;
        let paths = self.project_paths(&row)?;
        let mut statement = self
            .connection
            .prepare_cached(&format!(
                "SELECT {SESSION_COLUMNS} FROM sessions WHERE id=?1"
            ))
            .map_err(failed)?;
        let found: Vec<SessionRow> = statement
            .query_map(params![session_id], session_row)
            .and_then(Iterator::collect)
            .map_err(failed)?;
        let Some(session) = found.into_iter().find(|session| {
            session.interactive != Some(false) && (!prs.is_empty() || session.inside(&paths))
        }) else {
            return Ok(None);
        };
        let request = self.session_request(&session.key)?;
        let role = prs
            .iter()
            .map(|(_, line)| line.role)
            .max_by_key(|role| role.rank())
            .unwrap_or(SessionRole::Worked);
        let on_branch = prs.iter().any(|(_, line)| line.on_branch);
        let line = self
            .lines(vec![(session, role, request, on_branch)], 0, local)?
            .remove(0);
        Ok(Some((line, prs)))
    }

    fn session_request(&self, key: &SessionKey) -> Result<Option<String>, String> {
        self.connection
            .query_row(
                "SELECT last_request FROM sessions WHERE device=?1 AND agent=?2 AND id=?3",
                params![key.device, key.agent, key.id],
                |row| row.get(0),
            )
            .optional()
            .map(Option::flatten)
            .map_err(failed)
    }

    /// Forgets the over-cap state of projects the runtime no longer publishes.
    pub(super) fn forget_capacity_except(&self, current: &BTreeSet<&str>) {
        self.issue_capacity.borrow_mut().keep(current);
    }

    /// A project's counts and chips (D-45), and which of its `checkouts`
    /// (the ones it has now) hold work that landed.
    pub fn summary(
        &self,
        project: &str,
        checkouts: &[WorktreeFact],
    ) -> Result<ProjectLinkSummary, String> {
        let Some(pass) = self.pass(project)? else {
            return Ok(ProjectLinkSummary::default());
        };
        self.summary_in(&pass, checkouts, &mut PrCache::default())
    }

    /// [`LinkStore::summary`] within a publish pass for one project, reading
    /// only the pull requests `cache` does not hold.
    pub(super) fn summary_in(
        &self,
        pass: &ProjectPass,
        checkouts: &[WorktreeFact],
        cache: &mut PrCache,
    ) -> Result<ProjectLinkSummary, String> {
        let mut summary = ProjectLinkSummary::default();
        let row = &pass.project;
        let project = row.key.as_str();
        let mut by_pr: BTreeMap<u64, Vec<(String, String, String)>> = BTreeMap::new();
        let mut chips: BTreeMap<String, BTreeSet<SessionPrChip>> = BTreeMap::new();
        // Per checkout: whether a pull request its sessions worked on merged,
        // and whether one is still open.
        let mut work: BTreeMap<&str, (bool, bool)> = BTreeMap::new();
        let candidates = self.candidate_prs(project)?;
        let entries = cache.entries(pass, candidates, |pr| {
            Ok(self
                .pr_lines_in(pass, pr, None)?
                .iter()
                .map(SummaryLine::from)
                .collect())
        })?;
        for entry in &entries {
            let (pr, lines) = (&entry.pr, &entry.lines);
            if lines.is_empty() {
                continue;
            }
            summary.prs.insert(pr.number, lines.len() as u32);
            for line in lines {
                for id in &line.ids {
                    chips.entry(id.clone()).or_default().insert(SessionPrChip {
                        number: pr.number,
                        created: line.created,
                    });
                }
                // Only work counts: a session that made the pull request or
                // worked on its branch, not one that printed its address.
                if !line.worked {
                    continue;
                }
                summary
                    .pr_workers
                    .entry(pr.number)
                    .or_default()
                    .extend(line.ids.iter().cloned());
                if let Some(checkout) = line
                    .cwd
                    .as_deref()
                    .filter(|_| line.device == row.device)
                    .and_then(|cwd| deepest_checkout(checkouts, cwd))
                {
                    summary
                        .pr_checkouts
                        .entry(pr.number)
                        .or_default()
                        .insert(checkout.path.clone());
                }
                // A checkout's sessions are the ones that started in it since
                // it was added, so a worktree made again at a used path
                // inherits nothing, and one whose age is not read yet has
                // none. On a branch it weighs only that branch's pull
                // requests, so switching to a new branch starts clean.
                let checkout = line
                    .cwd
                    .as_deref()
                    .filter(|_| line.device == row.device)
                    .and_then(|cwd| deepest_checkout(checkouts, cwd))
                    .filter(|checkout| {
                        checkout.created_at_unix_ms.is_some_and(|added| {
                            line.started_at.is_some_and(|started| started >= added)
                        })
                    })
                    .filter(|checkout| checkout.branch.as_ref().is_none_or(|b| *b == pr.branch));
                if let Some(checkout) = checkout {
                    let (merged, open) = work.entry(checkout.path.as_str()).or_default();
                    *merged |= pr.merged_at.is_some();
                    *open |= pr.end().is_none();
                }
            }
            by_pr.insert(
                pr.number,
                lines
                    .iter()
                    .map(|line| (line.device.clone(), line.agent.clone(), line.id.clone()))
                    .collect(),
            );
        }
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT DISTINCT i.issue, p.number FROM pr_issues i JOIN prs p ON p.repo=i.repo \
                 AND p.number=i.number WHERE p.project=?1 AND i.end_at IS NULL",
            )
            .map_err(failed)?;
        let links: Vec<(String, i64)> = statement
            .query_map([project], |row| Ok((row.get(0)?, row.get(1)?)))
            .and_then(Iterator::collect)
            .map_err(failed)?;
        let mut issues: BTreeMap<String, BTreeSet<(String, String, String)>> = BTreeMap::new();
        for (issue, number) in links {
            if let Some(lines) = by_pr.get(&(number as u64)) {
                issues
                    .entry(issue)
                    .or_default()
                    .extend(lines.iter().cloned());
            }
        }
        summary.issues = issues
            .into_iter()
            .map(|(issue, lines)| (issue, lines.len() as u32))
            .collect();
        summary.sessions = chips
            .into_iter()
            .take(SUMMARY_SESSION_LIMIT)
            .map(|(id, chips)| {
                let mut chips: Vec<_> = chips.into_iter().collect();
                // A pull request a session made shows once, as made.
                chips.sort_by(|left, right| {
                    right
                        .number
                        .cmp(&left.number)
                        .then(right.created.cmp(&left.created))
                });
                chips.dedup_by_key(|chip| chip.number);
                (id, chips)
            })
            .collect();
        summary.landed = work
            .into_iter()
            .filter(|(_, (merged, open))| *merged && !*open)
            .map(|(checkout, _)| checkout.to_owned())
            .collect();
        Ok(summary)
    }

    /// What a summary pass reads of `sessions` beyond their own rows, so the
    /// worker recomputes only the projects a write to them can move
    /// (with-hide/hide-private#571). It mirrors what [`Self::summary_in`],
    /// [`Self::ledger_summaries_in`] and [`Self::ledger_issue_refs_in`] join a
    /// session by: its folder, the repositories of what it printed, named or
    /// reviewed, the sessions it continues (a line it now joins them in), its
    /// ancestors (whose subtree counts carry its missed work) and its children
    /// (whose parent edge its first read can rename). A session that
    /// continues it needs no walk forward: it joins a line only with members
    /// of that line, which this chain back already names. A reach past
    /// [`REACH_LIMIT`] sessions is refused, and the caller recomputes every
    /// project.
    pub(super) fn session_reach(
        &self,
        sessions: &BTreeSet<SessionIdentity>,
    ) -> Result<SessionReach, String> {
        let mut reach = SessionReach::default();
        let mut children = self
            .connection
            .prepare_cached(
                "SELECT id FROM session_parents \
                 WHERE parent_device=?1 AND parent_agent=?2 AND parent_id=?3",
            )
            .map_err(failed)?;
        let mut folders = self
            .connection
            .prepare_cached(
                "SELECT DISTINCT folder FROM session_named_prs WHERE device=?1 AND agent=?2 \
                 AND id=?3 AND repo_name='' AND folder<>''",
            )
            .map_err(failed)?;
        let mut repos = self
            .connection
            .prepare_cached(
                "SELECT DISTINCT COALESCE(r.repo, x.name) FROM (\
                 SELECT repo_name AS name FROM session_prs WHERE device=?1 AND agent=?2 AND id=?3 \
                 UNION SELECT repo_name FROM session_named_prs \
                 WHERE device=?1 AND agent=?2 AND id=?3 AND repo_name<>'' \
                 UNION SELECT repo_name FROM session_reviews WHERE device=?1 AND agent=?2 AND id=?3 \
                 UNION SELECT repo FROM ledger_sightings \
                 WHERE device=?1 AND agent=?2 AND id=?3 AND repo<>'') x \
                 LEFT JOIN repo_names r ON r.name=x.name",
            )
            .map_err(failed)?;
        let mut numbers = self
            .connection
            .prepare_cached(
                "SELECT number FROM session_prs WHERE device=?1 AND agent=?2 AND id=?3 \
                 UNION SELECT number FROM session_named_prs WHERE device=?1 AND agent=?2 AND id=?3 \
                 UNION SELECT number FROM session_reviews WHERE device=?1 AND agent=?2 AND id=?3",
            )
            .map_err(failed)?;
        let mut branches = self
            .connection
            .prepare_cached(
                "SELECT DISTINCT branch FROM session_branches WHERE device=?1 AND agent=?2 AND id=?3",
            )
            .map_err(failed)?;
        for session in sessions {
            let key = SessionKey {
                device: session.device_id.clone(),
                agent: session.agent.clone(),
                id: session.session_id.clone(),
            };
            let found: Vec<i64> = numbers
                .query_map(params![key.device, key.agent, key.id], |row| row.get(0))
                .and_then(Iterator::collect)
                .map_err(failed)?;
            reach
                .numbers
                .extend(found.into_iter().map(|number| number as u64));
            let found: Vec<String> = branches
                .query_map(params![key.device, key.agent, key.id], |row| row.get(0))
                .and_then(Iterator::collect)
                .map_err(failed)?;
            reach.branches.extend(found);
            let mut ids = BTreeSet::from([key.id.clone()]);
            // A Hide Bot thread's conversation is in the projects its record
            // names, not under a cwd (PRD bot-thread-analysis D-11).
            if key.conversation().thread().is_some() {
                let places: Option<String> = self
                    .connection
                    .query_row(
                        "SELECT places FROM ledger_threads WHERE device=?1 AND id=?2",
                        params![key.device, key.id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(failed)?;
                if let Some(places) = places {
                    let places: Vec<DevicePath> = serde_json::from_str(&places)
                        .map_err(|_| "ledger_thread_places_invalid".to_owned())?;
                    reach.places.extend(places);
                }
            }
            if let Some(row) = self.session(&key)? {
                if let Some(cwd) = row.cwd {
                    reach.places.push((key.device.clone(), cwd));
                }
                // The chain `chain_root` walks back, as far as it walks.
                let mut next = row.continues;
                for _ in 0..20 {
                    let Some(id) = next else { break };
                    if !ids.insert(id.clone()) {
                        break;
                    }
                    next = self
                        .session(&SessionKey {
                            device: key.device.clone(),
                            agent: key.agent.clone(),
                            id,
                        })?
                        .and_then(|row| row.continues);
                }
            }
            let mut held = key.clone();
            let mut walked = BTreeSet::from([key.clone()]);
            for _ in 0..32 {
                let parent: Option<SessionKey> = self
                    .connection
                    .query_row(
                        "SELECT parent_device, parent_agent, parent_id FROM session_parents \
                         WHERE device=?1 AND agent=?2 AND id=?3",
                        params![held.device, held.agent, held.id],
                        |row| {
                            Ok(SessionKey {
                                device: row.get(0)?,
                                agent: row.get(1)?,
                                id: row.get(2)?,
                            })
                        },
                    )
                    .optional()
                    .map_err(failed)?;
                let Some(parent) = parent else { break };
                if !walked.insert(parent.clone()) {
                    break;
                }
                ids.insert(parent.id.clone());
                held = parent;
            }
            let found: Vec<String> = children
                .query_map(params![key.device, key.agent, key.id], |row| row.get(0))
                .and_then(Iterator::collect)
                .map_err(failed)?;
            ids.extend(found);
            if ids.len() > REACH_LIMIT {
                return Err("links_reach_capacity".to_owned());
            }
            reach.ids.extend(ids);
            let found: Vec<String> = folders
                .query_map(params![key.device, key.agent, key.id], |row| row.get(0))
                .and_then(Iterator::collect)
                .map_err(failed)?;
            reach
                .places
                .extend(found.into_iter().map(|folder| (key.device.clone(), folder)));
            let found: Vec<String> = repos
                .query_map(params![key.device, key.agent, key.id], |row| row.get(0))
                .and_then(Iterator::collect)
                .map_err(failed)?;
            reach.repos.extend(found);
        }
        let mut owners = self
            .connection
            .prepare_cached("SELECT DISTINCT project FROM prs WHERE repo=?1")
            .map_err(failed)?;
        for repo in &reach.repos {
            let found: Vec<String> = owners
                .query_map([repo], |row| row.get(0))
                .and_then(Iterator::collect)
                .map_err(failed)?;
            reach.owners.extend(found);
        }
        Ok(reach)
    }
}

/// The most sessions one changed session's reach may name; past it the
/// summary pass recomputes every project rather than place it.
pub(super) const REACH_LIMIT: usize = 256;

/// What a summary pass reads of changed sessions outside their own rows
/// ([`LinkStore::session_reach`]).
#[derive(Debug, Default)]
pub(super) struct SessionReach {
    /// The ids of the sessions whose lines or work rows a change to them can
    /// move: each one, the sessions it continues, its ancestors and children.
    pub(super) ids: BTreeSet<String>,
    /// The folders they work in or named a pull request from by number
    /// alone, each on its device.
    pub(super) places: Vec<DevicePath>,
    /// The repositories (the record's keys) of the pull requests and issues
    /// they printed, named or reviewed.
    pub(super) repos: BTreeSet<String>,
    /// The projects holding a pull request of one of those repositories.
    pub(super) owners: BTreeSet<String>,
    /// The numbers of the pull requests they printed, named or reviewed.
    pub(super) numbers: BTreeSet<u64>,
    /// The branches they worked on.
    pub(super) branches: BTreeSet<String>,
}

impl SessionReach {
    /// Whether it reaches nothing.
    pub(super) fn is_empty(&self) -> bool {
        self.ids.is_empty() && self.numbers.is_empty() && self.branches.is_empty()
    }
}

/// The checkout a session in `cwd` worked in: the deepest one holding it, so
/// a worktree inside another checkout keeps its own sessions.
fn deepest_checkout<'a>(checkouts: &'a [WorktreeFact], cwd: &str) -> Option<&'a WorktreeFact> {
    checkouts
        .iter()
        .filter(|checkout| within(cwd, &checkout.path))
        .max_by_key(|checkout| checkout.path.trim_end_matches('/').len())
}

/// The pull requests a session's tool calls named (`hide_session::NamedPr`):
/// `repo_name` is empty for a number named alone, which belongs to the
/// project whose folder `folder` (empty: the session's own) lies in, and
/// `host` names the host whose command named it ([`NAMED_HOST`]). Version
/// 10, keyed by its host since version 18; a store a test rolled back to an
/// earlier version may still hold it.
const NAMED_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS session_named_prs(device TEXT NOT NULL, agent TEXT NOT NULL, id TEXT NOT NULL,
    file TEXT NOT NULL, repo_name TEXT NOT NULL, number INTEGER NOT NULL, folder TEXT NOT NULL,
    at INTEGER NOT NULL, request TEXT, host TEXT NOT NULL DEFAULT '',
    PRIMARY KEY(device, agent, id, host, repo_name, number, folder));
CREATE INDEX IF NOT EXISTS session_named_prs_number ON session_named_prs(number);
";

/// A record older than version 10 kept no named pull requests: every file it
/// read is read again from its start, and the last 90 days are listed again,
/// on this machine and each device, so the sessions in them get theirs. A
/// read from the start replaces what the file said before (B37), and the
/// first fill stays done, so nothing on screen waits for it.
const NAMED_REREAD: &str = "
UPDATE cursors SET checkpoint=NULL, stamp='';
DELETE FROM meta WHERE key='listed_at' OR key LIKE 'listed_at:%';
";

/// The host whose command named a change request (version 18,
/// `hide_session::NamedPr::host`) is part of what a named reference is:
/// `gh pr view 7` and `glab mr view 7` in one session are two rows, and a
/// number named alone belongs only to a project of its host. SQLite cannot
/// change a primary key in place, so the table is built again with the
/// host in its key and every row copied; a row from before it is empty,
/// which reads as the host every reference from before hosts belongs to
/// (`CodeHosts::before_hosts`), so nothing is read again. A store a test
/// rolled back may already hold the column, whose values are kept.
fn named_host(host_column: bool) -> String {
    let host = if host_column { "host" } else { "''" };
    format!(
        "CREATE TABLE session_named_prs_keyed(device TEXT NOT NULL, agent TEXT NOT NULL, \
         id TEXT NOT NULL, file TEXT NOT NULL, repo_name TEXT NOT NULL, number INTEGER NOT NULL, \
         folder TEXT NOT NULL, at INTEGER NOT NULL, request TEXT, host TEXT NOT NULL DEFAULT '', \
         PRIMARY KEY(device, agent, id, host, repo_name, number, folder)); \
         INSERT INTO session_named_prs_keyed(device,agent,id,file,repo_name,number,folder,at,request,host) \
         SELECT device,agent,id,file,repo_name,number,folder,at,request,{host} FROM session_named_prs; \
         DROP TABLE session_named_prs; \
         ALTER TABLE session_named_prs_keyed RENAME TO session_named_prs; \
         CREATE INDEX IF NOT EXISTS session_named_prs_number ON session_named_prs(number);"
    )
}

/// Whether the named references' table exists and keys a row by its host.
fn named_keyed_by_host(connection: &Connection) -> Result<(bool, bool, bool), OpenFailure> {
    connection
        .query_row(
            "SELECT count(*) > 0, \
                    coalesce(sum(name='host'), 0) > 0, \
                    coalesce(sum(name='host' AND pk > 0), 0) > 0 \
             FROM pragma_table_info('session_named_prs')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(classify)
}

/// When a Hide pane first carried each session (version 11), the durable
/// point a `hide_agent_started` statistic is sent from. Every session the
/// store already holds counts as carried, so an upgrade sends nothing. A
/// store a test rolled back to an earlier version may already hold the column.
const PANE_SEEN_COLUMN: &str = "ALTER TABLE sessions ADD COLUMN pane_first_at INTEGER;";
const PANE_SEEN_MARK: &str = "UPDATE sessions SET pane_first_at=COALESCE(started_at, ended_at, 0) WHERE pane_first_at IS NULL;";

/// Which printed addresses their creating call gave back (version 12,
/// `hide_session::links::PrMark::made`). A record older than that never
/// asked, so every file is read again as [`NAMED_REREAD`] does, and a pull
/// request a session made is found made whatever the clocks said; a store a
/// test rolled back may already hold the column.
const MADE_COLUMN: &str = "ALTER TABLE session_prs ADD COLUMN made INTEGER NOT NULL DEFAULT 0;";

/// The sessions a pull request's pre-check started (version 13, PRD
/// pr-review-status D-17): added, nothing dropped or rewritten.
const REVIEW_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS session_reviews(device TEXT NOT NULL, agent TEXT NOT NULL, id TEXT NOT NULL,
    repo_name TEXT NOT NULL, number INTEGER NOT NULL, at INTEGER NOT NULL,
    PRIMARY KEY(device, agent, id, repo_name, number));
CREATE INDEX IF NOT EXISTS session_reviews_pr ON session_reviews(repo_name, number);
";

/// The project ids a node conversion or a core move gave new ids, so the
/// old session search file's `policy`, which is never written (D-20), still
/// names each project's Copied history days. Version 4.
const RETENTION_ALIAS_SCHEMA: &str = "
CREATE TABLE retention_aliases(old TEXT PRIMARY KEY, new TEXT NOT NULL);
";

fn migrate(connection: &Connection) -> Result<(), OpenFailure> {
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(classify)?;
    if !(0..=SCHEMA_VERSION).contains(&version) {
        return Err(OpenFailure::Newer);
    }
    // Each added by its column, so a store an earlier build of version 20
    // made takes it too (`ledger::NAME_READ_SCHEMA`,
    // `ledger::ASK_QUOTE_TIME_SCHEMA`).
    let name_reads = if has_column(connection, "ledger_titles", "hide_over_read")? {
        ""
    } else {
        ledger::NAME_READ_SCHEMA
    };
    let quote_times = if has_column(connection, "ledger_missed", "quote_at")? {
        ""
    } else {
        ledger::ASK_QUOTE_TIME_SCHEMA
    };
    if version == SCHEMA_VERSION && !(name_reads.is_empty() && quote_times.is_empty()) {
        connection
            .execute_batch(&format!(
                "BEGIN IMMEDIATE; {name_reads} {quote_times} COMMIT;"
            ))
            .map_err(|error| {
                let _ = connection.execute_batch("ROLLBACK");
                classify(error)
            })?;
    }
    if version < SCHEMA_VERSION {
        let initial = if version == 0 { SCHEMA } else { "" };
        let work_ledger = if version < 2 { ledger::SCHEMA } else { "" };
        let origins = if version < 3 {
            ledger::ORIGIN_SCHEMA
        } else {
            ""
        };
        let aliases = if version < 4 {
            RETENTION_ALIAS_SCHEMA
        } else {
            ""
        };
        let backlog = if version < 4 {
            ledger::BACKLOG_SCHEMA
        } else {
            ""
        };
        // Version 15 stops reading and writing the passive direct-input facts
        // the hooks' direct observation kept from version 5 on. Their table
        // stays as it is, unread: an upgrade deletes nothing the operator
        // kept, and its retirement is a later release's step.
        let metadata = if version < 6 {
            ledger::METADATA_SCHEMA
        } else {
            ""
        };
        let flows = if version < 7 { ledger::FLOW_SCHEMA } else { "" };
        let closed_flows = if version < 8 {
            ledger::CLOSED_FLOW_SCHEMA
        } else {
            ""
        };
        let plans = if version < 9 { ledger::PLAN_SCHEMA } else { "" };
        let named = if version < 10 { NAMED_SCHEMA } else { "" };
        let reviews = if version < 13 { REVIEW_SCHEMA } else { "" };
        // A test that rolls a store back to an earlier version keeps the
        // columns, as an earlier `made` does.
        let folds = if version >= 16
            || (version > 0 && has_column(connection, "ledger_missed", "operator_only")?)
        {
            ""
        } else {
            ledger::ASK_FOLD_SCHEMA
        };
        let reopens = if version >= 17
            || (version > 0 && has_column(connection, "ledger_missed", "reopened")?)
        {
            ""
        } else {
            ledger::ASK_REOPEN_SCHEMA
        };
        let quotes = if version >= 19
            || (version > 0 && has_column(connection, "ledger_missed", "quote")?)
        {
            ""
        } else {
            ledger::ASK_QUOTE_SCHEMA
        };
        let names = if version >= 20
            || (version > 0 && has_column(connection, "ledger_titles", "hide_name")?)
        {
            ""
        } else {
            ledger::NAME_SCHEMA
        };
        // A store before version 12 is read again for `made`, which also
        // gives one before version 10 its named pull requests; one before
        // version 14 for the sessions' `git commit` calls (PRD
        // project-panel-results D-20), which a task's `main 커밋` reads.
        let reread = if (1..14).contains(&version) {
            NAMED_REREAD
        } else {
            ""
        };
        let made =
            if version >= 12 || (version > 0 && has_column(connection, "session_prs", "made")?) {
                ""
            } else {
                MADE_COLUMN
            };
        // A table older than version 10 is made keyed by its host
        // ([`NAMED_SCHEMA`]); a later one is built again unless it already is.
        let (named_held, host_column, keyed) = named_keyed_by_host(connection)?;
        let named_host = if named_held && !keyed {
            named_host(host_column)
        } else {
            String::new()
        };
        let pane_seen = if version >= 11 {
            String::new()
        } else if version > 0 && has_column(connection, "sessions", "pane_first_at")? {
            PANE_SEEN_MARK.to_owned()
        } else {
            format!("{PANE_SEEN_COLUMN} {PANE_SEEN_MARK}")
        };
        connection
            .execute_batch(&format!(
                "BEGIN IMMEDIATE; {initial} {work_ledger} {origins} {backlog} {aliases} {metadata} {flows} {closed_flows} {plans} {named} {reviews} {made} {reread} {pane_seen} {folds} {reopens} {quotes} {quote_times} {names} {name_reads} {named_host} PRAGMA user_version={SCHEMA_VERSION}; COMMIT;"
            ))
            .map_err(|error| {
                let _ = connection.execute_batch("ROLLBACK");
                classify(error)
            })?;
    }
    // Added by its table at any version (`ledger::THREAD_SCHEMA`).
    connection
        .execute_batch(ledger::THREAD_SCHEMA)
        .map_err(classify)?;
    name_read_files(connection)
}

fn has_column(connection: &Connection, table: &str, column: &str) -> Result<bool, OpenFailure> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2)",
            [table, column],
            |row| row.get(0),
        )
        .map_err(classify)
}

/// The pull requests a read's tool calls named, joined to session `id`. The
/// earliest call stands, with the request before it.
fn apply_named(
    tx: &Transaction<'_>,
    device: &str,
    agent: &str,
    id: &str,
    path: &str,
    facts: &hide_session::links::LinkFacts,
    before: Option<&String>,
) -> Result<(), String> {
    if facts.named_capped > 0 {
        crate::diagnostic!(serde_json::json!({
            "component": "links", "kind": "read.named_capped",
            "device_id": device, "agent": agent, "session_id": id,
            "dropped": facts.named_capped,
        }));
    }
    let mut held: i64 = tx
        .query_row(
            "SELECT count(*) FROM session_named_prs WHERE device=?1 AND agent=?2 AND id=?3",
            [device, agent, id],
            |row| row.get(0),
        )
        .map_err(failed)?;
    let hosts = crate::code_host::CodeHosts::STANDARD;
    for mark in &facts.named {
        // The record names a repository by its host's record name, and
        // keeps change requests only on a server their host names, as it
        // does a printed address (`PullRequestSnapshot::sighting_key`):
        // GitHub's record name drops the server, so an Enterprise server's
        // `acme/app` would read as github.com's. A name the registry does
        // not read (a newer node's host) is kept by nothing either, never
        // guessed.
        let repo_name = match mark.pr.repository.as_deref() {
            None => String::new(),
            Some(name) => match hosts
                .repository(name)
                .filter(|(_, repository)| hosts.on_named_server(repository))
                .and_then(|(_, repository)| hosts.record_name(&repository))
            {
                Some(record) => record,
                None => {
                    crate::diagnostic!(serde_json::json!({
                        "component": "links", "kind": "session.named_unkept",
                        "device_id": device, "agent": agent, "session_id": id,
                    }));
                    continue;
                }
            },
        };
        let host = mark.pr.host.as_deref().unwrap_or_default();
        let folder = mark.pr.folder.as_deref().unwrap_or_default();
        let known = tx
            .query_row(
                "SELECT 1 FROM session_named_prs WHERE device=?1 AND agent=?2 AND id=?3 \
                 AND host=?4 AND repo_name=?5 AND number=?6 AND folder=?7",
                params![
                    device,
                    agent,
                    id,
                    host,
                    repo_name,
                    mark.pr.number as i64,
                    folder
                ],
                |_| Ok(()),
            )
            .optional()
            .map_err(failed)?
            .is_some();
        if !known && held >= SESSION_NAMED_LIMIT as i64 {
            crate::diagnostic!(serde_json::json!({
                "component": "links", "kind": "session.named_limit",
                "device_id": device, "agent": agent, "session_id": id,
            }));
            break;
        }
        tx.execute(
            "INSERT INTO session_named_prs(device,agent,id,file,repo_name,number,folder,at,request,host) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(device,agent,id,host,repo_name,number,folder) DO UPDATE SET \
             request=CASE WHEN excluded.at < at THEN excluded.request ELSE request END, \
             at=MIN(at, excluded.at)",
            params![
                device,
                agent,
                id,
                path,
                repo_name,
                mark.pr.number as i64,
                folder,
                mark.at_unix_ms as i64,
                mark.request.as_ref().or(before),
                host,
            ],
        )
        .map_err(failed)?;
        if !known {
            held += 1;
        }
    }
    Ok(())
}

/// The record's key for a repository GitHub named: its id when GitHub gave
/// one, so a rename keeps every row (B28), else its name.
fn name_repo(tx: &Transaction<'_>, name: &str, id: Option<&str>) -> Result<String, String> {
    let name = name.to_ascii_lowercase();
    let Some(id) = id else {
        return repo_of_name(tx, &name);
    };
    let repo = format!("id:{id}");
    let previous = repo_of_name(tx, &name)?;
    tx.execute(
        "INSERT INTO repo_names VALUES(?1,?2) ON CONFLICT(name) DO UPDATE SET repo=excluded.repo",
        [&name, &repo],
    )
    .map_err(failed)?;
    if previous != repo {
        // Rows keyed by the name before its id was known move to the id.
        for table in ["prs", "pr_issues"] {
            tx.execute(
                &format!("UPDATE OR REPLACE {table} SET repo=?1 WHERE repo=?2"),
                [&repo, &previous],
            )
            .map_err(failed)?;
        }
        tx.execute(
            "UPDATE projects SET repo=?1 WHERE repo=?2",
            [&repo, &previous],
        )
        .map_err(failed)?;
    }
    Ok(repo)
}

fn repo_of_name(tx: &Transaction<'_>, name: &str) -> Result<String, String> {
    let name = name.to_ascii_lowercase();
    Ok(tx
        .query_row(
            "SELECT repo FROM repo_names WHERE name=?1",
            [&name],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?
        .unwrap_or(name))
}

fn issues_open(
    tx: &Transaction<'_>,
    repo: &str,
    number: u64,
    source: IssueSource,
) -> Result<Vec<String>, String> {
    let mut statement = tx
        .prepare_cached(
            "SELECT issue FROM pr_issues WHERE repo=?1 AND number=?2 AND source=?3 AND end_at IS NULL",
        )
        .map_err(failed)?;
    statement
        .query_map(params![repo, number as i64, source.as_str()], |row| {
            row.get(0)
        })
        .and_then(Iterator::collect)
        .map_err(failed)
}

/// The parent side of a lineage edge, named as the record names sessions.
struct Parent {
    device: String,
    agent: String,
    id: String,
    name: String,
}

/// What the record calls the session a fact names by `reference`.
///
/// The record calls a session what its reader calls it: the id in the
/// session's own records. The engine reports a Pi or omp session as its file, so a
/// fact can name a session by a path; once the reader has read that file, its
/// cursor holds the reader's name for it. A reference no read file answers
/// is kept as it is: either it is already that name, or it is a file not read
/// yet (Pi writes its file at the first message), whose edges [`name_file`]
/// moves when the reader first names it.
fn session_name(
    tx: &Transaction<'_>,
    device: &str,
    agent: &str,
    reference: &str,
) -> Result<String, String> {
    Ok(tx
        .query_row(
            "SELECT session FROM cursors WHERE device=?1 AND path=?2 AND agent=?3 \
             AND session IS NOT NULL",
            params![device, reference, agent],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?
        .unwrap_or_else(|| reference.to_owned()))
}

/// Records `child` as started by `parent`. A parent learned after the
/// child's requests were recorded makes its first request the parent's and
/// retracts what was judged as the operator's.
fn record_parent(
    tx: &Transaction<'_>,
    child: &SessionIdentity,
    parent: &Parent,
) -> Result<(), String> {
    let changed = tx
        .query_row(
            "SELECT parent_device,parent_agent,parent_id,parent_name FROM session_parents \
             WHERE device=?1 AND agent=?2 AND id=?3",
            params![child.device_id, child.agent, child.session_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            },
        )
        .optional()
        .map_err(failed)?
        .is_none_or(|(device, agent, id, name)| {
            device != parent.device
                || agent != parent.agent
                || id != parent.id
                || name != parent.name
        });
    tx.execute(
        "INSERT INTO session_parents VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(device,agent,id) \
         DO UPDATE SET parent_agent=excluded.parent_agent, parent_id=excluded.parent_id, \
         parent_name=excluded.parent_name,parent_device=excluded.parent_device",
        params![
            child.device_id,
            child.agent,
            child.session_id,
            parent.agent,
            parent.id,
            parent.name,
            parent.device,
        ],
    )
    .map_err(failed)?;
    tx.execute(
        "UPDATE ledger_requests SET author=?4 WHERE device=?1 AND agent=?2 AND id=?3 AND offset=(SELECT MIN(offset) FROM ledger_requests WHERE device=?1 AND agent=?2 AND id=?3)",
        params![
            child.device_id,
            child.agent,
            child.session_id,
            serde_json::to_string(&crate::links::ledger::WorkAuthor::Parent)
                .map_err(|_| "ledger_value_invalid")?
        ],
    )
    .map_err(failed)?;
    ledger::retract_operator_work(tx, child)?;
    tx.execute(
        "DELETE FROM ledger_requests WHERE device=?1 AND agent=?2 AND id=?3 AND author=?4",
        params![
            child.device_id,
            child.agent,
            child.session_id,
            "\"operator\""
        ],
    )
    .map_err(failed)?;
    if changed {
        // Lineage arrived after the first catalog read: rescan only
        // this session through its existing bounded reader.
        tx.execute(
            "UPDATE cursors SET stamp='',checkpoint=NULL WHERE device=?1 AND agent=?2 AND session=?3",
            params![child.device_id, child.agent, child.session_id],
        )
        .map_err(failed)?;
        tx.execute(
            "DELETE FROM ledger_excluded WHERE device=?1 AND agent=?2 AND id=?3",
            params![child.device_id, child.agent, child.session_id],
        )
        .map_err(failed)?;
    }
    Ok(())
}

/// The reader named the file `path` as session `id`: an edge recorded under
/// the file before it was read moves to that name, as it would have been
/// recorded had the read come first.
fn name_file(
    tx: &Transaction<'_>,
    device: &str,
    agent: &str,
    path: &str,
    id: &str,
) -> Result<(), String> {
    tx.execute(
        "UPDATE OR REPLACE session_parents SET parent_id=?4 \
         WHERE parent_device=?1 AND parent_agent=?2 AND parent_id=?3",
        params![device, agent, path, id],
    )
    .map_err(failed)?;
    let parent = tx
        .query_row(
            "SELECT parent_device,parent_agent,parent_id,parent_name FROM session_parents \
             WHERE device=?1 AND agent=?2 AND id=?3",
            params![device, agent, path],
            |r| {
                Ok(Parent {
                    device: r.get(0)?,
                    agent: r.get(1)?,
                    id: r.get(2)?,
                    name: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(failed)?;
    let Some(parent) = parent else {
        return Ok(());
    };
    tx.execute(
        "DELETE FROM session_parents WHERE device=?1 AND agent=?2 AND id=?3",
        params![device, agent, path],
    )
    .map_err(failed)?;
    record_parent(
        tx,
        &SessionIdentity {
            device_id: device.to_owned(),
            agent: agent.to_owned(),
            session_id: id.to_owned(),
        },
        &parent,
    )
}

/// The `meta` key of the edges' naming: `1` once every edge recorded under a
/// file the reader had read is under the reader's name. An older build reads
/// the same tables, so the store's schema version stays where it is.
const SESSION_NAMES: &str = "session_names";

/// Moves the edges an earlier build recorded under a Pi or omp session's file
/// to the reader's name for it, once.
fn name_read_files(connection: &Connection) -> Result<(), OpenFailure> {
    let done: Option<String> = connection
        .query_row(
            "SELECT value FROM meta WHERE key=?1",
            [SESSION_NAMES],
            |row| row.get(0),
        )
        .optional()
        .map_err(classify)?;
    if done.as_deref() == Some("1") {
        return Ok(());
    }
    let tx = connection.unchecked_transaction().map_err(classify)?;
    let files = {
        let mut statement = tx
            .prepare(
                "SELECT c.device,c.agent,c.path,c.session FROM session_parents p JOIN cursors c \
                 ON c.device=p.device AND c.path=p.id AND c.agent=p.agent \
                 WHERE c.session IS NOT NULL \
                 UNION SELECT c.device,c.agent,c.path,c.session FROM session_parents p \
                 JOIN cursors c ON c.device=p.parent_device AND c.path=p.parent_id \
                 AND c.agent=p.parent_agent WHERE c.session IS NOT NULL",
            )
            .map_err(classify)?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(classify)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(classify)?
    };
    for (device, agent, path, id) in &files {
        name_file(&tx, device, agent, path, id).map_err(OpenFailure::Failed)?;
    }
    tx.execute(
        "INSERT INTO meta VALUES(?1,'1') ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [SESSION_NAMES],
    )
    .map_err(classify)?;
    tx.commit().map_err(classify)?;
    if !files.is_empty() {
        crate::diagnostic!(serde_json::json!({
            "component": "links", "kind": "store.session_names_moved", "files": files.len(),
        }));
    }
    Ok(())
}

/// Where the last read of a file stopped, and what it knew of the file.
struct CursorRow {
    checkpoint: Option<String>,
    last_branch: Option<String>,
    session: Option<String>,
    subagent: bool,
}

fn upsert_session(
    tx: &Transaction<'_>,
    device: &str,
    agent: &str,
    id: &str,
    path: &str,
    facts: &hide_session::links::LinkFacts,
) -> Result<(), String> {
    // A subagent's file adds its activity to its parent's line and nothing
    // that names the parent's own file or request (D-28).
    let main = !facts.subagent;
    let (request_at, request) = facts
        .last_request
        .clone()
        .filter(|_| main)
        .map_or((None, None), |(at, text)| (Some(at as i64), Some(text)));
    tx.execute(
        "INSERT INTO sessions(device,agent,id,path,cwd,interactive,started_at,ended_at,\
         first_parent_uuid,last_uuid,forked_from,last_request,last_request_at,file_gone) \
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,0) ON CONFLICT(device,agent,id) DO UPDATE SET \
         path=COALESCE(excluded.path,path), cwd=COALESCE(excluded.cwd,cwd), \
         interactive=COALESCE(excluded.interactive,interactive), \
         started_at=MIN(COALESCE(started_at,excluded.started_at),COALESCE(excluded.started_at,started_at)), \
         ended_at=MAX(COALESCE(ended_at,excluded.ended_at),COALESCE(excluded.ended_at,ended_at)), \
         first_parent_uuid=COALESCE(first_parent_uuid,excluded.first_parent_uuid), \
         last_uuid=COALESCE(excluded.last_uuid,last_uuid), \
         forked_from=COALESCE(excluded.forked_from,forked_from), \
         last_request=CASE WHEN excluded.last_request_at>=COALESCE(last_request_at,0) \
           THEN excluded.last_request ELSE last_request END, \
         last_request_at=MAX(COALESCE(last_request_at,0),COALESCE(excluded.last_request_at,0)), \
         file_gone=CASE WHEN excluded.path IS NULL THEN file_gone ELSE 0 END",
        params![
            device,
            agent,
            id,
            main.then_some(path),
            facts.cwd.as_deref().filter(|_| main),
            facts.interactive.filter(|_| main),
            facts.first_at_unix_ms.map(|at| at as i64),
            facts.last_at_unix_ms.map(|at| at as i64),
            facts.first_parent_uuid.as_deref().filter(|_| main),
            facts.last_uuid.as_deref().filter(|_| main),
            facts.forked_from.as_deref().filter(|_| main),
            request,
            request_at,
        ],
    )
    .map_err(failed)?;
    Ok(())
}

/// A session whose first record answers another's last continues it (B17).
fn link_continuations(tx: &Transaction<'_>, device: &str) -> Result<(), String> {
    tx.execute(
        "UPDATE sessions SET continues=(SELECT p.id FROM sessions p WHERE p.device=sessions.device \
         AND p.agent=sessions.agent AND p.last_uuid=sessions.first_parent_uuid AND p.id<>sessions.id \
         LIMIT 1) WHERE device=?1 AND continues IS NULL AND first_parent_uuid IS NOT NULL",
        [device],
    )
    .map_err(failed)?;
    Ok(())
}

/// A session's work on a branch inside a pull request's life: its first
/// and last time there and its last request then.
struct BranchWork {
    first: u64,
    last: u64,
    request: Option<(u64, String)>,
}

/// One `session_branches` row: who, first, last, request, its time.
type SpanRow = (SessionKey, u64, u64, Option<String>, Option<i64>);

/// A branch's pull requests and the sessions that worked on it.
pub type BranchLinks = (Vec<PrRow>, Vec<LinkedSession>);

/// A session's own line and the pull requests it is on, each with its line.
pub type SessionLinks = (LinkedSession, Vec<(PrRow, LinkedSession)>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct SessionKey {
    device: String,
    agent: String,
    id: String,
}

impl SessionKey {
    /// What this conversation is.
    pub(in crate::links) fn conversation(&self) -> crate::links::ledger::Conversation<&Self> {
        crate::links::ledger::Conversation::stored(&self.agent, &self.id, self)
    }

    fn identity(self) -> SessionIdentity {
        SessionIdentity {
            device_id: self.device,
            agent: self.agent,
            session_id: self.id,
        }
    }
}

/// A session the archive holds, which retention answers for even when the
/// record has no line of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchivedSession {
    pub session: SessionIdentity,
    pub project_root: String,
    pub archived_at_unix_ms: u64,
}

/// A folder on a device.
pub(super) type DevicePath = (String, String);

impl SessionRow {
    /// The session worked in one of `paths`, on that path's device.
    fn inside(&self, paths: &[DevicePath]) -> bool {
        self.cwd.as_deref().is_some_and(|cwd| {
            paths
                .iter()
                .any(|(device, path)| *device == self.key.device && within(cwd, path))
        })
    }
}

/// One `session_named_prs` row with its session's folder.
struct NamedRow {
    key: SessionKey,
    repo_name: String,
    /// The key of the host whose command named it; empty from before hosts.
    host: String,
    folder: String,
    at: u64,
    request: Option<String>,
    cwd: Option<String>,
}

/// The project whose registered place holding `place` on `device` is the
/// deepest, so a folder inside a project nested in another is the inner one's.
pub(super) fn deepest_owner<'a, K>(
    places: &'a [(K, DevicePath)],
    device: &str,
    place: &str,
) -> Option<&'a K> {
    places
        .iter()
        .filter(|(_, (at, path))| at == device && within(place, path))
        .max_by_key(|(_, (_, path))| path.trim_end_matches('/').len())
        .map(|(key, _)| key)
}

#[cfg(test)]
thread_local! {
    /// How many times this thread read every project's registered places.
    static PLACES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times this thread read every project's registered places.
#[cfg(test)]
fn places_read() -> usize {
    PLACES_READ.with(std::cell::Cell::get)
}

/// What a pass over one project's pull requests reads once: the project row,
/// its places and fences (every project's registered places among them), and
/// the repository names. The publish and prune passes ask for these on every
/// pull request, so each is read once per project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProjectPass {
    project: ProjectRow,
    /// The folders the project's sessions work in, each on its device.
    paths: Vec<DevicePath>,
    fences: Fences,
    /// Each repository's names, in the table's own order.
    names: BTreeMap<String, Vec<String>>,
}

impl ProjectPass {
    /// The folders the project's sessions work in, each on its device.
    pub(super) fn paths(&self) -> &[DevicePath] {
        &self.paths
    }

    /// The project's key.
    pub(super) fn project_key(&self) -> &str {
        &self.project.key
    }

    /// The project's repository, as the record keys it.
    pub(super) fn repo(&self) -> Option<&str> {
        self.project.repo.as_deref()
    }

    /// The names a pull request's repository goes by: the table's, then its
    /// own name when the table does not hold it.
    fn repo_names(&self, repo: &str) -> Vec<String> {
        let mut names = self.names.get(repo).cloned().unwrap_or_default();
        if !repo.starts_with("id:") && !names.iter().any(|name| name == repo) {
            names.push(repo.to_owned());
        }
        names
    }
}

/// What keeps a learned place (a folder a session printed this project's
/// pull request from) to this project: a folder holding any project's
/// registered place, or lying inside another project's, is not this one's.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Fences {
    /// The project's key.
    project: String,
    /// Every project's registered places, this one's included, each with its
    /// project's key: what the fences and a number named alone are judged by.
    registered: Vec<(String, DevicePath)>,
}

impl Fences {
    fn admit(&self, (device, cwd): &DevicePath) -> bool {
        !self.registered.iter().any(|(key, (at, path))| {
            at == device && (within(path, cwd) || (*key != self.project && within(cwd, path)))
        })
    }
}

struct SessionRow {
    key: SessionKey,
    path: Option<String>,
    cwd: Option<String>,
    interactive: Option<bool>,
    started_at: Option<u64>,
    ended_at: Option<u64>,
    continues: Option<String>,
    file_gone: bool,
}

const SESSION_COLUMNS: &str =
    "device, agent, id, path, cwd, interactive, started_at, ended_at, continues, file_gone";

fn session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SessionRow> {
    Ok(SessionRow {
        key: SessionKey {
            device: row.get(0)?,
            agent: row.get(1)?,
            id: row.get(2)?,
        },
        path: row.get(3)?,
        cwd: row.get(4)?,
        interactive: row.get::<_, Option<i64>>(5)?.map(|value| value != 0),
        started_at: row.get::<_, Option<i64>>(6)?.map(|at| at as u64),
        ended_at: row.get::<_, Option<i64>>(7)?.map(|at| at as u64),
        continues: row.get(8)?,
        file_gone: row.get::<_, i64>(9)? != 0,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProjectRow {
    pub key: String,
    pub device: String,
    pub root: String,
    #[serde(skip)]
    pub repo: Option<String>,
    /// `owner/name` as GitHub last answered it.
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PrRow {
    #[serde(skip)]
    pub repo: String,
    pub number: u64,
    pub branch: String,
    pub title: String,
    pub url: String,
    pub created_at: Option<u64>,
    pub closed_at: Option<u64>,
    pub merged_at: Option<u64>,
}

impl PrRow {
    /// When the pull request's life ended, merged or closed.
    pub fn end(&self) -> Option<u64> {
        self.merged_at.or(self.closed_at)
    }

    /// Its lifecycle as the record knows it: merged, closed, else open.
    pub fn badge(&self) -> crate::model::PullRequestBadge {
        use crate::model::PullRequestBadge;
        if self.merged_at.is_some() {
            PullRequestBadge::Merged
        } else if self.closed_at.is_some() {
            PullRequestBadge::Closed
        } else {
            PullRequestBadge::Open
        }
    }
}

const PR_COLUMNS: &str = "repo, number, branch, title, url, created_at, closed_at, merged_at";
const PR_COLUMNS_P: &str =
    "p.repo, p.number, p.branch, p.title, p.url, p.created_at, p.closed_at, p.merged_at";

fn pr_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PrRow> {
    Ok(PrRow {
        repo: row.get(0)?,
        number: row.get::<_, i64>(1)? as u64,
        branch: row.get(2)?,
        title: row.get(3)?,
        url: row.get(4)?,
        created_at: row.get::<_, Option<i64>>(5)?.map(|at| at as u64),
        closed_at: row.get::<_, Option<i64>>(6)?.map(|at| at as u64),
        merged_at: row.get::<_, Option<i64>>(7)?.map(|at| at as u64),
    })
}

/// One pull request as the record holds it, with its sessions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrLinks {
    pub pr: PrRow,
    pub issues: Vec<LinkedIssue>,
    pub worktrees: Vec<String>,
    pub sessions: Vec<LinkedSession>,
    pub total: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IssueLinks {
    pub prs: Vec<u64>,
    pub sessions: Vec<LinkedSession>,
    pub total: usize,
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
