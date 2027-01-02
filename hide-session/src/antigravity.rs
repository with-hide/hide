//! Antigravity CLI (agy) conversations: one transcript per conversation at
//! `brain/<id>/.system_generated/logs/transcript_full.jsonl`, and agy's
//! conversation index `conversation_summaries.db`, which alone says which
//! workspace a conversation belongs to and whether a subagent owns it. The
//! transcript names neither, so its folder name is the conversation's id and
//! the index row is the proof of its checkout (PRD antigravity-first-class
//! D-11).

use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use hide_agent_adapter::AccountKey;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use crate::account::{Accounts, Root};
use crate::catalog::Catalog;
use crate::label_owner::prove_file;
use crate::links::Links;
use crate::native_file::{owner, root_holding};
use crate::source::facts::Header;
use crate::sqlite::SEARCH_ROWS;
use crate::store::{Records, SessionFiles, Store};
use crate::turns::{ToolTurnMark, TurnEnded, TurnMark, TurnMode};
use crate::usage::{Calls, Counted, CountedFiles, PARSER_VERSION, Refusal};
use crate::{
    Agent, ConversationEvent, DiscoveryBudget, EventKind, LineResult, ReadRefusal, SessionError,
    SkipReason,
};

/// A conversation's transcript, below its folder.
const TRANSCRIPT: [&str; 3] = [".system_generated", "logs", "transcript_full.jsonl"];
const DATABASE: &str = "conversation_summaries.db";
/// The index also holds the Antigravity editor's conversations; only this
/// app's rows are the CLI's.
const APP: &str = "antigravity-cli";
/// The longest workspace list or title a row may hold to be read.
const COLUMN_LIMIT_BYTES: i64 = 64 * 1024;
const SQL_STEPS: usize = 1_000_000;

const REASONS: crate::sqlite::Reasons = crate::sqlite::Reasons {
    busy: "antigravity_db_busy",
    unreadable: "antigravity_db_unreadable",
    changed: "antigravity_db_changed",
    work: "antigravity_db_work_capacity",
};

pub(crate) static STORE: Store = Store {
    below_home: None,
    checked_path,
    locate,
    // agy finds a conversation by its id alone, in no folder of its cwd.
    proof: |accounts, path, reported_id, cwd| {
        prove_file(Agent::Antigravity, path, reported_id, |_| {
            let accounts = accounts.ok_or_else(|| anyhow!(OUTSIDE))?;
            let root = holding(accounts, path)?;
            owner(
                header(root, path)?,
                cwd,
                Some(accounts),
                directory_of(path),
                |_, id, _, _| Ok(root.place.join(id)),
            )
        })
    },
    header: Some(|accounts, path| header(holding(accounts, path)?, path)),
    route: Some(|accounts, path, id, cwd| {
        confirm_route(
            holding(accounts, path).map_err(|_| anyhow!("session_route_unconfirmed"))?,
            path,
            id,
            cwd,
        )
    }),
    activity: crate::session_activity::of_file,
    account,
    records: Records::Lines,
    catalog: Catalog::Folders(worked_folders),
    links: Links::Files {
        depth: 0,
        files: SessionFiles::InEach(listed),
    },
    usage: Some(Counted::Files(CountedFiles {
        folders: crate::session_roots,
        files: SessionFiles::InEach(listed),
        // One past the others since a call's own model is read, so a
        // transcript counted without it is read again (with-hide/hide#4735).
        parser_version: PARSER_VERSION + 1,
        begin: |accounts, agent, path, context| {
            let id = id_of(path).ok_or(Refusal::OutsideRoot)?;
            // The checkout attributes the calls; a conversation the index does
            // not place yet is still counted, under no project until it does. An
            // index that cannot be read now (agy holding it) refuses the read,
            // which the next pass repeats, rather than losing the project.
            let root = root_holding(accounts, agent, path).ok_or(Refusal::OutsideRoot)?;
            let cwd = checkout(root, id).map_err(|IndexBusy| Refusal::Database)?;
            context.of_session(id, cwd.and_then(|cwd| cwd.to_str().map(str::to_owned)));
            Ok(Calls::in_records(agent))
        },
    })),
    // agy keeps a conversation's title in its index, not its transcript.
    title: |accounts, _, path, _| title(holding(accounts, path).ok()?, path),
    unread_forms: &[],
    standing: None,
    subagents: None,
};

