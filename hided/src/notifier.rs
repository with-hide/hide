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
//!    too: the asks rung and the notices that stand are kept in a file named
//!    in `hide_kit::layout` (`Rung`), written off every lock and capped with
//!    the oldest finished ask dropped first, never one a line still asks
//!    or may ask again from its grace;
//! 5. every send and every withdrawal is one structured diagnostic with no
//!    user text: channel, line kind, an opaque id, the line's age and the
//!    batch's size.
//!
//! Each line belongs to the newest notice that rang for it, so the notices
//! that stand are never more than the lines listed and those in their
//! grace: an older one left standing for no line is withdrawn.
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
use hide_core::agent_state::push::{LineKind, Notice, OWN_LIST, TurnList, TurnRow, is_own};
use serde::{Deserialize, Serialize};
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

/// The asks the rung ledger keeps, and the notices that may stand at once.
/// To make room the ask rung first that no line asks any more is dropped
/// first, an answered ask of a line that asks anew included; 내 차례 holds
/// far fewer lines than this at once, so an ask dropped is one long
/// answered. When every ask kept is still asked, a line
/// that would add one is refused and rings nothing (`notice.rung_full`,
/// once until there is room again): dropping a standing ask would ring it
/// a second time, and ringing without keeping it could not be withdrawn
/// or told apart from a repeat.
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
    /// The other computers it was handed to, each with the tag it was sent
    /// under: the closes they are owed.
    pub handed: Vec<Close>,
}

/// A close one computer is owed: the tag it was sent a notice under.
pub type Close = (String, String);

/// Where a notice went: the follower says it once routed.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Went {
    /// This machine's windows or another computer (`DesktopNotices`).
    pub computer: bool,
    pub phone: bool,
}

/// A notice that stands, by its key. Kept with the rung asks, so a notice
/// shown before a restart is still withdrawn under its own tag after it,
/// on each computer under the tag that computer was sent.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Out {
    kind: LineKind,
    /// A batch's first line (`Withdrawn::lead`).
    lead: Option<AgentKey>,
    /// The lines it stands for that have not left the list.
    rows: BTreeSet<AgentKey>,
    went: Went,
    /// The other computers it was handed to, each with the tag it was sent
    /// under, which its close names (`Notifier::handed`).
    #[serde(default)]
    handed: BTreeMap<String, String>,
}

/// An agent line whose root left the projection: since when, and the asks
/// it had then, which it keeps rung through its grace.
#[derive(Debug)]
struct Gone {
    since: Instant,
    asks: Vec<String>,
}

#[derive(Debug)]
struct Batch {
    due: Instant,
    rows: Vec<AgentKey>,
}

/// The notifier's state between passes. The rung ledger and the notices
/// that stand outlive a restart; the list and the pending batch start over
/// with the next pass that seeds.
pub struct Notifier {
    rung: Rung,
    /// The list as last read; `None` until a pass seeds it.
    listed: Option<BTreeMap<AgentKey, TurnRow>>,
    pending: Option<Batch>,
    out: BTreeMap<AgentKey, Out>,
    /// Agent lines whose root left the projection.
    gone: BTreeMap<AgentKey, Gone>,
    /// Counts batches, so each has a tag of its own.
    batches: u64,
    /// Closes no computer could be told yet (it was not connected), oldest
    /// first, kept in the file and told at the next pass that can.
    owed: VecDeque<Close>,
    /// The asks lines still asked when the file was written, for a line
    /// restored into its grace at the first pass (`seed`).
    asked: HashSet<String>,
}

impl Notifier {
    pub fn new(mut rung: Rung) -> Self {
        let out = std::mem::take(&mut rung.restored).into_iter().collect();
        let owed = std::mem::take(&mut rung.owed).into();
        let asked = std::mem::take(&mut rung.asked).into_iter().collect();
        Self {
            rung,
            listed: None,
            pending: None,
            out,
            gone: BTreeMap::new(),
            batches: 0,
            owed,
            asked,
        }
    }

