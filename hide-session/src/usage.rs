//! Content-free usage reads. Checkpoints contain positions and native metadata,
//! never a torn JSON line, prompt, response, or tool result.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::account::Accounts;
use crate::source::frame::{Forward, Frame, Framer};
use crate::source::{SessionFile, rollout};
use crate::store::SessionFiles;
use crate::{Agent, SESSION_INCREMENT_READ_LIMIT_BYTES, SESSION_LINE_LIMIT_BYTES};

pub(crate) mod grok;
pub mod hermes;
pub mod kept;
pub(crate) mod opencode;
mod records;

pub(crate) use records::Context;

pub const CANDIDATE_LIMIT: usize = 10_000;
const DISCOVERY_ENTRY_LIMIT: usize = 100_000;
const DISCOVERY_DEPTH_LIMIT: usize = 16;
const PATH_BYTES_LIMIT: usize = 4096;
pub const PARSER_VERSION: u32 = 3;
/// The model of a call whose records name none (agy's): a ledger key that
/// is never shown as a model's name.
pub const UNNAMED_MODEL: &str = "unnamed";
/// The session of a call its agent made in none.
pub const UNNAMED_SESSION: &str = "unnamed";
const STEP_TIME: Duration = Duration::from_millis(10);
const STEP_EVENTS: usize = 8192;
const WITNESS_BYTES: u64 = 256;
/// What a step's two witness checks read at most: two windows each.
const WITNESSES_BYTES: u64 = 4 * WITNESS_BYTES;
/// The fewest record bytes a step reads: one record at the line cap and the
/// byte past it, so every step either reads a whole record or starts
/// passing one over, and never ends where it began.
const RECORDS_FLOOR_BYTES: u64 = SESSION_LINE_LIMIT_BYTES as u64 + 1;
/// The largest Grok `summary.json` a step reads: what the step's one MiB
/// leaves after both witnesses and the records it must reach. A larger one
/// is refused as `usage_read_Capacity`, never read past this.
const SUMMARY_LIMIT_BYTES: u64 =
    SESSION_INCREMENT_READ_LIMIT_BYTES - WITNESSES_BYTES - RECORDS_FLOOR_BYTES;
/// The block a step reads its records in.
const RECORD_BLOCK_BYTES: usize = 64 * 1024;

/// Disjoint components: output already includes reasoning. One-hour writes
/// are a subset of cache_write, retained only for their different price.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub cache_write_1h: u64,
    pub reasoning: Option<u64>,
}

impl Tokens {
    /// The tokens, when each part fits what it is a part of and the whole is
    /// a count.
    fn consistent(self) -> Result<Self, &'static str> {
        let fits = self.cache_write_1h <= self.cache_write
            && self.reasoning.is_none_or(|n| n <= self.output)
            && [self.output, self.cache_read, self.cache_write]
                .into_iter()
                .try_fold(self.input, u64::checked_add)
                .is_some();
        if fits {
            Ok(self)
        } else {
            Err("tokens_inconsistent")
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub key: String,
    pub at_ms: u64,
    pub model: String,
    pub tokens: Tokens,
    pub recorded_cost_micro_usd: Option<u64>,
    pub session: String,
    pub cwd: Option<String>,
    pub provider: Option<String>,
    /// Native usage is a lower bound. Its recorded cost must not be displayed.
    pub incomplete: bool,
}

/// Errors deliberately carry no filesystem path or source record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    Unsupported,
    Unreadable,
    OutsideRoot,
    InvalidCheckpoint,
    Database,
    /// A file the step must read whole is larger than the step may read.
    Capacity,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "usage_read_{self:?}")
    }
}
impl std::error::Error for Refusal {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// Absolute node-qualified spelling, normalized by hide-platform.
    pub path: String,
    pub size: u64,
    pub modified_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Candidates {
    pub files: Vec<Candidate>,
    pub capped: bool,
    pub skipped: u64,
}

/// Bounded state only. The offset rewinds to a torn record's beginning;
/// oversized records carry only the fact that their remainder is discarded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub offset: u64,
    identity: Option<String>,
    discarding: bool,
    parser_version: u32,
    context: Context,
    #[serde(default)]
    witness: Option<Witness>,
    #[serde(default)]
    finished: bool,
}