const OUTSIDE: &str = "label_session_outside_roots";

/// The account whose conversations `path` is one of.
fn holding<'a>(accounts: &'a Accounts, path: &Path) -> Result<&'a Root> {
    root_holding(accounts, Agent::Antigravity, path).ok_or_else(|| anyhow!(OUTSIDE))
}

/// agy's own folder in the account: the one its conversation folders sit in,
/// beside its index and its conversation stores.
fn app(root: &Root) -> &Path {
    root.place
        .parent()
        .expect("agy's conversation folders sit in its own folder")
}

/// The account that keeps conversation `id`, by its transcript; the default
/// one while the node keeps no other.
fn account(
    accounts: &Accounts,
    agent: Agent,
    id: &str,
) -> std::result::Result<AccountKey, ReadRefusal> {
    if !valid_id(id) {
        return Err("session_id_invalid".into());
    }
    if accounts.default_alone(agent)? {
        return Ok(AccountKey::Default);
    }
    let mut keeping = accounts
        .roots(agent)
        .filter(|(_, root)| checked_path(root, &transcript(&root.place, id)).is_ok());
    let (key, _) = keeping
        .next()
        .ok_or_else(|| ReadRefusal::from(crate::RootRefusal::Missing.reason()))?;
    if keeping.next().is_some() {
        return Err(crate::session_account::AMBIGUOUS.into());
    }
    Ok(key.clone())
}

/// agy names a conversation by a lowercase UUID.
pub fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
}

/// The transcript of conversation `id` below `sessions`, an account's
/// `sessions` place, built from the id alone.
pub fn transcript(sessions: &Path, id: &str) -> PathBuf {
    TRANSCRIPT
        .iter()
        .fold(sessions.join(id), |path, name| path.join(name))
}

/// The session file a listing of agy's conversations folder takes for
/// `entry`, one of that folder's own entries: a conversation folder, named
/// by its id, gives its transcript, and never the tool output and artifacts
/// beside it; any other entry gives none, and so does a folder on the way
/// that is a link, which leads out of agy's folder, since a listing follows
/// no link for any format. The caller checks the transcript itself, as it
/// checks every file it lists. Every listing that walks agy's folder
/// (links, usage) takes its files here.
fn listed(entry: &Path) -> Option<PathBuf> {
    let id = entry.file_name()?.to_str()?;
    if !valid_id(id) {
        return None;
    }
    let real_folder = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    let (file, folders) = TRANSCRIPT.split_last()?;
    let mut path = entry.to_path_buf();
    if !real_folder(&path) {
        return None;
    }
    for folder in folders {
        path.push(folder);
        if !real_folder(&path) {
            return None;
        }
    }
    Some(path.join(file))
}

/// The conversation id a transcript path names.
fn id_of(path: &Path) -> Option<&str> {
    path.ancestors()
        .nth(TRANSCRIPT.len())?
        .file_name()?
        .to_str()
        .filter(|id| valid_id(id))
}

/// The conversation folder a transcript path lies in.
fn directory_of(path: &Path) -> Option<&Path> {
    path.ancestors().nth(TRANSCRIPT.len())
}

/// `path` resolved, refused unless it is exactly a conversation's
/// transcript of the account with no link anywhere below its anchor.
fn checked_path(root: &Root, path: &Path) -> std::result::Result<PathBuf, crate::RootRefusal> {
    let checked = crate::native_file::checked_below(root, path)?;
    let root = hide_platform::fs::identity::canonical(&root.place)
        .map_err(|_| crate::RootRefusal::Outside)?;
    let relative = checked
        .strip_prefix(root)
        .map_err(|_| crate::RootRefusal::Outside)?;
    let parts: Vec<_> = relative
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect();
    if parts.len() != TRANSCRIPT.len() + 1
        || !parts[0].is_some_and(valid_id)
        || parts[1..]
            .iter()
            .zip(TRANSCRIPT)
            .any(|(part, name)| *part != Some(name))
    {
        return Err(crate::RootRefusal::Outside);
    }
    Ok(checked)
}

