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
use crate::{Agent, SESSION_INCREMENT_READ_LIMIT_BYTES, SESSION_LINE_LIMIT_BYTES};

mod grok;
mod records;

pub const CANDIDATE_LIMIT: usize = 10_000;
const DISCOVERY_ENTRY_LIMIT: usize = 100_000;
const DISCOVERY_DEPTH_LIMIT: usize = 16;
const PATH_BYTES_LIMIT: usize = 4096;
pub const PARSER_VERSION: u32 = 3;
/// The model of a call whose records name none (agy's): a ledger key that
/// is never shown as a model's name.
pub const UNNAMED_MODEL: &str = "unnamed";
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
    /// The tokens a call's context held: what it read, fresh or from the
    /// cache, what it wrote to the cache, and what it answered, which the
    /// next call reads back. Claude Code counts its own context the same way.
    pub fn in_context(&self) -> u64 {
        self.input
            .saturating_add(self.cache_read)
            .saturating_add(self.cache_write)
            .saturating_add(self.output)
    }
}

/// How full a session's context window is, as its agent wrote it down: the
/// tokens its newest model call held ([`Tokens::in_context`]), of its
/// model's window. The same pair a Hide Bot thread's agent reports
/// (`hide_desk::context::Usage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextUsage {
    pub used: u64,
    pub size: u64,
}

/// The `customType` of the entry Hide's extension for Pi and omp writes in
/// the session file at a run's end (`appendEntry`, kept out of the model's
/// context): the host's own count (`getContextUsage`, its last reply's
/// tokens of its model's window), since nothing else in the file names the
/// window (`hide-agent-hooks/src/pi_extension/extension.js`).
pub const PI_CONTEXT_ENTRY: &str = "hide-context";

/// The share the newest of `records` that tells one says: Codex's token
/// counts, or the entry Hide's extension writes for Pi and omp. None for an
/// agent whose records name no window beside its calls (Claude Code,
/// Antigravity; Grok's is read beside its records, `crate::grok::context`).
pub fn context<'a>(
    agent: Agent,
    records: impl DoubleEndedIterator<Item = &'a serde_json::Value>,
) -> Option<ContextUsage> {
    match agent {
        Agent::Codex => records.rev().find_map(records::codex_context),
        Agent::Pi | Agent::Omp => records.rev().find_map(pi_context),
        _ => None,
    }
}