    /// No one could be told anything (no phone and no computer that shows a
    /// notice): the next pass seeds again. What was rung stays rung, and the
    /// notices that stood were withdrawn by the caller.
    pub fn reset(&mut self) {
        self.listed = None;
        self.pending = None;
        if !self.out.is_empty() {
            self.out.clear();
            self.rung.touch();
        }
        self.gone.clear();
    }

    pub fn seeded(&self) -> bool {
        self.listed.is_some()
    }

    /// When the notifier must look again with no change to the list: the
    /// pending batch's moment, or the end of the earliest vanished line's
    /// grace, whichever comes first.
    pub fn next_due(&self) -> Option<Instant> {
        let grace = self
            .gone
            .values()
            .map(|gone| gone.since + VANISHED_TTL)
            .min();
        self.pending
            .as_ref()
            .map(|batch| batch.due)
            .into_iter()
            .chain(grace)
            .min()
    }

    /// Whether the notice under `key` still stands for a line of the list
    /// as last read: one withdrawn, or never rung, does not.
    pub fn stands(&self, key: &AgentKey) -> bool {
        self.out.contains_key(key)
    }

    /// Records the computers the notice under `key` was handed to, each with
    /// the tag it was sent: a computer's tag belongs to the newest notice
    /// sent under it, so the same pair is taken from every other notice and
    /// from the closes owed, and ending those never closes this one.
    pub fn handed(&mut self, key: &AgentKey, handed: &[Close]) {
        if handed.is_empty() || !self.out.contains_key(key) {
            return;
        }
        let mut moved = false;
        for (other, out) in &mut self.out {
            if other == key {
                continue;
            }
            out.handed.retain(|computer, tag| {
                let taken = handed
                    .iter()
                    .any(|(to, sent)| to == computer && sent == tag);
                moved |= taken;
                !taken
            });
        }
        let before = self.owed.len();
        self.owed.retain(|close| !handed.contains(close));
        moved |= self.owed.len() != before;
        if let Some(out) = self.out.get_mut(key) {
            for (computer, tag) in handed {
                moved |= out.handed.insert(computer.clone(), tag.clone()).as_ref() != Some(tag);
            }
        }
        if moved {
            self.rung.touch();
        }
    }

    /// The closes owed from before, for the caller to tell now; what it
    /// cannot tell it gives back (`owe`).
    pub fn take_owed(&mut self) -> Vec<Close> {
        if self.owed.is_empty() {
            return Vec::new();
        }
        self.rung.touch();
        self.owed.drain(..).collect()
    }

    /// Closes no computer could be told: kept, the oldest dropped past
    /// [`RUNG_CAP`] and said (`notice.close_dropped`).
    pub fn owe(&mut self, closes: Vec<Close>) {
        if closes.is_empty() {
            return;
        }
        for close in closes {
            if !self.owed.contains(&close) {
                self.owed.push_back(close);
            }
        }
        let over = self.owed.len().saturating_sub(RUNG_CAP);
        if over > 0 {
            self.owed.drain(..over);
            hide_core::diagnostic!(json!({
                "component": "notices", "kind": "notice.close_dropped", "closes": over,
            }));
        }
        self.rung.touch();
    }

    /// Records where a ring went, for its withdrawal.
    pub fn went(&mut self, key: &AgentKey, went: Went) {
        if let Some(out) = self.out.get_mut(key) {
            let before = out.went;
            out.went.computer |= went.computer;
            out.went.phone |= went.phone;
            if out.went != before {
                self.rung.touch();
            }
        }
    }

    /// The ledger's file write owed now, if any; the caller runs it off
    /// every lock.
    pub fn save(&mut self) -> Option<RungSave> {
        let out = self
            .out
            .iter()
            .map(|(key, out)| (key.clone(), out.clone()))
            .collect();
        let owed = self.owed.iter().cloned().collect();
        let asked = self.asked_now();
        self.rung.save(out, owed, asked)
    }