/// What agy's index says of one conversation.
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) cwd: PathBuf,
    /// Empty for a conversation the operator started; a subagent's names
    /// the conversation that started it.
    pub(crate) parent: String,
    pub(crate) title: Option<String>,
}

/// The native path of the first workspace a row lists. agy writes each as
/// a `file://` URI; a Windows drive is `file:///C:/...`.
fn workspace(uris: &str) -> Option<PathBuf> {
    let uris: Vec<String> = serde_json::from_str(uris).ok()?;
    let (spelling, _) = hide_platform::path::from_file_url(uris.first()?)?;
    if spelling.chars().any(char::is_control) {
        return None;
    }
    hide_platform::path::from_wire(&spelling)
        .ok()
        .filter(|path| path.is_absolute())
}

/// One index row as [`COLUMNS`] selects it: id, workspace URIs, parent, title.
type Columns = (String, Option<String>, String, Option<String>);

fn read_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Columns> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
}

const COLUMNS: &str = "conversation_id, \
    CASE WHEN length(workspace_uris) <= ?2 THEN workspace_uris END, \
    coalesce(parent_conversation_id, ''), \
    CASE WHEN length(title) <= ?2 THEN title END";

fn to_row((id, uris, parent, title): Columns) -> Option<Row> {
    Some(Row {
        cwd: workspace(uris.as_deref()?)?,
        id,
        parent,
        title: title.filter(|title| !title.trim().is_empty()),
    })
}

fn with_index<T>(
    root: &Root,
    read: impl FnOnce(&Connection) -> T,
) -> std::result::Result<T, ReadRefusal> {
    crate::sqlite::with_read(
        &root.anchor,
        root.suffix().parent().expect("agy's own folder"),
        &app(root).join(DATABASE),
        &REASONS,
        SQL_STEPS,
        read,
    )
}

/// Conversation `id`'s row, `None` when the index has none for this app.
fn row(root: &Root, id: &str) -> Result<Option<Row>> {
    let found = with_index(root, |db| {
        db.query_row(
            &format!(
                "SELECT {COLUMNS} FROM conversation_summaries \
                 WHERE conversation_id = ?1 AND app_data_dir = '{APP}'"
            ),
            rusqlite::params![id, COLUMN_LIMIT_BYTES],
            read_row,
        )
        .optional()
    })?
    .map_err(|error| crate::sqlite::refusal(&REASONS, &error))?;
    match found {
        None => Ok(None),
        Some(columns) => to_row(columns)
            .map(Some)
            .ok_or_else(|| anyhow!("label_session_cwd_unconfirmed")),
    }
}

/// An index read that may succeed on a later pass: agy holds or is
/// rewriting its index ([`ReadRefusal::InMotion`]).
#[derive(Debug, PartialEq, Eq)]
struct IndexBusy;

/// The checkout agy's index places conversation `id` in, for a reader that
/// goes on without one: `None` while there is no index Hide reads, no row
/// for `id`, or a row whose workspace Hide cannot place, since none of those
/// changes by reading again; [`IndexBusy`] only for a read that may succeed
/// next time.
fn checkout(root: &Root, id: &str) -> std::result::Result<Option<PathBuf>, IndexBusy> {
    let found = with_index(root, |db| {
        db.query_row(
            &format!(
                "SELECT {COLUMNS} FROM conversation_summaries \
                 WHERE conversation_id = ?1 AND app_data_dir = '{APP}'"
            ),
            rusqlite::params![id, COLUMN_LIMIT_BYTES],
            read_row,
        )
        .optional()
    });
    match found.and_then(|row| row.map_err(|error| crate::sqlite::refusal(&REASONS, &error))) {
        Ok(columns) => Ok(columns.and_then(to_row).map(|row| row.cwd)),
        Err(ReadRefusal::InMotion(_)) => Err(IndexBusy),
        Err(ReadRefusal::Refused(_)) => Ok(None),
    }
}

/// The newest conversation the operator started in `cwd` (canonical),
/// among the newest rows the index holds.
fn newest_root(root: &Root, cwd: &Path) -> Result<Option<Row>> {
    let rows =
        with_index(root, roots)?.map_err(|error| crate::sqlite::refusal(&REASONS, &error))?;
    Ok(in_checkout(rows, cwd).next())
}

