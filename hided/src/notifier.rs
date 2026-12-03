//! The one notifier (operator decision 2026-12-03, mission-126): every
//! desktop, peer-computer and phone notice of this machine's work leaves
//! from here, and only for a line of the core's 내 차례 list
//! (`hide_core::agent_state::push::TurnList`).
//!
//! Its five rules hold for every kind of line:
//! 1. a line that enters the list rings once, after the settle window;
//! 2. right before it rings, the line is read again from the list as it is
//!    then, and one that left, or whose asks were all rung meanwhile, rings
//!    nothing;
//! 3. when a line leaves the list, the notice that stood for it is
//!    withdrawn wherever it went (a batch once none of its lines stands);
//! 4. a line never rings again for an ask already rung, across a restart
//!    too: the asks rung are kept in a capped file named in
//!    `hide_kit::layout` (`Rung`), written off every lock;
//! 5. every send and every withdrawal is one structured diagnostic with no
//!    user text: channel, line kind, an opaque key, the line's age and the
//!    batch's size.
//!
//! Lines that enter within one settle window go as one notice
//! (`LineKind::List`, "내 차례 N건 · <first> 외 N-1건"), whose tap opens 내
//! 차례; a single line keeps its own words and tap target. Where a notice
//! goes is the follower's to decide (`mobile::notice_pass`): this module
//! judges what rings and what is withdrawn.

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hide_core::agent_state::phone::AgentKey;
use hide_core::agent_state::push::{LineKind, Notice, OWN_LIST, TurnList, TurnRow};
use serde_json::json;

/// How long a line waits before it rings, and the window within which lines
/// that enter go as one notice. An agent that passes through a state on its
/// way to a question settles well inside it, so one notice says where it
/// came to rest, and three seconds is still at once for a phone in a pocket.
pub const SETTLE: Duration = Duration::from_secs(3);

/// How long an agent line whose root left the projection (a device that
/// dropped, a list that was briefly empty) keeps its notice before it is
/// withdrawn: one that comes back meanwhile is the same line, rung already.
pub const VANISHED_TTL: Duration = Duration::from_secs(10 * 60);

/// The asks the rung ledger keeps; past it the one rung first is dropped
/// first. 내 차례 holds far fewer lines than this at once, so an ask dropped
/// is one long answered.
pub const RUNG_CAP: usize = 4096;

/// What one ring says and stands for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ring {
    /// The notice: a line's own, or a batch's (`LineKind::List`).
    pub notice: Notice,
    /// The lines it stands for, in the order they entered.
    pub rows: Vec<AgentKey>,
    /// The first line's own notice, what a receiver that cannot read a
    /// batch is sent instead (an older phone app or computer).
    pub lead: Notice,
    /// How long the oldest of its lines has waited, when the core knows.
    pub age: Option<Duration>,
}

/// One notifier pass: what rings now and the notices to withdraw, by key.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Pass {
    pub rings: Vec<Ring>,
    pub withdrawn: Vec<Withdrawn>,
}

/// A notice withdrawn, and where it had gone.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Withdrawn {
    pub key: AgentKey,
    pub kind: LineKind,
    pub went: Went,
    /// A batch's first line, whose own notice a receiver that reads no batch
    /// was sent in its place.
    pub lead: Option<AgentKey>,
}

/// Where a notice went: the follower says it once routed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Went {
    /// This machine's windows or another computer (`DesktopNotices`).
    pub computer: bool,
    pub phone: bool,
}

/// A notice that stands, by its key.
#[derive(Debug)]
struct Out {
    kind: LineKind,
    /// A batch's first line (`Withdrawn::lead`).
    lead: Option<AgentKey>,
    /// The lines it stands for that have not left the list.
    rows: BTreeSet<AgentKey>,
    went: Went,
}

#[derive(Debug)]
struct Batch {
    due: Instant,
    rows: Vec<AgentKey>,
}