    /// The asks a line still asks, or may ask again from its grace: never
    /// dropped to make room.
    fn asked_now(&self) -> HashSet<String> {
        self.listed
            .iter()
            .flat_map(BTreeMap::values)
            .flat_map(|row| &row.asks)
            .chain(self.gone.values().flat_map(|gone| &gone.asks))
            .filter(|ask| self.rung.contains(ask))
            .cloned()
            .collect()
    }

    /// Keeps `asks` rung if they fit under [`RUNG_CAP`], after dropping the
    /// oldest asks no line asks any more; false, reported once, when they do
    /// not. An ask a listed line asks, or one a line in its grace had (one
    /// restored from the file included), is never dropped, since it would
    /// ring again; an older ask of the same line that was answered is.
    fn admit(&mut self, asks: &[String]) -> bool {
        let needed = asks.iter().filter(|ask| !self.rung.contains(ask)).count();
        if self.rung.order.len() + needed > RUNG_CAP {
            let asked = self.asked_now();
            self.rung.drop_finished(needed, &asked);
        }
        if self.rung.order.len() + needed > RUNG_CAP {
            self.rung.refused();
            return false;
        }
        self.rung.extend(asks);
        self.rung.full = false;
        true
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
            return self.seed(list, at);
        };
        let mut pass = Pass::default();
        // Lines that left: an agent line whose root is gone keeps its notice
        // through the grace; any other is withdrawn now.
        let mut left = BTreeSet::new();
        for key in last.keys().filter(|key| list.get(key).is_none()) {
            // An agent line whose root left the projection keeps its notice
            // through the grace; any other has left.
            if !is_own(key) && !list.lists_root(key) {
                self.gone.entry(key.clone()).or_insert_with(|| Gone {
                    since: at,
                    asks: last[key].asks.clone(),
                });
            } else {
                left.insert(key.clone());
            }
        }
        self.gone.retain(|key, gone| {
            if list.get(key).is_some() || list.lists_root(key) {
                // Back, or listed without asking any more: the latter left.
                if list.get(key).is_none() {
                    left.insert(key.clone());
                }
                return false;
            }
            let expired = at.saturating_duration_since(gone.since) >= VANISHED_TTL;
            if expired {
                left.insert(key.clone());
            }
            !expired
        });
        if !left.is_empty() {
            self.withdraw(&left, None, &mut pass);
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

    /// The first pass after a reset or a restart: what stands is never rung
    /// (B33), and every ask it stands for is kept rung. A notice kept from
    /// before stands on for the lines still listed; a line of one that is
    /// not listed yet keeps it through the grace, since what a restart lists
    /// (a pane brought back, a section read) may come a pass later, and
    /// leaves after it. A listed line no kept notice stands for is taken to
    /// have one wherever it could be, so its leaving still withdraws it.
    fn seed(&mut self, list: &TurnList, at: Instant) -> Pass {
        let kept: BTreeSet<AgentKey> = self
            .out
            .values()
            .flat_map(|out| out.rows.iter().cloned())
            .collect();
        let asked = std::mem::take(&mut self.asked);
        for key in kept.iter().filter(|key| list.get(key).is_none()) {
            let line = format!("{}#", key.tag());
            let asks = asked
                .iter()
                .filter(|ask| ask.starts_with(&line))
                .cloned()
                .collect();
            self.gone
                .entry(key.clone())
                .or_insert(Gone { since: at, asks });
        }
        for row in list.rows() {
            // A line past the cap is not taken as rung: it rings once there
            // is room, and is refused until then.
            if !self.admit(&row.asks) || kept.contains(row.key()) {
                continue;
            }
            if self.out.len() >= RUNG_CAP {
                // As many notices stand as the cap: this line's leaving
                // withdraws nothing it may have shown before.
                self.rung.refused();
                continue;
            }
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
                    handed: BTreeMap::new(),
                },
            );
            self.rung.touch();
        }
        Pass::default()
    }

    /// The pending batch's moment is up: each of its lines is read again
    /// from the list as it is now (rule 2), and the ones still listed that
    /// still stand for an ask never rung ring as one notice.
    fn ring(&mut self, list: &TurnList, unix_ms: u64, pass: &mut Pass) {
        let Some(batch) = self.pending.take() else {
            return;
        };
        let ringing: Vec<&TurnRow> = batch
            .rows
            .iter()
            .filter_map(|key| list.get(key))
            .filter(|row| row.rings(|ask| self.rung.contains(ask)))
            .collect();
        let dropped = batch.rows.len() - ringing.len();
        if dropped > 0 {
            hide_core::diagnostic!(json!({
                "component": "notices", "kind": "notice.not_listed", "rows": dropped,
            }));
        }
        if self.out.len() >= RUNG_CAP {
            // As many notices stand as the cap: nothing more is sent that
            // could not be withdrawn.
            self.rung.refused();
            return;
        }
        // Each line is worded by the asks it adds, then kept rung, or
        // refused when the ledger has no room for them.
        let mut rows = Vec::new();
        let mut words = Vec::new();
        for row in ringing {
            let word = row.worded(|ask| self.rung.contains(ask));
            if self.admit(&row.asks) {
                rows.push(row);
                words.push(word);
            }
        }
        if rows.is_empty() {
            return;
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
        // still stands wherever the earlier one went; each line belongs to
        // this notice from now, so an older one left standing for none of
        // its lines is withdrawn.
        let (went, handed) = self
            .out
            .get(&notice.key)
            .map(|out| (out.went, out.handed.clone()))
            .unwrap_or_default();
        let joined: BTreeSet<AgentKey> = keys.iter().cloned().collect();
        self.withdraw(&joined, Some(&notice.key), pass);
        self.rung.touch();
        self.out.insert(
            notice.key.clone(),
            Out {
                kind: notice.kind,
                lead: (notice.kind == LineKind::List).then(|| lead.key.clone()),
                rows: keys.iter().cloned().collect(),
                went,
                handed,
            },
        );
        pass.rings.push(Ring {
            notice,
            rows: keys,
            lead,
            age,
        });
    }

    /// Takes the lines of `left` out of every notice that stands for them
    /// but `keep`; a notice none of whose lines stands is withdrawn. Every
    /// change of a notice's lines is written, so a restart reads them as
    /// they are.
    fn withdraw(&mut self, left: &BTreeSet<AgentKey>, keep: Option<&AgentKey>, pass: &mut Pass) {
        let mut over = Vec::new();
        let mut moved = false;
        for (key, out) in &mut self.out {
            if Some(key) == keep {
                continue;
            }
            let before = out.rows.len();
            out.rows.retain(|row| !left.contains(row));
            moved |= out.rows.len() != before;
            if out.rows.is_empty() && before > 0 {
                over.push(key.clone());
            }
        }
        if moved {
            self.rung.touch();
        }
        for key in over {
            if let Some(out) = self.out.remove(&key) {
                pass.withdrawn.push(Withdrawn {
                    key,
                    kind: out.kind,
                    went: out.went,
                    lead: out.lead,
                    handed: out.handed.into_iter().collect(),
                });
            }
        }
    }
}