/// What agy's index holds in `cwd` (canonical) just before Hide types
/// `/fork` into a pane that resumed `source`: the root conversations already
/// there, newest first and at most [`SEARCH_ROWS`], and how many steps
/// `source` has. [`forked`] then looks for the one root row that was not
/// there, so neither the core's clock nor the source moving on afterwards
/// can hide the fork.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForkMark {
    pub known: Vec<String>,
    pub steps: i64,
}

/// The account a fork is read in: the one `accounts` reads agy in
/// ([`Accounts::reading`]).
fn forking(accounts: &Accounts) -> std::result::Result<&Root, ReadRefusal> {
    accounts
        .root(Agent::Antigravity)
        .ok_or_else(|| crate::account::ACCOUNT_UNREGISTERED.into())
}

/// [`ForkMark`] for `source` in `cwd`; `session_route_missing` when agy's
/// index has no row for `source`.
pub fn fork_mark(
    accounts: &Accounts,
    source: &str,
    cwd: &Path,
) -> std::result::Result<ForkMark, ReadRefusal> {
    let (steps, rows) = with_index(forking(accounts)?, |db| -> rusqlite::Result<_> {
        let steps: Option<i64> = db
            .query_row(
                &format!(
                    "SELECT step_count FROM conversation_summaries \
                     WHERE conversation_id = ?1 AND app_data_dir = '{APP}'"
                ),
                [source],
                |row| row.get(0),
            )
            .optional()?;
        Ok((steps, roots(db)?))
    })?
    .map_err(|error| crate::sqlite::refusal(&REASONS, &error))?;
    let steps = steps.ok_or("session_route_missing")?;
    Ok(ForkMark {
        known: in_checkout(rows, cwd).map(|row| row.id).collect(),
        steps,
    })
}

/// The conversation agy's `/fork` made from `source` in `cwd` (canonical)
/// after [`fork_mark`] answered `mark`: `/fork` writes a new root row in the
/// same checkout holding the source's steps at that moment, between the
/// mark's count and the source's count now, and no transcript until its next
/// prompt; a new conversation or another fork with more steps is not it. `None` while no such row is written; more than one
/// is refused, since Hide could not tell which one is its fork.
pub fn forked(
    accounts: &Accounts,
    source: &str,
    cwd: &Path,
    mark: &ForkMark,
) -> std::result::Result<Option<String>, ReadRefusal> {
    // A mark lists at most the rows [`fork_mark`] reads; a longer one did
    // not come from it.
    if mark.known.len() > SEARCH_ROWS as usize {
        return Err("antigravity_fork_mark_invalid".into());
    }
    let rows = with_index(forking(accounts)?, |db| -> rusqlite::Result<_> {
        let mut statement = db.prepare(&format!(
            "SELECT {COLUMNS} FROM conversation_summaries \
             WHERE app_data_dir = '{APP}' AND coalesce(parent_conversation_id, '') = '' \
             AND conversation_id != ?3 \
             AND step_count BETWEEN ?4 AND (SELECT step_count FROM conversation_summaries \
                 WHERE conversation_id = ?3 AND app_data_dir = '{APP}') \
             ORDER BY last_modified_time DESC LIMIT ?1"
        ))?;
        statement
            .query_map(
                rusqlite::params![SEARCH_ROWS, COLUMN_LIMIT_BYTES, source, mark.steps],
                read_row,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()
    })?
    .map_err(|error| crate::sqlite::refusal(&REASONS, &error))?;
    let mut forks = in_checkout(rows, cwd).filter(|row| !mark.known.contains(&row.id));
    let fork = forks.next();
    if forks.next().is_some() {
        return Err("antigravity_fork_ambiguous".into());
    }
    Ok(fork.map(|row| row.id))
}

/// The newest root rows of agy's index, at most [`SEARCH_ROWS`].
fn roots(db: &Connection) -> rusqlite::Result<Vec<Columns>> {
    let mut statement = db.prepare(&format!(
        "SELECT {COLUMNS} FROM conversation_summaries \
         WHERE app_data_dir = '{APP}' AND coalesce(parent_conversation_id, '') = '' \
         ORDER BY last_modified_time DESC LIMIT ?1"
    ))?;
    statement
        .query_map(rusqlite::params![SEARCH_ROWS, COLUMN_LIMIT_BYTES], read_row)?
        .collect()
}

/// The folders the operator's own agy conversations worked in since
/// `since_unix_ms`, each with when its transcript last changed, from the
/// newest [`SEARCH_ROWS`] root rows of agy's index, for the folders agents
/// worked in (`SessionCatalog::worked_folders`). No index means no folders;
/// an index Hide cannot read answers why.
fn worked_folders(
    root: &Root,
    since_unix_ms: u64,
) -> std::result::Result<Vec<(PathBuf, u64)>, String> {
    if crate::sqlite::absent(&app(root).join(DATABASE)) {
        return Ok(Vec::new());
    }
    let rows = with_index(root, roots)
        .map_err(String::from)?
        .map_err(|error| String::from(crate::sqlite::refusal(&REASONS, &error)))?;
    Ok(rows
        .into_iter()
        .filter_map(to_row)
        .filter(|row| valid_id(&row.id))
        .filter_map(|row| {
            let changed = std::fs::metadata(transcript(&root.place, &row.id))
                .and_then(|metadata| metadata.modified())
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_millis();
            let changed = u64::try_from(changed).ok()?;
            (changed >= since_unix_ms).then_some((row.cwd, changed))
        })
        .collect())
}

/// The rows of `rows` whose checkout is `cwd` (canonical).
fn in_checkout(rows: Vec<Columns>, cwd: &Path) -> impl Iterator<Item = Row> + '_ {
    rows.into_iter().filter_map(to_row).filter(move |row| {
        valid_id(&row.id)
            && hide_platform::fs::identity::canonical(&row.cwd).is_ok_and(|native| native == cwd)
    })
}