/// Hashes only, never source bytes. The prefix and last consumed bytes catch
/// replacement during append; a same-size rewrite is also fenced by its stamp.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Witness {
    size: u64,
    modified_ns: u64,
    digest: String,
}

impl Checkpoint {
    pub fn is_finished(&self) -> bool {
        self.parser_version == PARSER_VERSION && self.finished
    }
}

/// The witness of `offset` in `file` and the bytes read for it; `None` when
/// the file ends before `offset`, which is a file that changed and not one
/// that cannot be read (`source::window::resting_on`).
fn witness(file: &SessionFile, offset: u64) -> Result<(Option<Witness>, u64), Refusal> {
    let metadata = file.metadata().map_err(|_| Refusal::Unreadable)?;
    let modified_ns = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|duration| u64::try_from(duration.as_nanos()).ok())
        .ok_or(Refusal::Unreadable)?;
    let count = offset.min(WITNESS_BYTES);
    let mut digest = Sha256::new();
    let mut spent = 0;
    for start in [0, offset - count] {
        let (bytes, read) = crate::source::window::resting_on(file, start, count)
            .map_err(|_| Refusal::Unreadable)?;
        spent += read;
        let Some(bytes) = bytes else {
            return Ok((None, spent));
        };
        digest.update(bytes);
    }
    Ok((
        Some(Witness {
            size: metadata.len(),
            modified_ns,
            digest: format!("{:x}", digest.finalize()),
        }),
        spent,
    ))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub events: Vec<Event>,
    pub checkpoint: Checkpoint,
    pub read_bytes: u64,
    pub has_more: bool,
    pub rescanned: bool,
    pub skipped: BTreeMap<String, u64>,
}

/// Where an agent's model calls are counted from, as its store answers.
pub(crate) enum Counted {
    Files(CountedFiles),
    Rows(CountedRows),
}

/// Calls counted from sessions kept as rows: each session is one candidate, as
/// a session file is, under the path its readers name it by.
#[allow(clippy::type_complexity)] // a question reads best with its whole signature
pub(crate) struct CountedRows {
    /// The sessions in one account's database written since a time, a
    /// subagent's among them, at most `limit`; none with no database there.
    pub(crate) list: fn(
        database: &Path,
        since_ms: u64,
        limit: usize,
    ) -> Result<Vec<Candidate>, crate::ReadRefusal>,
    /// One step's read of a session, on from where the last one ended.
    pub(crate) read: fn(session: &Path, saved: Checkpoint) -> Result<Step, crate::ReadRefusal>,
}

/// Calls counted from files.
pub(crate) struct CountedFiles {
    /// The folders its usage is read from, in every account the node
    /// registered.
    pub(crate) folders: fn(&Accounts, Agent) -> Vec<PathBuf>,
    /// The files in them.
    pub(crate) files: SessionFiles,
    /// Begins one step's read of a file, with what the agent keeps of its
    /// session beside it.
    pub(crate) begin: fn(
        accounts: &Accounts,
        agent: Agent,
        path: &Path,
        context: &mut Context,
    ) -> Result<Calls, Refusal>,
}

impl CountedFiles {
    /// The agent's own session files, whose records say all that is counted.
    /// An agent `records::parse` has no arm for compiles and counts nothing.
    pub(crate) const RECORDS: Self = Self {
        folders: crate::session_roots,
        files: SessionFiles::Named(crate::catalog::is_jsonl),
        begin: |_, agent, _, _| Ok(Calls::in_records(agent)),
    };
}

impl Counted {
    pub(crate) const RECORDS: Self = Self::Files(CountedFiles::RECORDS);
}

/// How one step reads the calls of a file.
pub(crate) struct Calls {
    /// What was read beside the file, out of the step's budget.
    read_bytes: u64,
    /// The file holds none to count: its calls are another session's.
    counted_elsewhere: bool,
    parse: Parse,
}

type Parse = Box<dyn Fn(&[u8], &mut Context) -> Result<Vec<Event>, &'static str>>;