/// The notifier's state between passes. The rung ledger outlives a pause of
/// the follower and a restart; everything else starts over with the next
/// pass that seeds.
pub struct Notifier {
    rung: Rung,
    /// The list as last read; `None` until a pass seeds it.
    listed: Option<BTreeMap<AgentKey, TurnRow>>,
    pending: Option<Batch>,
    out: BTreeMap<AgentKey, Out>,
    /// Agent lines whose root left the projection, since when.
    gone: BTreeMap<AgentKey, Instant>,
    /// Counts batches, so each has a tag of its own.
    batches: u64,
}

impl Notifier {
    pub fn new(rung: Rung) -> Self {
        Self {
            rung,
            listed: None,
            pending: None,
            out: BTreeMap::new(),
            gone: BTreeMap::new(),
            batches: 0,
        }
    }

    /// No one could be told anything (no phone and no computer that shows a
    /// notice): the next pass seeds again. What was rung stays rung.
    pub fn reset(&mut self) {
        self.listed = None;
        self.pending = None;
        self.out.clear();
        self.gone.clear();
    }

    pub fn seeded(&self) -> bool {
        self.listed.is_some()
    }

    /// When the pending batch is due.
    pub fn next_due(&self) -> Option<Instant> {
        self.pending.as_ref().map(|batch| batch.due)
    }

    /// Whether the notice under `key` still stands for a line of the list
    /// as last read: one withdrawn, or never rung, does not.
    pub fn stands(&self, key: &AgentKey) -> bool {
        self.out.contains_key(key)
    }

    /// Records where a ring went, for its withdrawal.
    pub fn went(&mut self, key: &AgentKey, went: Went) {
        if let Some(out) = self.out.get_mut(key) {
            out.went.computer |= went.computer;
            out.went.phone |= went.phone;
        }
    }

    /// The ledger's file write owed now, if any; the caller runs it off
    /// every lock.
    pub fn save(&mut self) -> Option<RungSave> {
        self.rung.save()
    }

    /// One pass over the list as it is `at`. The first pass after a reset
    /// seeds: what stands then is never rung (B33) and every ask it stands
    /// for is kept rung; its notices may stand from before, so each line's
    /// leaving still withdraws one wherever it could be. `unix_ms` dates the
    /// lines' ages.
    pub fn observe(&mut self, list: &TurnList, at: Instant, unix_ms: u64) -> Pass {
        let now: BTreeMap<AgentKey, TurnRow> = list
            .rows()
            .map(|row| (row.key().clone(), row.clone()))
            .collect();
        let Some(last) = self.listed.replace(now) else {
            for row in list.rows() {
                self.rung.extend(&row.asks);
                self.out.insert(
                    row.key().clone(),
                    Out {
                        kind: row.notice.kind,
                        lead: None,
                        rows: BTreeSet::from([row.key().clone()]),
                        went: Went {
                            computer: true,
                            phone: true,
                        },
                    },
                );
            }
            return Pass::default();
        };
        let mut pass = Pass::default();
        // Lines that left: an agent line whose root is gone keeps its notice
        // through the grace; any other is withdrawn now.
        let mut left = BTreeSet::new();
        for key in last.keys().filter(|key| list.get(key).is_none()) {
            let vanished = last[key].notice.kind == LineKind::Agent && !list.lists_root(key);
            if vanished {
                self.gone.entry(key.clone()).or_insert(at);
            } else {
                left.insert(key.clone());
            }
        }
        self.gone.retain(|key, since| {
            if list.get(key).is_some() || list.lists_root(key) {
                // Back, or listed without asking any more: the latter left.
                if list.get(key).is_none() {
                    left.insert(key.clone());
                }
                return false;
            }
            let expired = at.saturating_duration_since(*since) >= VANISHED_TTL;
            if expired {
                left.insert(key.clone());
            }
            !expired
        });
        if !left.is_empty() {
            self.withdraw(&left, &mut pass);
            if let Some(batch) = &mut self.pending {
                batch.rows.retain(|key| !left.contains(key));
            }
        }
        // Lines that ring: new to the list, or standing with an ask never
        // rung. Each joins the pending batch, whose window opens with the
        // first.
        for row in list.rows() {
            let key = row.key();
            let waiting = self
                .pending
                .as_ref()
                .is_some_and(|batch| batch.rows.contains(key));
            if waiting || !row.rings(|ask| self.rung.contains(ask)) {
                continue;
            }
            self.pending
                .get_or_insert_with(|| Batch {
                    due: at + SETTLE,
                    rows: Vec::new(),
                })
                .rows
                .push(key.clone());
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|batch| batch.rows.is_empty())
        {
            self.pending = None;
        }
        if self.pending.as_ref().is_some_and(|batch| batch.due <= at) {
            self.ring(list, unix_ms, &mut pass);
        }
        pass
    }