/// The id and checkout of the conversation whose transcript is `path`,
/// refused for a subagent's conversation: it is never an operator's session.
fn header(root: &Root, path: &Path) -> Result<Header> {
    let id = id_of(path).ok_or_else(|| anyhow!("label_session_id_invalid"))?;
    let row = row(root, id)?.ok_or_else(|| anyhow!("label_session_metadata_unconfirmed"))?;
    if !row.parent.is_empty() {
        return Err(anyhow!("label_session_not_root"));
    }
    Ok(Header {
        id: row.id,
        cwd: row.cwd,
        opened_at_unix_ms: None,
    })
}

/// The title agy gave conversation `id`, if its index row has one.
fn title(root: &Root, path: &Path) -> Option<String> {
    let id = id_of(path)?;
    row(root, id).ok().flatten()?.title
}

/// `agy --conversation <id>` resumes the conversation agy stores under that
/// id wherever it was started, so the route holds when this transcript is
/// that conversation's, its row names `cwd`, and agy still has its store.
fn confirm_route(root: &Root, path: &Path, id: &str, cwd: &Path) -> Result<()> {
    let checked = checked_path(root, path).map_err(|_| anyhow!("session_route_unconfirmed"))?;
    if id_of(&checked) != Some(id) {
        return Err(anyhow!("session_route_missing"));
    }
    // Meeting agy writing its index proves nothing about the route, so the
    // caller may read again; every other refusal leaves it unconfirmed.
    let row = row(root, id)
        .map_err(|error| match ReadRefusal::of(&error) {
            motion @ ReadRefusal::InMotion(_) => anyhow::Error::new(motion),
            ReadRefusal::Refused(_) => anyhow!("session_route_unconfirmed"),
        })?
        .ok_or_else(|| anyhow!("session_route_missing"))?;
    if !row.parent.is_empty() {
        return Err(anyhow!("label_session_not_root"));
    }
    let same = |left: &Path, right: &Path| {
        hide_platform::fs::identity::canonical(left)
            .ok()
            .zip(hide_platform::fs::identity::canonical(right).ok())
            .is_some_and(|(left, right)| left == right)
    };
    if !same(&row.cwd, cwd) {
        return Err(anyhow!("session_route_unconfirmed"));
    }
    let store = app(root).join("conversations").join(format!("{id}.db"));
    if !std::fs::symlink_metadata(store).is_ok_and(|metadata| metadata.is_file()) {
        return Err(anyhow!("session_route_missing"));
    }
    Ok(())
}