/// The share an entry [`PI_CONTEXT_ENTRY`] carries (`data.used` of
/// `data.size`).
fn pi_context(record: &serde_json::Value) -> Option<ContextUsage> {
    if record["type"] != "custom" || record["customType"] != PI_CONTEXT_ENTRY {
        return None;
    }
    let count = |name: &str| record["data"].get(name)?.as_u64();
    Some(ContextUsage {
        used: count("used")?,
        size: count("size").filter(|size| *size > 0)?,
    })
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
    context: records::Context,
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

fn witness(file: &fs::File, offset: u64) -> Result<(Witness, u64), Refusal> {
    let metadata = file.metadata().map_err(|_| Refusal::Unreadable)?;
    let modified_ns = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|duration| u64::try_from(duration.as_nanos()).ok())
        .ok_or(Refusal::Unreadable)?;
    let count = offset.min(WITNESS_BYTES);
    let mut digest = Sha256::new();
    for start in [0, offset.saturating_sub(count)] {
        let bytes = crate::source::window::read_at(file, start, count as usize)
            .map_err(|_| Refusal::Unreadable)?;
        digest.update(bytes);
    }
    Ok((
        Witness {
            size: metadata.len(),
            modified_ns,
            digest: format!("{:x}", digest.finalize()),
        },
        count * 2,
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

/// The folders `agent`'s usage is read from, in every account the node
/// registered: its sessions, and for Codex the archived sessions beside
/// them.
fn roots(accounts: &Accounts, agent: Agent) -> Result<Vec<PathBuf>, Refusal> {
    match agent {
        Agent::Cursor => Err(Refusal::Unsupported),
        // Codex moves a session it archives out of its sessions folder.
        Agent::Codex => Ok(crate::session_roots(accounts, agent)
            .into_iter()
            .chain(
                accounts
                    .places(agent, hide_agent_adapter::AccountPath::Usage)
                    .map(Path::to_path_buf),
            )
            .collect()),
        _ => {
            let roots = crate::session_roots(accounts, agent);
            if roots.is_empty() {
                Err(Refusal::Unsupported)
            } else {
                Ok(roots)
            }
        }
    }
}

/// Lists native candidates without reading conversation bodies or following
/// directory links. The discovery work and the retained candidates are capped
/// independently, including folders containing no session files.
pub fn list(accounts: &Accounts, agent: Agent, since_ms: u64) -> Result<Candidates, Refusal> {
    let mut out = Candidates::default();
    let mut pending: Vec<_> = roots(accounts, agent)?
        .into_iter()
        .map(|p| (p, 0))
        .collect();
    let mut visited = 0;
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
                match entry {
                    // agy keeps tool output and artifacts beside each
                    // transcript; only the transcript is a candidate.
                    Ok(entry) if agent == Agent::Antigravity && depth == 0 => {
                        if let Some(transcript) = crate::antigravity::listed(&entry.path()) {
                            pending.push((transcript, depth + 1));
                        }
                    }
                    Ok(entry) => pending.push((entry.path(), depth + 1)),
                    Err(_) => out.skipped += 1,
                }
            }
        } else if metadata.is_file()
            && ((agent == Agent::Grok && path.file_name().is_some_and(|n| n == "updates.jsonl"))
                || (agent == Agent::Antigravity && crate::antigravity::id_of(&path).is_some())
                || (!matches!(agent, Agent::Grok | Agent::Antigravity)
                    && path.extension().is_some_and(|n| n == "jsonl")))
        {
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
    Ok(out)
}

fn checked_path(accounts: &Accounts, agent: Agent, path: &Path) -> Result<PathBuf, Refusal> {
    let canonical =
        hide_platform::fs::identity::canonical(path).map_err(|_| Refusal::Unreadable)?;
    let allowed = roots(accounts, agent)?.into_iter().any(|root| {
        hide_platform::fs::identity::canonical(&root)
            .is_ok_and(|root| canonical != root && canonical.starts_with(root))
    });
    if !allowed {
        return Err(Refusal::OutsideRoot);
    }
    Ok(canonical)
}

fn checked_file(accounts: &Accounts, agent: Agent, path: &Path) -> Result<fs::File, Refusal> {
    let canonical = checked_path(accounts, agent, path)?;
    let file = crate::source::open_nofollow(path).map_err(|_| Refusal::Unreadable)?;
    // Check the opened descriptor too, so a parent link swapped after the
    // canonical check cannot redirect this read outside the allowed root.
    if hide_platform::fs::identity::file_id_of(&file).map_err(|_| Refusal::Unreadable)?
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
    if agent == Agent::Cursor {
        return Err(Refusal::Unsupported);
    }
    let file = checked_file(accounts, agent, path)?;
    let identity = crate::source::file::incarnation(&file).map_err(|_| Refusal::Unreadable)?;
    let size = file.metadata().map_err(|_| Refusal::Unreadable)?.len();
    let summary = if agent == Agent::Grok {
        Some(grok::summary(accounts, path)?)
    } else {
        None
    };
    let mut checkpoint = saved.unwrap_or_default();
    if serde_json::to_vec(&checkpoint)
        .map_err(|_| Refusal::InvalidCheckpoint)?
        .len()
        > 16 * 1024
    {
        return Err(Refusal::InvalidCheckpoint);
    }
    let mut rescanned = checkpoint.identity.is_some()
        && (checkpoint.identity.as_ref() != Some(&identity)
            || size < checkpoint.offset
            || checkpoint.parser_version != PARSER_VERSION);
    let mut witness_bytes = 0;
    if !rescanned && let Some(saved) = &checkpoint.witness {
        let (current, read) = witness(&file, checkpoint.offset)?;
        witness_bytes += read;
        rescanned = saved.digest != current.digest
            || (saved.size == current.size && saved.modified_ns != current.modified_ns);
    }
    if rescanned {
        checkpoint = Checkpoint::default();
    }
    checkpoint.identity = Some(identity);
    checkpoint.parser_version = PARSER_VERSION;
    if agent == Agent::Antigravity {
        let id = crate::antigravity::id_of(path).ok_or(Refusal::OutsideRoot)?;
        // The checkout attributes the calls; a conversation the index does
        // not place yet is still counted, under no project until it does. An
        // index that cannot be read now (agy holding it) refuses the read,
        // which the next pass repeats, rather than losing the project.
        let cwd = crate::antigravity::checkout(accounts.home(), id)
            .map_err(|crate::antigravity::IndexBusy| Refusal::Database)?
            .and_then(|cwd| cwd.to_str().map(str::to_owned));
        records::antigravity_context(&mut checkpoint.context, id, cwd);
    }
    if summary.as_ref().is_some_and(|s| s.is_child()) {
        checkpoint.offset = size;
        checkpoint.finished = true;
        return Ok(Step {
            events: Vec::new(),
            checkpoint,
            read_bytes: summary.as_ref().unwrap().read_bytes,
            has_more: false,
            rescanned,
            skipped: BTreeMap::new(),
        });
    }
    let metadata_bytes = summary.as_ref().map_or(0, |s| s.read_bytes);
    // Both witness checks and the summary share the step's one MiB with the
    // records, which always keep room for one whole record.
    let payload_budget = SESSION_INCREMENT_READ_LIMIT_BYTES
        .checked_sub(metadata_bytes)
        .and_then(|left| left.checked_sub(WITNESSES_BYTES))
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
        read_bytes: metadata_bytes + witness_bytes,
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
                let parsed = if let Some(summary) = &summary {
                    grok::parse(record, summary)
                } else {
                    records::parse(agent, record, &mut step.checkpoint.context)
                        .map(|event| event.into_iter().collect())
                };
                match parsed {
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