    /// The pending batch's moment is up: each of its lines is read again
    /// from the list as it is now (rule 2), and the ones still listed that
    /// still stand for an ask never rung ring as one notice.
    fn ring(&mut self, list: &TurnList, unix_ms: u64, pass: &mut Pass) {
        let Some(batch) = self.pending.take() else {
            return;
        };
        let rows: Vec<&TurnRow> = batch
            .rows
            .iter()
            .filter_map(|key| list.get(key))
            .filter(|row| row.rings(|ask| self.rung.contains(ask)))
            .collect();
        let dropped = batch.rows.len() - rows.len();
        if dropped > 0 {
            hide_core::diagnostic!(json!({
                "component": "notices", "kind": "notice.not_listed", "rows": dropped,
            }));
        }
        if rows.is_empty() {
            return;
        }
        let words: Vec<Notice> = rows
            .iter()
            .map(|row| row.worded(|ask| self.rung.contains(ask)))
            .collect();
        for row in &rows {
            self.rung.extend(&row.asks);
        }
        let age = rows
            .iter()
            .filter_map(|row| row.since_unix_ms)
            .min()
            .map(|since| Duration::from_millis(unix_ms.saturating_sub(since)));
        let lead = words[0].clone();
        let keys: Vec<AgentKey> = rows.iter().map(|row| row.key().clone()).collect();
        let notice = if rows.len() == 1 {
            lead.clone()
        } else {
            self.batches += 1;
            Notice {
                key: AgentKey {
                    device_id: OWN_LIST.to_owned(),
                    pane_id: format!("{unix_ms}-{}", self.batches),
                },
                kind: LineKind::List,
                count: rows.len(),
                ..lead.clone()
            }
        };
        // A line that rings again replaces its own notice in place, which
        // still stands wherever the earlier one went.
        let went = self
            .out
            .get(&notice.key)
            .map(|out| out.went)
            .unwrap_or_default();
        self.out.insert(
            notice.key.clone(),
            Out {
                kind: notice.kind,
                lead: (notice.kind == LineKind::List).then(|| lead.key.clone()),
                rows: keys.iter().cloned().collect(),
                went,
            },
        );
        pass.rings.push(Ring {
            notice,
            rows: keys,
            lead,
            age,
        });
    }

    /// Takes the lines of `left` out of every notice that stands for them;
    /// a notice none of whose lines stands is withdrawn.
    fn withdraw(&mut self, left: &BTreeSet<AgentKey>, pass: &mut Pass) {
        let mut over = Vec::new();
        for (key, out) in &mut self.out {
            let before = out.rows.len();
            out.rows.retain(|row| !left.contains(row));
            if out.rows.is_empty() && before > 0 {
                over.push(key.clone());
            }
        }
        for key in over {
            if let Some(out) = self.out.remove(&key) {
                pass.withdrawn.push(Withdrawn {
                    key,
                    kind: out.kind,
                    went: out.went,
                    lead: out.lead,
                });
            }
        }
    }
}

/// An opaque key a diagnostic names a notice by: never a pane id, a
/// mission's or an automation's own id, or any text of the line.
pub fn opaque(key: &AgentKey) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, key.tag().as_bytes());
    digest.as_ref()[..6]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The one record of a notice that went out on `channel`.