/// The transcript of the reported conversation, or with none reported the
/// newest one the operator started in `cwd`.
fn locate(
    accounts: &Accounts,
    identity: Option<&crate::SessionIdentity>,
    cwd: Option<&str>,
    budget: &mut DiscoveryBudget,
) -> crate::Result<PathBuf> {
    let root = accounts
        .root(Agent::Antigravity)
        .ok_or(SessionError::SessionFileMissing)?;
    budget.directory()?;
    let cwd = cwd.ok_or(SessionError::CwdUnavailable)?;
    let id = match identity {
        Some(crate::SessionIdentity::Id(id)) if valid_id(id) => id.clone(),
        Some(crate::SessionIdentity::Path(path)) => id_of(path)
            .map(str::to_owned)
            .ok_or(SessionError::SessionFileMissing)?,
        Some(_) => return Err(SessionError::SessionFileMissing),
        None => {
            let expected = hide_platform::fs::identity::canonical(Path::new(cwd))
                .map_err(|_| SessionError::CwdUnavailable)?;
            newest_root(root, &expected)
                .map_err(|error| SessionError::unproven(&error))?
                .ok_or(SessionError::SessionFileMissing)?
                .id
        }
    };
    let path = transcript(&root.place, &id);
    crate::confirm_session_file(accounts, Agent::Antigravity, &path, Some(&id), Some(cwd))
        .map_err(|error| SessionError::unproven(&error))?;
    Ok(path)
}

/// What the operator typed: agy wraps a prompt in `<USER_REQUEST>` and adds
/// an `<ADDITIONAL_METADATA>` block of its own.
pub(crate) fn request_text(content: &str) -> &str {
    content
        .split_once("<USER_REQUEST>")
        .and_then(|(_, rest)| rest.split_once("</USER_REQUEST>"))
        .map_or(content, |(inner, _)| inner)
        .trim()
}

/// One transcript step as a conversation event. A hook's `injectSteps`
/// message is written with source `SYSTEM_SDK`: it is what Hide gave the
/// agent (guidance, letters, Memory), and the Memory receipt is read from it.
pub(crate) fn parse_line(item: &Value) -> LineResult {
    let at = match crate::timestamp_ms(item.get("created_at")) {
        Ok(at) => at,
        Err(reason) => return LineResult::Skip(reason),
    };
    let content = item["content"].as_str().unwrap_or_default();
    let hook = item["source"] == "SYSTEM_SDK";
    let event = |role, kind, text: &str| {
        if text.is_empty() {
            return LineResult::Ignore;
        }
        LineResult::Event(
            ConversationEvent::new(role, kind, at, text.to_owned()).with_provider_injected(hook),
        )
    };
    match item["type"].as_str() {
        Some("USER_INPUT") if hook => event("user", EventKind::Injected, request_text(content)),
        Some("USER_INPUT") => {
            let kind = if typed_by_operator(item) {
                EventKind::Human
            } else {
                EventKind::Injected
            };
            event("user", kind, request_text(content))
        }
        Some("PLANNER_RESPONSE") => event("assistant", EventKind::Assistant, content.trim()),
        // A subagent's first step carries its parent's message; neither is
        // what the operator typed.
        Some("SYSTEM_MESSAGE" | "EPHEMERAL_MESSAGE") => {
            event("user", EventKind::Injected, content.trim())
        }
        // A tool's result names no tool; only the addresses it printed count,
        // at the time the tool ended.
        Some("GENERIC") if !content.is_empty() => LineResult::Sightings(crate::sightings_in(
            &[content],
            completed_at(content).unwrap_or(at),
        )),
        _ => LineResult::Ignore,
    }
}

/// When a result step's tool ended, from the timing header agy writes at
/// the top of the step (`Completed At: 2026-12-01T16:53:15+09:00`). The
/// step's own `created_at` is when the tool started (agy 1.4 and later), so
/// a `gh pr create` that ran 53 s printed its address 53 s after it; read
/// at its start, the print fell outside the time a pull request is judged
/// made by.
fn completed_at(content: &str) -> Option<u64> {
    content
        .lines()
        .take_while(|line| timing_line(line))
        .find_map(|line| line.strip_prefix(COMPLETED))
        .and_then(|value| crate::parse_rfc3339_unix_ms(value.trim()))
}