impl Calls {
    /// The calls of `agent`'s own records, which say all that is counted.
    pub(crate) fn in_records(agent: Agent) -> Self {
        Self {
            read_bytes: 0,
            counted_elsewhere: false,
            parse: Box::new(move |record, context| {
                records::parse(agent, record, context).map(|event| event.into_iter().collect())
            }),
        }
    }
}

/// Where `agent`'s model calls are counted from.
fn counted(agent: Agent) -> Result<&'static Counted, Refusal> {
    let counted = crate::store::of(agent).usage.as_ref();
    counted.ok_or(Refusal::Unsupported)
}

/// The folders the files of `agent`'s usage are in.
fn roots(accounts: &Accounts, agent: Agent) -> Result<Vec<PathBuf>, Refusal> {
    let Counted::Files(counted) = counted(agent)? else {
        return Err(Refusal::Unsupported);
    };
    let folders = (counted.folders)(accounts, agent);
    if folders.is_empty() {
        return Err(Refusal::Unsupported);
    }
    Ok(folders)
}

/// Lists native candidates without reading conversation bodies or following
/// directory links. The discovery work and the retained candidates are capped
/// independently, including folders containing no session files.
pub fn list(accounts: &Accounts, agent: Agent, since_ms: u64) -> Result<Candidates, Refusal> {
    let counted = match counted(agent)? {
        Counted::Files(counted) => counted,
        Counted::Rows(counted) => return Ok(list_rows(accounts, agent, counted, since_ms)),
    };
    let mut out = Candidates::default();
    let mut pending: Vec<_> = roots(accounts, agent)?
        .into_iter()
        .map(|p| (p, 0))
        .collect();
    let mut visited = 0;
    let mut damaged = 0_u64;
    while let Some((path, depth)) = pending.pop() {
        visited += 1;
        if visited > DISCOVERY_ENTRY_LIMIT
            || path.as_os_str().as_encoded_bytes().len() > PATH_BYTES_LIMIT
        {
            out.capped = true;
            break;
        }
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                out.skipped += 1;
                continue;
            }
        };
        if metadata.is_dir() {
            if depth == DISCOVERY_DEPTH_LIMIT {
                out.capped = true;
                continue;
            }
            let entries = match fs::read_dir(&path) {
                Ok(entries) => entries,
                Err(_) => {
                    out.skipped += 1;
                    continue;
                }
            };
            for entry in entries {
                if pending.len() + visited >= DISCOVERY_ENTRY_LIMIT {
                    out.capped = true;
                    break;
                }
                match (entry, counted.files) {
                    (Ok(entry), SessionFiles::Named(_) | SessionFiles::Rollouts) => {
                        pending.push((entry.path(), depth + 1));
                    }
                    (Ok(entry), SessionFiles::InEach(file)) => {
                        pending.extend(file(&entry.path()).map(|file| (file, depth + 1)));
                    }
                    (Err(_), _) => out.skipped += 1,
                }
            }
        } else if metadata.is_file() {
            // The session the file stands for, and what it says of it.
            let path = match counted.files {
                // The file its folder named, never the place itself.
                SessionFiles::InEach(_) => (depth > 0).then_some(path),
                files => files.listed(path),
            };
            let Some(path) = path else {
                continue;
            };
            let looked = match counted.files {
                SessionFiles::Rollouts => rollout::metadata(&path),
                _ => Ok(rollout::Metadata::of_plain(&metadata)),
            };
            let metadata = match looked {
                Ok(metadata) => metadata,
                // A damaged compressed rollout stays damaged: passed over, it
                // would hold the listing incomplete for good.
                Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                    damaged += 1;
                    continue;
                }
                Err(_) => {
                    out.skipped += 1;
                    continue;
                }
            };
            let modified_ms = metadata
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64);
            let Some(modified_ms) = modified_ms else {
                out.skipped += 1;
                continue;
            };
            if modified_ms < since_ms {
                continue;
            }
            if out.files.len() == CANDIDATE_LIMIT {
                out.capped = true;
                break;
            }
            let Ok(path) = hide_platform::path::to_wire(&path) else {
                out.skipped += 1;
                continue;
            };
            out.files.push(Candidate {
                path,
                size: metadata.len(),
                modified_ms,
            });
        }
    }
    out.files.sort_by(|a, b| a.path.cmp(&b.path));
    // A rollout that changed form under the walk was met in both.
    out.files.dedup_by(|a, b| a.path == b.path);
    if damaged > 0 {
        hide_platform::diagnostic!(serde_json::json!({
            "component": "session_usage",
            "kind": "session_usage.damaged_rollouts",
            "agent": agent.as_str(),
            "count": damaged,
        }));
    }
    Ok(out)
}