/// A ring of one line's notice, or a batch of `notice.count` lines, that
/// has not waited: for tests that place a ring.
#[cfg(test)]
pub(crate) fn ringing(notice: &Notice, lead: &Notice) -> Ring {
    Ring {
        notice: notice.clone(),
        rows: vec![notice.key.clone(); notice.count.max(1)],
        lead: lead.clone(),
        age: Some(Duration::ZERO),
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
    let record = sent_record(channel, ring);
    #[cfg(test)]
    SENT.with(|sent| sent.borrow_mut().push(record.clone()));
    hide_core::diagnostic!(record);
}

#[cfg(test)]
thread_local! {
    /// The send records of this thread, for a test that reads them back.
    pub(crate) static SENT: std::cell::RefCell<Vec<serde_json::Value>> =
        const { std::cell::RefCell::new(Vec::new()) };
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
    /// The notices that stood when the file was written, and the closes
    /// owed then, for the notifier that takes this ledger (`Notifier::new`).
    restored: Vec<(AgentKey, Out)>,
    owed: Vec<Close>,
    asked: Vec<String>,
    /// Whether `notice.rung_full` was said for the ledger as it is.
    full: bool,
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
    out: Vec<(AgentKey, Out)>,
    owed: Vec<Close>,
    asked: Vec<String>,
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
        let store = RungStore {
            asks: self.asks,
            out: self.out,
            owed: self.owed,
            asked: self.asked,
        };
        if crate::mobile::store::write_logged(&self.file.path, &store) {
            *written = self.generation;
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
struct RungStore {
    #[serde(default)]
    asks: Vec<String>,
    /// The notices that stood, each with the lines it stands for and where
    /// it went; absent in a file from before they were kept.
    #[serde(default)]
    out: Vec<(AgentKey, Out)>,
    /// Closes no computer could be told yet.
    #[serde(default)]
    owed: Vec<Close>,
    /// The asks a line still asked or might ask again from its grace, never
    /// dropped to make room.
    #[serde(default)]
    asked: Vec<String>,
}

impl Rung {
    /// The ledger kept in memory only.
    pub fn in_memory() -> Self {
        Self {
            order: VecDeque::new(),
            set: HashSet::new(),
            restored: Vec::new(),
            owed: Vec::new(),
            asked: Vec::new(),
            full: false,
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
        let skip = stored.asks.len().saturating_sub(RUNG_CAP);
        rung.extend(&stored.asks[skip..]);
        rung.restored = stored.out;
        rung.restored.truncate(RUNG_CAP);
        rung.owed = stored.owed;
        let skip = rung.owed.len().saturating_sub(RUNG_CAP);
        rung.owed.drain(..skip);
        rung.asked = stored.asked;
        rung.asked.retain(|ask| rung.set.contains(ask));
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
        }
        if moved {
            self.touch();
        }
    }

    /// Something the file keeps changed.
    fn touch(&mut self) {
        self.generation += 1;
    }

    /// Drops the oldest asks not `asked` any more, as many as `needed`
    /// more asks need to fit under [`RUNG_CAP`].
    fn drop_finished(&mut self, needed: usize, asked: &HashSet<String>) {
        let mut over = (self.order.len() + needed).saturating_sub(RUNG_CAP);
        let mut dropped = Vec::new();
        self.order.retain(|ask| {
            if over == 0 || asked.contains(ask) {
                return true;
            }
            over -= 1;
            dropped.push(ask.clone());
            false
        });
        for ask in &dropped {
            self.set.remove(ask);
        }
        if !dropped.is_empty() {
            self.touch();
        }
    }

    /// A line was refused for want of room: said once until there is room.
    fn refused(&mut self) {
        if !self.full {
            hide_core::diagnostic!(json!({
                "component": "notices", "kind": "notice.rung_full",
                "asks": self.order.len(), "cap": RUNG_CAP,
            }));
        }
        self.full = true;
    }

    fn save(
        &mut self,
        out: Vec<(AgentKey, Out)>,
        owed: Vec<Close>,
        asked: HashSet<String>,
    ) -> Option<RungSave> {
        let file = self.file.as_ref()?;
        if self.saved == self.generation {
            return None;
        }
        self.saved = self.generation;
        Some(RungSave {
            file: Arc::clone(file),
            generation: self.generation,
            asks: self.order.iter().cloned().collect(),
            out,
            owed,
            asked: {
                let mut asked: Vec<String> = asked.into_iter().collect();
                asked.sort_unstable();
                asked
            },
        })
    }
}

#[cfg(test)]
#[path = "notifier_tests.rs"]
mod tests;