const COMPLETED: &str = "Completed At: ";

/// A line of the timing header agy writes at the top of a result step,
/// before the tool's own text.
pub(crate) fn timing_line(line: &str) -> bool {
    line.starts_with("Created At: ") || line.starts_with(COMPLETED)
}

/// A prompt the operator typed: a `USER_INPUT` step a hook did not inject
/// whose request carries no prefix Hide or the agent puts on a message of
/// its own. Its event starts the turn ([`EventKind::Human`]).
fn typed_by_operator(item: &Value) -> bool {
    let text = request_text(item["content"].as_str().unwrap_or_default());
    item["type"] == "USER_INPUT"
        && item["source"] != "SYSTEM_SDK"
        && !text.is_empty()
        && !crate::has_injected_prefix(text)
}

/// agy's own question tool: a model step's `ask_question` call holds agy
/// until the operator answers or skips it in its terminal (agy 1.5.19).
const QUESTION_TOOL: &str = "ask_question";

/// agy's waits: a model step's `ask_question` call holds a question, worded
/// by its `questions` (`question`, plain-string `options`,
/// `is_multi_select`). agy writes no result naming the call, and the call
/// holds agy until it is answered, so any later step answers it: the call's
/// own result, a message, an error ([`ToolTurnMark::WentOn`]).
///
/// A prompt starts a turn, whoever wrote it: Hide types a letter's bell as
/// one too. What a hook hands agy (`SYSTEM_SDK`) starts none. agy records no
/// turn's end of its own, so the model's answer says where the turn stands
/// ([`ToolTurnMark::Stands`]): one that calls no tool finished it, as agy's
/// `Stop` hook calls it (`NO_TOOL_CALL`), and a step the operator cut is
/// `CANCELED` (agy 1.6.6, whose `Stop` hook does not run then). A tool's
/// result says nothing else, since a second tool's may be written after the
/// one that was cut. In the 872 turns of one Mac's conversations (2026-12-31)
/// the model wrote nothing after an answer without a tool call until a prompt
/// or a message handed it more work, 27 prompts had no answer at all and 8
/// turns ended on a cut step.
///
/// Only a step counts: every record agy writes is an object with its
/// `step_index` and its `type` ([`step_index`]). A value that is not one says
/// nothing about agy going on, so it answers no question and is skipped as
/// a record that is not the format's.
pub(crate) fn turn(item: &Value) -> std::result::Result<Option<TurnMark>, SkipReason> {
    let Some(step) = step_index(item) else {
        return Err(SkipReason::MalformedRecord);
    };
    if item["type"] == "USER_INPUT" && item["source"] != "SYSTEM_SDK" {
        return Ok(Some(TurnMark::Started {
            turn: None,
            mode: TurnMode::Other,
        }));
    }
    let mut marks = vec![ToolTurnMark::WentOn];
    let calls = item
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, call)| call.get("name").and_then(Value::as_str) == Some(QUESTION_TOOL));
    for (at, call) in calls {
        let content = call
            .pointer("/args/questions")
            .and_then(Value::as_array)
            .filter(|questions| {
                !questions.is_empty() && questions.len() <= crate::turns::QUESTION_CALL_LIMIT
            })
            .and_then(|questions| {
                crate::turns::native::plain_options_content(
                    questions,
                    "question",
                    Some("is_multi_select"),
                )
            });
        marks.push(ToolTurnMark::Asked {
            call: format!("{step}:{at}"),
            content,
        });
    }
    let cut = item["status"] == "CANCELED";
    if item["type"] == "PLANNER_RESPONSE" {
        let calls = item["tool_calls"]
            .as_array()
            .is_some_and(|calls| !calls.is_empty());
        marks.push(ToolTurnMark::Stands {
            ended: match item["status"].as_str() {
                _ if cut => Some(TurnEnded::Interrupted),
                Some("DONE") if !calls => Some(TurnEnded::Completed),
                _ => None,
            },
        });
    } else if cut && item["source"] == "MODEL" {
        marks.push(ToolTurnMark::Stands {
            ended: Some(TurnEnded::Interrupted),
        });
    }
    Ok(Some(TurnMark::Tools(marks)))
}