/// A database that was not read. One that its agent is writing answers a moment
/// later; why another was refused is told here alone, since the ledger hears
/// only that it was.
fn database_refused(agent: Agent, refusal: &crate::ReadRefusal) -> Refusal {
    if let crate::ReadRefusal::Refused(reason) = refusal {
        hide_platform::diagnostic!(serde_json::json!({
            "component": "session_usage",
            "kind": "session_usage.database_refused",
            "agent": agent.as_str(),
            "reason": reason,
        }));
    }
    Refusal::Database
}

/// The candidates of every account's database, each asked once. One that
/// cannot be read now, busy as it routinely is, is counted as passed over, so
/// the listing is made again and no session of it is taken for gone.
fn list_rows(
    accounts: &Accounts,
    agent: Agent,
    counted: &CountedRows,
    since_ms: u64,
) -> Candidates {
    let mut out = Candidates::default();
    let mut asked: Vec<PathBuf> = Vec::new();
    for (_, root) in accounts.roots(agent) {
        if asked.contains(&root.place) {
            continue;
        }
        match (counted.list)(&root.place, since_ms, CANDIDATE_LIMIT + 1) {
            Ok(found) => out.files.extend(found),
            Err(refusal) => {
                database_refused(agent, &refusal);
                out.skipped += 1;
            }
        }
        asked.push(root.place.clone());
    }
    out.capped = out.files.len() > CANDIDATE_LIMIT;
    out.files.truncate(CANDIDATE_LIMIT);
    out.files.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn checked_path(accounts: &Accounts, agent: Agent, path: &Path) -> Result<PathBuf, Refusal> {
    let canonical = hide_platform::fs::identity::canonical(rollout::held(path))
        .map_err(|_| Refusal::Unreadable)?;
    let allowed = roots(accounts, agent)?.into_iter().any(|root| {
        hide_platform::fs::identity::canonical(&root)
            .is_ok_and(|root| canonical != root && canonical.starts_with(root))
    });
    if !allowed {
        return Err(Refusal::OutsideRoot);
    }
    Ok(canonical)
}

fn checked_file(accounts: &Accounts, agent: Agent, path: &Path) -> Result<SessionFile, Refusal> {
    let canonical = checked_path(accounts, agent, path)?;
    let file = crate::source::open_nofollow(path).map_err(|_| Refusal::Unreadable)?;
    // Check the opened descriptor too, so a parent link swapped after the
    // canonical check cannot redirect this read outside the allowed root.
    if hide_platform::fs::identity::file_id_of(file.disk()).map_err(|_| Refusal::Unreadable)?
        != hide_platform::fs::identity::file_id(&canonical).map_err(|_| Refusal::Unreadable)?
    {
        return Err(Refusal::OutsideRoot);
    }
    Ok(file)
}

/// Reads at most one MiB. Partial lines are re-read on the next step, and
/// skipped oversized lines advance without ever persisting their bytes.
pub fn read(
    accounts: &Accounts,
    agent: Agent,
    path: &Path,
    saved: Option<Checkpoint>,
) -> Result<Step, Refusal> {
    let started = Instant::now();
    let counted = match counted(agent)? {
        Counted::Files(counted) => counted,
        Counted::Rows(counted) => {
            crate::inside_session_root(accounts, &[agent], path)
                .map_err(|_| Refusal::OutsideRoot)?;
            return (counted.read)(path, saved.unwrap_or_default())
                .map_err(|refusal| database_refused(agent, &refusal));
        }
    };
    let file = checked_file(accounts, agent, path)?;
    let (identity, identity_bytes) = crate::source::FileIdentity::read_of(
        agent,
        path,
        &file,
        SESSION_INCREMENT_READ_LIMIT_BYTES,
    )
    .map_err(|_| Refusal::Unreadable)?;
    let identity = identity.ok_or(Refusal::Capacity)?.incarnation();
    let size = file.metadata().map_err(|_| Refusal::Unreadable)?.len();
    let mut checkpoint = saved.unwrap_or_default();
    if serde_json::to_vec(&checkpoint)
        .map_err(|_| Refusal::InvalidCheckpoint)?
        .len()
        > 16 * 1024
    {
        return Err(Refusal::InvalidCheckpoint);
    }
    let mut rescanned = checkpoint.identity.is_some()
        && (checkpoint
            .identity
            .as_deref()
            .is_some_and(|saved| !crate::source::incarnation_continues(saved, &identity))
            || size < checkpoint.offset
            || checkpoint.parser_version != PARSER_VERSION);
    let mut witness_bytes = identity_bytes;
    if !rescanned && let Some(saved) = &checkpoint.witness {
        let (current, read) = witness(&file, checkpoint.offset)?;
        witness_bytes += read;
        rescanned = current.is_none_or(|current| {
            saved.digest != current.digest
                || (saved.size == current.size && saved.modified_ns != current.modified_ns)
        });
    }
    if rescanned {
        checkpoint = Checkpoint::default();
    }
    checkpoint.identity = Some(identity);
    checkpoint.parser_version = PARSER_VERSION;
    let calls = (counted.begin)(accounts, agent, path, &mut checkpoint.context)?;
    if calls.counted_elsewhere {
        checkpoint.offset = size;
        checkpoint.finished = true;
        return Ok(Step {
            events: Vec::new(),
            checkpoint,
            read_bytes: calls.read_bytes + identity_bytes,
            has_more: false,
            rescanned,
            skipped: BTreeMap::new(),
        });
    }
    // Both witness checks and what was read beside the file share the step's
    // one MiB with the records, which always keep room for one whole record.
    let payload_budget = SESSION_INCREMENT_READ_LIMIT_BYTES
        .checked_sub(calls.read_bytes)
        .and_then(|left| left.checked_sub(WITNESSES_BYTES))
        .and_then(|left| left.checked_sub(identity_bytes))
        .filter(|left| *left >= RECORDS_FLOOR_BYTES)
        .ok_or(Refusal::Capacity)?;
    let mut reader = file.try_clone().map_err(|_| Refusal::Unreadable)?;
    reader
        .seek(SeekFrom::Start(checkpoint.offset))
        .map_err(|_| Refusal::Unreadable)?;
    let start = checkpoint.offset;
    let framer = if checkpoint.discarding {
        Framer::passing(SESSION_LINE_LIMIT_BYTES, start, start)
    } else {
        Framer::new(SESSION_LINE_LIMIT_BYTES, start)
    };
    let mut reading =
        Forward::from_framer(reader.take(payload_budget), framer).with_block(RECORD_BLOCK_BYTES);
    let mut step = Step {
        events: Vec::new(),
        checkpoint,
        read_bytes: calls.read_bytes + witness_bytes,
        has_more: false,
        rescanned,
        skipped: BTreeMap::new(),
    };
    let mut yielded = false;
    let mut count = 0;
    loop {
        // Grok's one native prompt may carry at most 128 model events; a
        // step yields between records.
        if count > 0
            && reading.framer().passing_from().is_none()
            && (started.elapsed() >= STEP_TIME || step.events.len() > STEP_EVENTS - 128)
        {
            yielded = true;
            break;
        }
        match reading.next_frame().map_err(|_| Refusal::Unreadable)? {
            None => break,
            Some(Frame::Over { first, .. }) => {
                if first {
                    *step.skipped.entry("record_capacity".into()).or_default() += 1;
                }
            }
            Some(Frame::Record { bytes: record, .. }) => {
                match (calls.parse)(record, &mut step.checkpoint.context) {
                    Ok(events) => step.events.extend(events),
                    Err(reason) => *step.skipped.entry(reason.into()).or_default() += 1,
                }
            }
        }
        count += 1;
    }
    step.read_bytes += reading.read_bytes();
    // A record the read cut without its newline is read again whole by the
    // next step; one being passed over goes on being passed over.
    let framer = reading.framer();
    step.checkpoint.offset = framer.settled();
    step.checkpoint.discarding = framer.passing_from().is_some();
    let spent = reading.read_bytes() == payload_budget;
    let (current, read) = witness(&file, step.checkpoint.offset)?;
    step.read_bytes += read;
    let Some(current) = current else {
        // The file ended before the place this step reached: it was cut or
        // written anew under the read. Nothing read of it is kept, and the
        // next step reads it from its start.
        return Ok(Step {
            events: Vec::new(),
            checkpoint: Checkpoint {
                identity: step.checkpoint.identity,
                parser_version: PARSER_VERSION,
                ..Checkpoint::default()
            },
            read_bytes: step.read_bytes,
            has_more: true,
            rescanned: true,
            skipped: BTreeMap::new(),
        });
    };
    step.checkpoint.witness = Some(current);
    step.has_more = step.checkpoint.offset < size && (yielded || spent);
    step.checkpoint.finished = !step.has_more;
    Ok(step)
}

fn key(parts: &[&str]) -> String {
    let mut digest = Sha256::new();
    for part in parts {
        digest.update((part.len() as u64).to_le_bytes());
        digest.update(part.as_bytes());
    }
    format!("{:x}", digest.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::window::meanwhile;

    const CALL: &str = "{\"type\":\"message\",\"id\":\"ID\",\"timestamp\":\"2026-10-01T12:00:01.000Z\",\
        \"message\":{\"role\":\"assistant\",\"model\":\"native-model\",\"usage\":{\"input\":10,\"output\":20}}}\n";

    /// A file cut after a step looked at its size is one that changed, and is
    /// counted anew from its start: before the step reads, where its place no
    /// longer stands, and after, where the place it reached is gone.
    #[test]
    fn a_file_cut_under_a_step_is_counted_anew_and_not_unreadable() {
        for agent in [Agent::Pi, Agent::Gjc] {
            let home = tempfile::tempdir().unwrap();
            let accounts = Accounts::new(home.path());
            let root = crate::session_root(&accounts, agent).unwrap();
            fs::create_dir_all(&root).unwrap();
            let path = root.join("session.jsonl");
            let header = "{\"type\":\"session\",\"id\":\"s\",\"cwd\":\"/work/app\"}\n";
            let call = |id: &str| CALL.replace("ID", id);
            let whole = format!("{header}{}{}", call("aaaaaaaa"), call("bbbbbbbb"));
            let shorter = format!("{header}{}", call("aaaaaaaa"));
            let cut = || {
                let (at, shorter) = (path.clone(), shorter.clone());
                meanwhile::before_the_next_read(move || fs::write(at, shorter).unwrap());
            };
            let keys = |step: &Step| -> Vec<String> {
                step.events.iter().map(|event| event.key.clone()).collect()
            };

            fs::write(&path, &whole).unwrap();
            let first = read(&accounts, agent, &path, None).unwrap();
            assert_eq!(first.events.len(), 2, "{agent:?}");
            cut();
            let saved = Some(first.checkpoint.clone());
            let anew = read(&accounts, agent, &path, saved).unwrap();
            assert!(anew.rescanned && !anew.has_more, "{agent:?}");
            assert_eq!(keys(&anew), keys(&first)[..1], "{agent:?}");

            // Cut once the step has read it: nothing it read is kept.
            fs::write(&path, &whole).unwrap();
            cut();
            let under = read(&accounts, agent, &path, None).unwrap();
            assert!(under.rescanned && under.has_more && under.events.is_empty());
            assert_eq!(under.checkpoint.offset, 0, "{agent:?}");
            let next = read(&accounts, agent, &path, Some(under.checkpoint)).unwrap();
            assert_eq!(keys(&next), keys(&first)[..1], "{agent:?}");
            assert!(!next.has_more, "{agent:?}");
        }
    }
}