pub fn record_sent(channel: &str, ring: &Ring) {
    hide_core::diagnostic!(sent_record(channel, ring));
}

fn sent_record(channel: &str, ring: &Ring) -> serde_json::Value {
    json!({
        "component": "notices", "kind": "notice.sent", "channel": channel,
        "line": ring.notice.kind.as_str(), "line_id": opaque(&ring.notice.key),
        "age_ms": ring.age.map(|age| age.as_millis() as u64),
        "batch": ring.rows.len(),
    })
}

/// The one record of a notice withdrawn.
pub fn record_withdrawn(withdrawn: &Withdrawn) {
    hide_core::diagnostic!(withdrawn_record(withdrawn));
}

fn withdrawn_record(withdrawn: &Withdrawn) -> serde_json::Value {
    json!({
        "component": "notices", "kind": "notice.withdrawn",
        "line": withdrawn.kind.as_str(), "line_id": opaque(&withdrawn.key),
        "computer": withdrawn.went.computer, "phone": withdrawn.went.phone,
    })
}

/// The asks rung, oldest first, capped at [`RUNG_CAP`], with the file they
/// are kept in.
pub struct Rung {
    order: VecDeque<String>,
    set: HashSet<String>,
    file: Option<Arc<RungFile>>,
    /// Counts changes; a write carries the count it saw, so a later write
    /// is never replaced by an earlier one that finished after it.
    generation: u64,
    saved: u64,
}

/// The file the rung asks are kept in, written by one writer at a time.
pub struct RungFile {
    path: PathBuf,
    written: Mutex<u64>,
}

/// A write of the ledger owed, run off every lock (`RungSave::run`).
pub struct RungSave {
    file: Arc<RungFile>,
    generation: u64,
    asks: Vec<String>,
}

impl RungSave {
    /// Writes the asks, unless a later generation already was.
    pub fn run(self) {
        let mut written = self
            .file
            .written
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *written >= self.generation {
            return;
        }
        if crate::mobile::store::write_logged(&self.file.path, &RungStore { asks: self.asks }) {
            *written = self.generation;
        }
    }
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
struct RungStore {
    #[serde(default)]
    asks: Vec<String>,
}

impl Rung {
    /// The ledger kept in memory only.
    pub fn in_memory() -> Self {
        Self {
            order: VecDeque::new(),
            set: HashSet::new(),
            file: None,
            generation: 0,
            saved: 0,
        }
    }

    /// The ledger as `state_dir`'s file kept it; a file that is missing or
    /// cannot be read is an empty ledger, recorded, and the next write
    /// replaces it.
    pub fn load(state_dir: &std::path::Path) -> Self {
        let path = hide_kit::layout::notices_rung(state_dir);
        let stored: RungStore = crate::mobile::store::read(&path);
        let mut rung = Self::in_memory();
        rung.extend(&stored.asks);
        rung.generation = 0;
        rung.saved = 0;
        rung.file = Some(Arc::new(RungFile {
            path,
            written: Mutex::new(0),
        }));
        rung
    }

    pub fn contains(&self, ask: &str) -> bool {
        self.set.contains(ask)
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    fn extend(&mut self, asks: &[String]) {
        let mut moved = false;
        for ask in asks {
            if !self.set.insert(ask.clone()) {
                continue;
            }
            self.order.push_back(ask.clone());
            moved = true;
            if self.order.len() > RUNG_CAP
                && let Some(oldest) = self.order.pop_front()
            {
                self.set.remove(&oldest);
            }
        }
        if moved {
            self.generation += 1;
        }
    }

    fn save(&mut self) -> Option<RungSave> {
        let file = self.file.as_ref()?;
        if self.saved == self.generation {
            return None;
        }
        self.saved = self.generation;
        Some(RungSave {
            file: Arc::clone(file),
            generation: self.generation,
            asks: self.order.iter().cloned().collect(),
        })
    }
}

#[cfg(test)]
#[path = "notifier_tests.rs"]
mod tests;