/// The index of `item` when it is one of agy's steps: an object carrying
/// its unsigned `step_index` and a named `type`, as every record of agy
/// 1.3.6 to 1.5.19 is. The bounded scan of a record too large to keep asks
/// the same of the record's top level (`conversation_cursor`).
pub(crate) fn step_index(item: &Value) -> Option<u64> {
    let named = item
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| !kind.is_empty());
    item.get("step_index")
        .and_then(Value::as_u64)
        .filter(|_| named)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workspace_uri_is_its_folder_on_this_machine() {
        #[cfg(not(windows))]
        assert_eq!(
            workspace(r#"["file:///Users/me/my%20repo"]"#),
            Some(PathBuf::from("/Users/me/my repo"))
        );
        #[cfg(windows)]
        {
            assert_eq!(
                workspace(r#"["file:///C:/Users/me/my%20repo"]"#),
                Some(PathBuf::from(r"C:\Users\me\my repo"))
            );
            // A folder with no drive names no folder on Windows.
            assert_eq!(workspace(r#"["file:///Users/me/my%20repo"]"#), None);
        }
        assert_eq!(workspace("[]"), None);
        assert_eq!(workspace(r#"["https://example.com/x"]"#), None);
    }

    #[test]
    fn a_transcript_path_names_its_conversation() {
        let sessions = Path::new("/home/me/.gemini/antigravity-cli/brain");
        let id = "7956974a-cd2e-41c0-bd3b-4c12822badd5";
        assert_eq!(id_of(&transcript(sessions, id)), Some(id));
        assert_eq!(id_of(&transcript(sessions, "not-a-uuid")), None);
    }

    #[test]
    fn steps_read_as_what_the_operator_typed_and_what_hide_gave_the_agent() {
        let step = |source: &str, kind: &str, content: &str| {
            serde_json::json!({"step_index": 0, "source": source, "type": kind,
                "status": "DONE", "created_at": "2026-10-16T05:01:26Z", "content": content})
        };
        let typed = parse_line(&step(
            "USER_EXPLICIT",
            "USER_INPUT",
            "<USER_REQUEST>\nfix it\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nlocal time\n</ADDITIONAL_METADATA>",
        ));
        let LineResult::Event(typed) = typed else {
            panic!("a typed prompt is an event")
        };
        assert_eq!(
            (typed.kind, typed.text.as_str()),
            (EventKind::Human, "fix it")
        );
        assert!(!typed.is_provider_injected());
        let LineResult::Event(given) = parse_line(&step("SYSTEM_SDK", "SYSTEM_MESSAGE", "guide"))
        else {
            panic!("a hook's message is an event")
        };
        assert_eq!(given.kind, EventKind::Injected);
        assert!(given.is_provider_injected());
        let LineResult::Event(parent) = parse_line(&step("SYSTEM", "SYSTEM_MESSAGE", "[Message]"))
        else {
            panic!("a parent's message is an event")
        };
        assert!(!parent.is_provider_injected());
        assert!(matches!(
            parse_line(&step("MODEL", "GENERIC", "exit 0")),
            LineResult::Sightings(_)
        ));
    }

    /// The route's own read of the index can meet agy writing it after the
    /// transcript was proven, and says so: Fork, Sleep and resume read it
    /// again rather than refuse a conversation agy still keeps.
    #[test]
    fn a_route_read_that_meets_agy_writing_its_index_is_in_motion() {
        let home = tempfile::tempdir().unwrap();
        let id = "7956974a-cd2e-41c0-bd3b-4c12822badd5";
        let accounts = Accounts::new(home.path());
        let root = accounts.root(Agent::Antigravity).unwrap();
        let path = transcript(&root.place, id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"").unwrap();
        let index = app(root).join(DATABASE);
        Connection::open(&index)
            .unwrap()
            .execute_batch(include_str!(
                "../tests/fixtures/adapters/antigravity-1.3.6/summaries.sql"
            ))
            .unwrap();
        std::fs::write(
            index.with_file_name(format!("{DATABASE}-journal")),
            b"agy writing its index",
        )
        .unwrap();
        let refused = confirm_route(root, &path, id, home.path()).unwrap_err();
        assert_eq!(
            ReadRefusal::of(&refused),
            ReadRefusal::InMotion(REASONS.busy)
        );
    }
}
