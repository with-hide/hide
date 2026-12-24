//! Hide's own notices as status cells (PRD letters-missions-simplify D-03,
//! D-16, D-17, D-24; `docs/delivery.md`, Hide's notices are status cells).
//!
//! What Hide itself has to tell an agent is not a letter: it is the state of
//! one subject (a mission node, a child agent, a letter the agent sent), held
//! once for the party responsible for it (the Conductor, the parent, the
//! sender). A new fact about the same subject updates the cell, and the cell
//! is gone once its cause is: a cell is computed from facts Hide already
//! holds, the mission's recorded wakes (`Mission::wakes`, kept one standing
//! and one news per node by `missions::push_wake`) and the watches, or posted
//! by a pass that judges a fact kept in memory only (`post_status`), which
//! takes it back once the fact is gone (`retract_status`). A cell that is
//! news (a merge, a revival, a letter that ended) is shown once and then
//! gone; a standing cell (a warning, a failed CI, a blocked child) stays
//! until its cause resolves but is shown again only when it changes.
//!
//! The receiver gets the cells that changed since it last looked, at its
//! turn start (the prompt pull, beside the plan hint) and in `hide inbox`,
//! and both mark what they gave as seen (`take_status`). What each
//! registration saw is kept in the delivery ledger (`Ledger::status_seen`),
//! written behind the memory copy this module reads, and so is the news
//! posted for it and not given yet (`Ledger::owed_notices`).
//! A resting receiver is rung once for a cell it has neither seen nor been
//! rung for in its episode (`status_rings_due`, `delivery::doorbell`), never
//! for an update of one.
//!
//! Every revision is the fact's own and grows with it: a mission's wake
//! count for a node's cell, a watch warning's start, and for a posted cell
//! what its producer names (`post_status`): a blocked child's stop as the
//! engine dated it, a held letter's creation, a news event's moment. Never
//! the clock at posting, so a fact posted again after a restart is the
//! revision its receiver saw, and "changed" is a revision past that. A cell's episode is the revision it began
//! with, kept while facts update it and new once it went and comes back (a
//! recurrence), so a recurrence rings and is given again whatever was seen
//! of the episode before, with no pass between the two needed.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Value, json};

use super::Runtime;
use crate::delivery::Actor;
use crate::delivery::ledger::Ledger;
use crate::delivery::owed_notices::{News, OwedNotices};
use crate::missions::{MissionStatus, PendingWake};

/// The most text one turn's changed cells take in the prompt's context,
/// beside the letters (`delivery::HOOK_LIMIT`): the rest wait, unseen, for
/// the next turn or `hide inbox`.
const SHOWN_BYTES: usize = 3 * 1_024;
/// The most text one cell shows; a longer one is cut.
const CELL_BYTES: usize = 700;
/// What the changed cells open with in a prompt's context.
pub(super) const HEADING: &str = "Hide status, changed since you last looked:\n";
/// The most cells `hide inbox` gives at once.
const INBOX_CELLS: usize = 64;
/// The most cells posted by memory-only passes; the oldest goes first
/// (engineering #15). Bounded in practice by the panes and open letters.
pub(in crate::runtime) const POSTED_LIMIT: usize = 1_024;
/// The subjects a receiver's seen and rung memory keeps.
const SEEN_LIMIT: usize = 256;

/// Keeps `subjects` within `SEEN_LIMIT` by dropping the records of cells
/// that no longer stand (`live` names those that do), oldest revision
/// first; a record of a live cell is never dropped, so it is never handed
/// again for room. Whether any went.
fn bound(subjects: &mut BTreeMap<String, u64>, live: &BTreeSet<String>) -> bool {
    if subjects.len() <= SEEN_LIMIT {
        return false;
    }
    let mut finished: Vec<(u64, String)> = subjects
        .iter()
        .filter(|(subject, _)| !live.contains(*subject))
        .map(|(subject, revision)| (*revision, subject.clone()))
        .collect();
    finished.sort_unstable();
    let over = subjects.len() - SEEN_LIMIT;
    for (_, subject) in finished.into_iter().take(over) {
        subjects.remove(&subject);
    }
    true
}

/// Whether `recipient` saw or was rung for `subject`'s `episode` or a later
/// one: an update rings nothing, a recurrence (a later episode) rings again
/// (B10, B12). The one rule a ring is due by and a held notice stays by.
fn ring_known(
    seen: &BTreeMap<String, BTreeMap<String, u64>>,
    rung: &BTreeMap<String, BTreeMap<String, u64>>,
    recipient: &str,
    subject: &str,
    episode: u64,
) -> bool {
    let reached = |memory: &BTreeMap<String, BTreeMap<String, u64>>| {
        memory
            .get(recipient)
            .and_then(|memory| memory.get(subject))
            .is_some_and(|&at| at >= episode)
    };
    reached(seen) || reached(rung)
}

/// One subject's status for the party responsible for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Cell {
    /// What the cell is about: `node:<mission>:<node>`, `mission:<mission>`,
    /// `repo:<mission>:<node>`, `child:<pane>`, `letter:<id>`, `heal:<line>`
    /// or `resume:<worker>`.
    pub subject: String,
    /// What the receiver reads.
    pub line: String,
    /// Shown once, then gone; a standing cell stays until its cause goes.
    pub news: bool,
    /// Grows with the fact the cell stands for.
    #[serde(skip)]
    pub revision: u64,
    /// The revision the cell's episode began with: kept while a new fact
    /// updates the cell, new when the cell comes back after its cause went.
    /// A receiver that saw or was rung for an earlier episode is rung again.
    #[serde(skip)]
    pub episode: u64,
    /// Rings its receiver while it works, as a `--now` letter does: a
    /// mission's cell for a node's worker or checker
    /// (`PendingWake::mid_turn`).
    #[serde(skip)]
    pub mid_turn: bool,
}

/// A new cell refused because every cell held in memory is live
/// (`POSTED_LIMIT`): the producer keeps its fact and posts it again on its
/// next pass, so the cell lands once there is room.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct StatusFull;

/// A cell and the party it is for: the registration id, or the pane of an
/// agent Hide holds no registration for, and the identity a bell for it
/// would ring.
#[derive(Clone, Debug)]
pub(crate) struct Addressed {
    pub(crate) recipient: String,
    pub(crate) actor: Option<Actor>,
    pub(crate) cell: Cell,
}

/// Recipient key, originating mission if any, and the selected revision.
type ThreadCells = BTreeMap<u64, Vec<(String, Option<String>, Cell)>>;

/// A receiver the doorbell may ring once for the subjects it has never seen
/// (`Runtime::status_rings_due`).
#[derive(Clone, Debug)]
pub(crate) struct StatusRing {
    pub(crate) recipient: String,
    pub(crate) actor: Actor,
    pub(crate) subjects: Vec<String>,
    /// Each subject's episode the bell is for, in `subjects`' order.
    pub(crate) episodes: Vec<u64>,
    /// The newest new cell, which the bell line names.
    pub(crate) line: String,
    pub(crate) others: usize,
    /// A cell of the ring rings while its receiver works (`Cell::mid_turn`).
    pub(crate) mid_turn: bool,
}

#[derive(Default)]
pub(in crate::runtime) struct StatusCells {
    /// The cells memory-only passes posted, by recipient and subject.
    posted: BTreeMap<(String, String), Posted>,
    /// What each recipient saw, by subject: read from the ledger once, then
    /// kept here and written behind (`Effect::StatusSeen`).
    seen: Option<BTreeMap<String, BTreeMap<String, u64>>>,
    /// What each recipient was given while no ledger has read: only the
    /// notices that failure itself leaves (`UNREAD_SUBJECT`), kept here and
    /// never written, so the record on disk is not written over; joined to
    /// `seen` when the ledger first reads (review S8).
    unread_seen: BTreeMap<String, BTreeMap<String, u64>>,
    /// The episode of each subject each recipient was rung for since this
    /// core started.
    rung: BTreeMap<String, BTreeMap<String, u64>>,
    /// Whether the ledger's owed notices were taken up: once, from the first
    /// ledger read. What it holds later is this memory's own copy.
    owed_read: bool,
    /// Whether what is owed may differ from what the ledger holds: a posted
    /// cell moved, or a ledger was published since the two were compared
    /// ([`Runtime::save_owed_notices`]).
    owed_moved: bool,
}

#[derive(Clone, Debug)]
struct Posted {
    actor: Actor,
    cell: Cell,
}

/// The subject of a cell about mission `mission`'s node `node`, or about the
/// mission itself when `node` is empty.
pub(crate) fn node_subject(mission: &str, node: &str) -> String {
    if node.is_empty() {
        format!("mission:{mission}")
    } else {
        format!("node:{mission}:{node}")
    }
}

/// The subject of the cell telling a Conductor that mission `mission`'s
/// node `node` has no repository recorded (`Mission::repo_undecided`).
pub(crate) fn repo_subject(mission: &str, node: &str) -> String {
    format!("{UNREAD_SUBJECT}{mission}:{node}")
}

/// What the subject of a notice the ledger's failure leaves begins with,
/// the one kind given while no ledger has read (`StatusCells::unread_seen`).
const UNREAD_SUBJECT: &str = "repo:";

/// Keep the last reason in the low three bits of the existing read mark.
/// Reuse the mark for the same reason. If the tag goes backwards (e.g.
/// full -> unknown folder), advance to its next occurrence. Thus updates
/// keep one subject and one bell, including after a restart: a repository's
/// pending reason, and why a held letter waits (`held_letters.rs`).
pub(in crate::runtime) fn reason_revision(previous: u64, reason: u64) -> u64 {
    const CYCLE: u64 = 8;
    let next = previous - previous % CYCLE + reason % CYCLE;
    if next < previous {
        next.saturating_add(CYCLE)
    } else {
        next
    }
}

/// A pending repository has its own subject, independent of the node's
/// other news. Put the reason before the list of pull requests, which
/// can be cut to fit the cell.
fn repo_cells<'a>(
    runtime: &'a Runtime,
    mission: &'a crate::missions::Mission,
    ledger: Option<&'a Ledger>,
) -> impl Iterator<Item = Cell> + 'a {
    mission.nodes().filter_map(move |node| {
        let (reason, notice) = runtime.worker_repository_notice(mission, node)?;
        let subject = repo_subject(&mission.id, &node.key);
        let recipient = conductor_recipient(mission, ledger);
        let status = &runtime.status_cells;
        let mut previous = status
            .seen
            .as_ref()
            .or_else(|| ledger.map(|ledger| &ledger.status_seen))
            .and_then(|seen| seen.get(&recipient)?.get(&subject))
            .copied()
            .unwrap_or_default();
        // A thread can read before status_seen joins these two records.
        if let Some(unread) = status
            .unread_seen
            .get(&recipient)
            .and_then(|seen| seen.get(&subject))
        {
            previous = reason_revision(previous, *unread);
        }
        let revision = reason_revision(previous, reason);
        let mut line = format!("Node {} of mission {}: {notice}", node.key, mission.id);
        for pr in &node.state.prs {
            line.push_str(&format!(" #{pr}"));
        }
        Some(Cell {
            subject,
            line: cut(&line),
            news: false,
            revision,
            episode: 1,
            mid_turn: false,
        })
    })
}

/// The subject of a cell about the child in pane `pane`.
pub(crate) fn child_subject(pane: &str) -> String {
    format!("child:{pane}")
}

/// The subject of a cell about letter `id`, for its sender.
pub(crate) fn letter_subject(id: &str) -> String {
    format!("letter:{id}")
}

/// The key a cell for `actor` is kept under: its live registration, or its
/// pane while Hide holds none for it.
pub(crate) fn recipient_key(ledger: Option<&Ledger>, actor: &Actor) -> String {
    ledger
        .and_then(|ledger| {
            ledger
                .agents
                .iter()
                .rev()
                .find(|record| !record.ended && record.actor.same_identity(actor))
        })
        .map_or_else(
            || format!("pane:{}:{}", actor.device_id, actor.pane_id),
            |record| record.id.clone(),
        )
}

fn cut(text: &str) -> String {
    if text.len() <= CELL_BYTES {
        return text.to_owned();
    }
    let mut end = CELL_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", text[..end].trim_end())
}

impl Runtime {
    /// Posts `line` as `recipient`'s cell about `subject`: a pass that judges
    /// a fact kept in memory only (a blocked child, a letter that could not
    /// go). `revision` is the fact's own, from its producer: the same fact
    /// posted again, such as by a core started after a restart, is the same
    /// revision and no change; another fact updates the cell.
    pub(crate) fn post_status(
        &mut self,
        recipient: &Actor,
        subject: String,
        line: String,
        news: bool,
        revision: u64,
    ) -> Result<(), StatusFull> {
        let key = recipient_key(self.delivery_ledger.as_deref().ok(), recipient);
        let line = cut(&line);
        let cells = &mut self.status_cells;
        let mut episode = None;
        if let Some(posted) = cells.posted.get_mut(&(key.clone(), subject.clone())) {
            posted.actor = recipient.clone();
            if posted.cell.line == line
                && posted.cell.news == news
                && posted.cell.revision == revision
            {
                return Ok(());
            }
            episode = Some(posted.cell.episode);
        }
        crate::diagnostic!(json!({
            "component": "status", "kind": "status.posted",
            "recipient": key, "subject": subject, "news": news,
        }));
        let fresh = !cells.posted.contains_key(&(key.clone(), subject.clone()));
        if fresh && cells.posted.len() >= POSTED_LIMIT {
            // A cell whose receiver ended is finished: it goes first, and only
            // a full set of live cells refuses the new one (engineering #15).
            let ledger = self.delivery_ledger.clone().ok();
            let observations = &self.delivery_observations;
            let cells = &mut self.status_cells;
            cells.owed_moved = true;
            cells
                .posted
                .retain(|(to, _), _| receiver_live(ledger.as_deref(), observations, to));
            if cells.posted.len() >= POSTED_LIMIT {
                crate::diagnostic!(json!({
                    "component": "status", "kind": "status.posted_refused_full",
                    "recipient": key, "subject": subject, "cap": POSTED_LIMIT,
                }));
                return Err(StatusFull);
            }
        }
        let cells = &mut self.status_cells;
        cells.owed_moved = true;
        cells.posted.insert(
            (key, subject.clone()),
            Posted {
                actor: recipient.clone(),
                cell: Cell {
                    subject,
                    line,
                    news,
                    revision,
                    episode: episode.unwrap_or(revision),
                    mid_turn: false,
                },
            },
        );
        self.desk_mission_inputs_changed();
        Ok(())
    }

    /// Takes back every posted cell about `subject`: its cause is gone.
    pub(crate) fn retract_status(&mut self, subject: &str) {
        self.retain_posted(|_, about, _| about != subject);
    }

    /// How many new cells have room (`POSTED_LIMIT`) without dropping one.
    pub(in crate::runtime) fn status_room(&self) -> usize {
        POSTED_LIMIT.saturating_sub(self.status_cells.posted.len())
    }

    /// Takes back the standing cell about `subject`, leaving news a later
    /// fact about it posted (a letter's undelivered end after its hold).
    pub(in crate::runtime) fn retract_standing_status(&mut self, subject: &str) {
        self.retain_posted(|_, about, posted| about != subject || posted.cell.news);
    }

    /// Takes back the standing cell about `subject` of the receiver kept
    /// under `recipient` (`recipient_key`) alone: it is no longer the party
    /// responsible for the subject, while others may still be.
    pub(in crate::runtime) fn retract_standing_status_of(
        &mut self,
        recipient: &str,
        subject: &str,
    ) {
        self.retain_posted(|to, about, posted| {
            to != recipient || about != subject || posted.cell.news
        });
    }

    /// The revision of `subject` the receiver kept under `recipient` saw,
    /// as the record keeps it once a ledger read; none while it saw none.
    pub(in crate::runtime) fn status_seen_revision(
        &mut self,
        recipient: &str,
        subject: &str,
    ) -> Option<u64> {
        self.status_seen()?.get(recipient)?.get(subject).copied()
    }

    /// Keeps the posted cells `keep` answers true for, by receiver key,
    /// subject and cell.
    fn retain_posted(&mut self, keep: impl Fn(&str, &str, &Posted) -> bool) {
        let posted = &mut self.status_cells.posted;
        let before = posted.len();
        posted.retain(|(to, about), cell| keep(to, about, cell));
        if posted.len() != before {
            self.status_cells.owed_moved = true;
            self.desk_mission_inputs_changed();
        }
    }

    /// Every cell standing now, one per recipient and subject, the newest
    /// fact of each.
    pub(crate) fn status_cells(&self, ledger: Option<&Ledger>) -> Vec<Addressed> {
        let mut out: BTreeMap<(String, String), Addressed> = BTreeMap::new();
        let mut put = |addressed: Addressed| {
            let key = (addressed.recipient.clone(), addressed.cell.subject.clone());
            match out.get(&key) {
                Some(kept) if kept.cell.revision >= addressed.cell.revision => {}
                _ => {
                    out.insert(key, addressed);
                }
            }
        };
        for addressed in self.mission_cells(ledger) {
            put(addressed);
        }
        for addressed in self.wait_cells(ledger) {
            put(addressed);
        }
        if let Some(ledger) = ledger {
            for addressed in watch_cells(ledger) {
                put(addressed);
            }
        }
        for ((recipient, _), posted) in &self.status_cells.posted {
            put(Addressed {
                recipient: recipient.clone(),
                actor: Some(posted.actor.clone()),
                cell: posted.cell.clone(),
            });
        }
        out.into_values().collect()
    }

    /// The cells of each mission's recorded wakes: the Conductor's, or a
    /// worker's for a wake to it. A cancelled mission tells no one (D-51).
    fn mission_cells(&self, ledger: Option<&Ledger>) -> Vec<Addressed> {
        let mut out = Vec::new();
        for mission in &self.missions.book.missions {
            if mission.status == MissionStatus::Cancelled {
                continue;
            }
            for wake in &mission.wakes {
                let recipient = wake_recipient(mission, wake, ledger);
                let actor = match &wake.to {
                    Some(agent) => registered_actor(ledger, agent),
                    None => mission
                        .conductor
                        .agent_id
                        .as_deref()
                        .and_then(|agent| registered_actor(ledger, agent))
                        .or_else(|| Some(mission.conductor.actor.clone())),
                };
                out.push(Addressed {
                    recipient,
                    actor,
                    cell: self.wake_cell(mission, wake),
                });
            }
            for cell in repo_cells(self, mission, ledger) {
                out.push(Addressed {
                    recipient: conductor_recipient(mission, ledger),
                    actor: mission
                        .conductor
                        .agent_id
                        .as_deref()
                        .and_then(|agent| registered_actor(ledger, agent))
                        .or_else(|| Some(mission.conductor.actor.clone())),
                    cell,
                });
            }
        }
        out
    }

    fn wake_cell(
        &self,
        mission: &crate::missions::Mission,
        wake: &crate::missions::PendingWake,
    ) -> Cell {
        Cell {
            subject: node_subject(&mission.id, &wake.node),
            // Each change request in its own node's repository's host's
            // words (PRD mission-multi-repo D-20).
            line: cut(&super::missions::wake_words(mission, wake, &|key| {
                self.node_unit(mission, key)
            })),
            news: !wake.standing(),
            revision: wake.seq,
            episode: wake.opened_seq.unwrap_or(wake.seq),
            mid_turn: wake.mid_turn(),
        }
    }

    /// What `recipient` saw, read from the ledger the first time.
    /// None until a ledger was read: what was seen before then is on disk,
    /// and a map begun empty would write over it.
    fn status_seen(&mut self) -> Option<&mut BTreeMap<String, BTreeMap<String, u64>>> {
        if self.status_cells.seen.is_none()
            && let Ok(ledger) = self.delivery_ledger.as_ref()
        {
            let mut seen = ledger.status_seen.clone();
            // What was given while no ledger read joins what it records.
            for (recipient, subjects) in std::mem::take(&mut self.status_cells.unread_seen) {
                let kept = seen.entry(recipient).or_default();
                for (subject, revision) in subjects {
                    let at = kept.entry(subject).or_default();
                    // The notice given during the outage came after the
                    // persisted reason, regardless of its numeric tag.
                    *at = reason_revision(*at, revision);
                }
            }
            self.status_cells.seen = Some(seen);
        }
        self.status_cells.seen.as_mut()
    }

    /// The cells of the agent in `caller`'s pane on `device` that changed
    /// since it last looked, marked seen now: for a turn's prompt as many as
    /// `room` bytes of text hold, at most `SHOWN_BYTES`; for `hide inbox`
    /// (`room` none) at most `INBOX_CELLS`. A news cell seen is gone. None
    /// for a caller in no pane Hide observes. At a tool event (`tool`) only
    /// the cells that reach a working agent (`Cell::mid_turn`), for a kind
    /// that takes letters there, as a `--now` letter goes (PRD
    /// mission-speed-2 D-03); a tool event while no mission holds such a
    /// cell reads nothing more.
    pub(crate) fn take_status(
        &mut self,
        device: &str,
        caller: &str,
        room: Option<usize>,
        tool: bool,
    ) -> Option<Vec<Cell>> {
        if tool
            && !self
                .missions
                .book
                .missions
                .iter()
                .any(|mission| mission.wakes.iter().any(PendingWake::mid_turn))
        {
            return None;
        }
        let crate::workspace_control::Caller::Pane(pane) =
            crate::workspace_control::Caller::parse(caller)
        else {
            return None;
        };
        let pane = crate::address::named_pane_id(self.node.as_str(), device, pane);
        let actor = self.delivery_observations.get(&pane)?.actor.clone();
        // The operator stopped its mission: a hook hands it nothing, so a
        // prompt they type to it moves it alone. `hide inbox` still reads.
        if (tool || room.is_some()) && self.halt_holds(&actor) {
            return None;
        }
        // A prompt hook that cannot hand the agent context (Grok) takes
        // nothing: the agent reads its cells with `hide inbox` (B11, B12).
        let hands_over = if tool {
            hide_agent_adapter::adapter(&actor.kind).is_some_and(|row| row.tool_letters.is_some())
        } else {
            room.is_none() || crate::delivery::mailbox::prompt_hook(&actor.kind)
        };
        if !hands_over {
            return None;
        }
        let ledger = self.delivery_ledger.clone().ok();
        let recipient = match ledger.as_deref() {
            Some(ledger) => recipient_key(Some(ledger), &actor),
            // Before the first read, match the open mission's recorded
            // Conductor, including its session. A pane can be reused.
            None if self.status_cells.seen.is_none() => {
                conductor_recipient(self.missions.book.conducted_open(&actor)?, None)
            }
            None => return None,
        };
        // A tool event builds cells only for a caller a mission cell waits
        // for.
        if tool
            && !self.missions.book.missions.iter().any(|mission| {
                mission
                    .wakes
                    .iter()
                    .any(|wake| wake.to.as_deref() == Some(recipient.as_str()))
            })
        {
            return Some(Vec::new());
        }
        Some(self.take_cells(&recipient, ledger.as_deref(), room, tool))
    }

    #[cfg(test)]
    pub(crate) fn take_status_of(
        &mut self,
        recipient: &str,
        ledger: Option<&Ledger>,
        room: Option<usize>,
    ) -> Vec<Cell> {
        self.take_cells(recipient, ledger, room, false)
    }

    fn take_cells(
        &mut self,
        recipient: &str,
        ledger: Option<&Ledger>,
        room: Option<usize>,
        mid_turn: bool,
    ) -> Vec<Cell> {
        // While no ledger reads, only the notices its failure leaves are
        // given (`unseen_cells`), seen in memory (`cells_seen`).
        self.status_seen();
        let mine = self
            .status_cells(ledger)
            .into_iter()
            .filter(|addressed| addressed.recipient == recipient)
            .filter(|addressed| !mid_turn || addressed.cell.mid_turn)
            .map(|addressed| addressed.cell);
        let given = self.unseen_cells(recipient, ledger, mine, room);
        if !given.is_empty() {
            crate::diagnostic!(json!({
                "component": "status", "kind": "status.taken", "recipient": recipient,
                "cells": given.len(), "inbox": room.is_none(),
            }));
        }
        self.cells_seen(recipient, ledger, &given);
        given
    }

    /// The same newest-first selection and prompt budget for a pane and a
    /// thread. Selection never consumes input. Only the caller knows when
    /// the recipient actually took it.
    fn unseen_cells(
        &self,
        recipient: &str,
        ledger: Option<&Ledger>,
        cells: impl Iterator<Item = Cell>,
        room: Option<usize>,
    ) -> Vec<Cell> {
        let read = self
            .status_cells
            .seen
            .as_ref()
            .or(ledger.map(|ledger| &ledger.status_seen));
        let seen = read
            .unwrap_or(&self.status_cells.unread_seen)
            .get(recipient);
        let mut mine: Vec<_> = cells
            .filter(|cell| read.is_some() || cell.subject.starts_with(UNREAD_SUBJECT))
            .filter(|cell| {
                seen.and_then(|seen| seen.get(&cell.subject))
                    .is_none_or(|at| *at < cell.revision)
            })
            .collect();
        mine.sort_by_key(|cell| std::cmp::Reverse(cell.revision));
        if let Some(room) = room {
            let mut bytes = HEADING.len();
            let count = mine
                .iter()
                .take_while(|cell| {
                    bytes += cell.line.len() + 4 * cell.line.lines().count().max(1);
                    bytes <= room.min(SHOWN_BYTES)
                })
                .count();
            mine.truncate(count);
        } else {
            mine.truncate(INBOX_CELLS);
        }
        mine
    }

    /// One pass over the book and the bounded posted notices. Do not build
    /// other sessions' cells on every publish. A worker's own wake cannot
    /// replace the Conductor's revision even if they name the same node.
    pub(super) fn thread_cells(&self, ledger: Option<&Ledger>) -> ThreadCells {
        let mut grouped = BTreeMap::new();
        let mut put = |number: u64, recipient: &str, mission: Option<&str>, cell: Cell| {
            let cells = grouped
                .entry((number, recipient.to_owned()))
                .or_insert_with(BTreeMap::<String, (Option<String>, Cell)>::new);
            if cells
                .get(&cell.subject)
                .is_none_or(|(_, old)| old.revision < cell.revision)
            {
                cells.insert(cell.subject.clone(), (mission.map(str::to_owned), cell));
            }
        };
        for mission in &self.missions.book.missions {
            if mission.status != MissionStatus::Cancelled
                && let Some(number) = self.conductor_thread(&mission.conductor.actor)
                && self.desk_conducts(number)
            {
                let recipient = conductor_recipient(mission, ledger);
                for wake in mission.wakes.iter().filter(|wake| wake.to.is_none()) {
                    put(
                        number,
                        &recipient,
                        Some(&mission.id),
                        self.wake_cell(mission, wake),
                    );
                }
                // A thread Conductor is told of an undecided repository as
                // a pane's is (review S8).
                for cell in repo_cells(self, mission, ledger) {
                    put(number, &recipient, Some(&mission.id), cell);
                }
            }
        }
        // A letter's hold or refusal belongs to its sender, even when it
        // has no mission. An origin report belongs to its current Conductor.
        for ((recipient, subject), posted) in &self.status_cells.posted {
            let Some(number) = self
                .conductor_thread(&posted.actor)
                .filter(|n| self.desk_conducts(*n))
            else {
                continue;
            };
            let mission = subject.strip_prefix("mission-report:");
            if let Some(id) = mission
                && self.missions.book.get(id).is_none_or(|m| {
                    m.status == MissionStatus::Cancelled
                        || self.conductor_thread(&m.conductor.actor) != Some(number)
                })
            {
                continue;
            }
            put(number, recipient, mission, posted.cell.clone());
        }
        let mut out = ThreadCells::new();
        for ((number, recipient), cells) in grouped {
            let given = self.unseen_cells(
                &recipient,
                ledger,
                cells.values().map(|(_, cell)| cell.clone()),
                Some(SHOWN_BYTES),
            );
            for cell in given {
                let mission = cells[&cell.subject].0.clone();
                out.entry(number)
                    .or_default()
                    .push((recipient.clone(), mission, cell));
            }
        }
        out
    }

    /// A Hide Bot thread's turn that was handed `given` of `recipient`'s
    /// cells ended done: they are seen, as a pane's prompt pull marks what
    /// it gave (PRD bot-thread-conductor D-03). A newer revision of a
    /// subject that came meanwhile stays unseen.
    pub(in crate::runtime) fn cells_taken(&mut self, recipient: &str, given: &[Cell]) {
        if given.is_empty() {
            return;
        }
        let ledger = self.delivery_ledger.clone().ok();
        self.cells_seen(recipient, ledger.as_deref(), given);
    }

    /// Marks `given` seen by `recipient`, drops the news among them and
    /// writes what it saw behind: the one end of every take.
    fn cells_seen(&mut self, recipient: &str, ledger: Option<&Ledger>, given: &[Cell]) {
        let Some(seen) = self.status_seen() else {
            // No ledger has read: kept in memory only (`unread_seen`), and
            // only while the cell stands, so it stays bounded by the cells.
            let live: BTreeSet<String> = self
                .status_cells(ledger)
                .into_iter()
                .filter(|addressed| addressed.recipient == recipient)
                .map(|addressed| addressed.cell.subject)
                .collect();
            let seen = self
                .status_cells
                .unread_seen
                .entry(recipient.to_owned())
                .or_default();
            for cell in given {
                let at = seen.entry(cell.subject.clone()).or_default();
                *at = (*at).max(cell.revision);
            }
            seen.retain(|subject, _| live.contains(subject));
            return;
        };
        let seen = seen.entry(recipient.to_owned()).or_default();
        for cell in given {
            let at = seen.entry(cell.subject.clone()).or_default();
            // A thread may finish after the first ledger read. Its outage
            // notice had no saved mark to advance from at handover. Join
            // it just as status_seen joins a turn finished before recovery.
            *at = if cell.subject.starts_with(UNREAD_SUBJECT)
                && cell.revision == super::missions::WorkerRepoIssue::Ledger as u64
            {
                reason_revision(*at, cell.revision)
            } else {
                (*at).max(cell.revision)
            };
        }
        self.drop_seen_news(recipient, given);
        // A news cell seen is gone, so its subject's record goes with it,
        // unless a standing cell of the subject still stands: what is kept
        // is bounded by the standing cells, never pushed out by news (B12).
        let live: BTreeSet<String> = self
            .status_cells(ledger)
            .into_iter()
            .filter(|addressed| addressed.recipient == recipient)
            .map(|addressed| addressed.cell.subject)
            .collect();
        let gone: Vec<&str> = given
            .iter()
            .filter(|cell| cell.news && !live.contains(&cell.subject))
            .map(|cell| cell.subject.as_str())
            .collect();
        if let Some(rung) = self.status_cells.rung.get_mut(recipient) {
            for subject in &gone {
                rung.remove(*subject);
            }
            bound(rung, &live);
        }
        let Some(all) = self.status_seen() else {
            return;
        };
        let seen = all.entry(recipient.to_owned()).or_default();
        for subject in &gone {
            seen.remove(*subject);
        }
        bound(seen, &live);
        let kept = seen.clone();
        if kept.is_empty() {
            all.remove(recipient);
        }
        // Only a registration's seen cells outlast the core.
        self.save_seen(recipient, kept);
        // What it took is no longer a held notice, at once: the mark, the
        // counts and the safety net read the same holds.
        if !given.is_empty() {
            self.delivery_holds_taken(recipient, given);
        }
    }

    /// Lets the news cells `recipient` was just given go: a posted one from
    /// memory, a mission's wake from its record.
    fn drop_seen_news(&mut self, recipient: &str, given: &[Cell]) {
        let news: Vec<&Cell> = given.iter().filter(|cell| cell.news).collect();
        if news.is_empty() {
            return;
        }
        self.status_cells.owed_moved = true;
        self.status_cells.posted.retain(|(to, subject), posted| {
            !(to == recipient
                && news
                    .iter()
                    .any(|cell| cell.subject == *subject && cell.revision == posted.cell.revision))
        });
        let ledger = self.delivery_ledger.clone().ok();
        let mut changed = false;
        for mission in &mut self.missions.book.missions {
            let keep: Vec<bool> = mission
                .wakes
                .iter()
                .map(|wake| {
                    wake.standing()
                        || wake_recipient(mission, wake, ledger.as_deref()) != recipient
                        || !news.iter().any(|cell| {
                            cell.subject == node_subject(&mission.id, &wake.node)
                                && cell.revision >= wake.seq
                        })
                })
                .collect();
            if keep.iter().all(|kept| *kept) {
                continue;
            }
            let mut at = 0;
            mission.wakes.retain(|_| {
                at += 1;
                keep[at - 1]
            });
            changed = true;
        }
        if changed {
            self.save_missions();
        }
        let waits: Vec<&str> = news
            .iter()
            .map(|cell| cell.subject.as_str())
            .filter(|subject| subject.starts_with("wait:"))
            .collect();
        if !waits.is_empty() {
            self.drop_seen_wait_notices(recipient, &waits);
        }
    }

    /// The receivers to ring once now: each with a cell whose subject it has
    /// neither seen nor been rung for, and an identity a bell can reach.
    pub(crate) fn status_rings_due(&mut self) -> Vec<StatusRing> {
        if self.status_quiet() {
            return Vec::new();
        }
        self.prune_status();
        let ledger = self.delivery_ledger.clone().ok();
        let cells = self.status_cells(ledger.as_deref());
        let mut fresh: BTreeMap<String, (Actor, Vec<Cell>)> = BTreeMap::new();
        let Some(seen) = self.status_seen().cloned() else {
            return Vec::new();
        };
        let mut live: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        for addressed in &cells {
            live.entry(addressed.recipient.as_str())
                .or_default()
                .insert(addressed.cell.subject.clone());
        }
        let empty = BTreeSet::new();
        for (to, subjects) in self.status_cells.rung.iter_mut() {
            bound(subjects, live.get(to.as_str()).unwrap_or(&empty));
        }
        let rung = &self.status_cells.rung;
        for addressed in cells {
            let Some(actor) = addressed.actor else {
                continue;
            };
            // A Hide Bot thread is never rung: its cells are its next turn's
            // input (`desk/conducting.rs`, PRD bot-thread-conductor D-08).
            if self.conductor_thread(&actor).is_some() {
                continue;
            }
            // Seen or rung for this episode: an update rings nothing, a
            // recurrence (a later episode) rings again (B10, B12).
            if ring_known(
                &seen,
                rung,
                &addressed.recipient,
                &addressed.cell.subject,
                addressed.cell.episode,
            ) {
                continue;
            }
            fresh
                .entry(addressed.recipient)
                .or_insert_with(|| (actor, Vec::new()))
                .1
                .push(addressed.cell);
        }
        fresh
            .into_iter()
            .map(|(recipient, (actor, mut cells))| {
                cells.sort_by_key(|cell| std::cmp::Reverse(cell.revision));
                StatusRing {
                    recipient,
                    actor,
                    mid_turn: cells.iter().any(|cell| cell.mid_turn),
                    line: cells[0].line.clone(),
                    others: cells.len() - 1,
                    episodes: cells.iter().map(|cell| cell.episode).collect(),
                    subjects: cells.into_iter().map(|cell| cell.subject).collect(),
                }
            })
            .collect()
    }

    /// The workers a mission woke Hide for with a cell they have not seen
    /// (`mission_health::hide_wake`, a node's fix while its worker sleeps),
    /// and the agents with an ended wait's notice they have not seen (PRD
    /// core-wait B17): each one's identity and the newest such cell's
    /// revision. A cell rings a resting receiver; one for a sleeping agent
    /// wakes it instead (`agent_sleep::letters`), once per revision.
    pub(crate) fn worker_cells_unseen(&mut self) -> Vec<(String, Actor, u64)> {
        let ledger = self.delivery_ledger.clone().ok();
        let Some(seen) = self.status_seen().cloned() else {
            return Vec::new();
        };
        let mut newest: BTreeMap<String, (Actor, u64)> = BTreeMap::new();
        for mission in &self.missions.book.missions {
            for wake in &mission.wakes {
                let Some(agent) = wake.to.as_deref() else {
                    continue;
                };
                let subject = node_subject(&mission.id, &wake.node);
                let looked = seen
                    .get(agent)
                    .and_then(|seen| seen.get(&subject))
                    .copied()
                    .unwrap_or(0);
                if wake.seq <= looked {
                    continue;
                }
                let Some(actor) = registered_actor(ledger.as_deref(), agent) else {
                    continue;
                };
                let entry = newest.entry(agent.to_owned()).or_insert((actor, 0));
                entry.1 = entry.1.max(wake.seq);
            }
        }
        for (agent, actor, revision) in self.wait_notices_unseen(&seen) {
            let entry = newest.entry(agent).or_insert((actor, 0));
            entry.1 = entry.1.max(revision);
        }
        newest
            .into_iter()
            .filter(|(_, (actor, _))| !self.halt_holds(actor))
            .map(|(agent, (actor, revision))| (agent, actor, revision))
            .collect()
    }

    /// The last memory check before `ring`'s line is typed, as a letter's
    /// bell has (`delivery_bell_current`): its receiver has not taken every
    /// cell of the ring since the verdict (a prompt pull or `hide inbox`
    /// between the two), the pane is as the verdict read it, no operator
    /// line waits there, and the verdict still holds at `now`.
    pub(crate) fn status_ring_current(
        &mut self,
        ring: &StatusRing,
        observed: &super::delivery::Observation,
        patience: crate::delivery::doorbell::Patience,
        now: u64,
    ) -> Result<(), crate::delivery::doorbell::Hold> {
        use crate::delivery::doorbell::Hold;
        let unseen = self.status_seen().is_some_and(|seen| {
            let looked = seen.get(&ring.recipient);
            ring.subjects
                .iter()
                .zip(&ring.episodes)
                .any(|(subject, &episode)| {
                    looked
                        .and_then(|looked| looked.get(subject))
                        .is_none_or(|&at| at < episode)
                })
        });
        if !unseen {
            return Err(Hold::Letter);
        }
        let current = self.delivery_pane_unmoved(observed)?;
        if self.halt_holds_bell(&observed.actor) {
            return Err(Hold::Halted);
        }
        if self.input_queue_holds_bell(current) {
            return Err(Hold::Queued);
        }
        crate::delivery::doorbell::judge(current, patience, now)
    }

    /// The doorbell rang `ring`'s recipient for its subjects: none of them
    /// rings it again in this episode.
    pub(crate) fn status_rung(&mut self, ring: &StatusRing) {
        self.status_cells
            .rung
            .entry(ring.recipient.clone())
            .or_default()
            .extend(
                ring.subjects
                    .iter()
                    .cloned()
                    .zip(ring.episodes.iter().copied()),
            );
    }

    /// Whether no cell can stand and nothing is remembered of one: the
    /// doorbell's pass then reads nothing more.
    fn status_quiet(&self) -> bool {
        self.status_cells.posted.is_empty()
            && self.status_cells.rung.is_empty()
            && self
                .status_cells
                .seen
                .as_ref()
                .is_some_and(BTreeMap::is_empty)
            && self
                .missions
                .book
                .missions
                .iter()
                .all(|mission| mission.wakes.is_empty() && !Self::may_have_repo_notice(mission))
            && self
                .snapshot
                .ui_state
                .waits
                .waits
                .iter()
                .all(|wait| wait.open())
            && self.delivery_ledger.as_ref().map_or(true, |ledger| {
                ledger.watches.iter().all(|watch| watch.warning_count == 0)
            })
    }

    /// Forgets the receivers that ended: what they saw and were rung for.
    /// A live receiver's records are bounded where they are written, against
    /// the cells that stand then ([`bound`]), never here: a pass before the
    /// book is read would see no cell standing (B10, B12). What a
    /// registration saw is written behind to the ledger when it changed.
    fn prune_status(&mut self) {
        let ledger = self.delivery_ledger.clone().ok();
        let observations = &self.delivery_observations;
        let live = |to: &str| receiver_live(ledger.as_deref(), observations, to);
        let rung = &mut self.status_cells.rung;
        rung.retain(|to, subjects| live(to) && !subjects.is_empty());
        if ledger.is_none() {
            return;
        }
        let mut changed = Vec::new();
        let Some(seen) = self.status_cells.seen.as_mut() else {
            return;
        };
        seen.retain(|to, subjects| {
            let keep = live(to) && !subjects.is_empty();
            if !keep {
                changed.push((to.clone(), BTreeMap::new()));
            }
            keep
        });
        for (recipient, kept) in changed {
            self.save_seen(&recipient, kept);
        }
    }

    /// What Hide owes registered agents now, for `ledger` to keep: the news
    /// not given yet and what a heal owes.
    pub(in crate::runtime) fn owed_notices(&self, ledger: &Ledger) -> OwedNotices {
        let mut owed = OwedNotices::default();
        self.heal_letters.keep(&mut owed);
        let mut news = self
            .status_cells
            .posted
            .iter()
            .filter(|((to, _), posted)| posted.cell.news && !to.starts_with("pane:"))
            .peekable();
        if news.peek().is_none() {
            return owed;
        }
        let live: BTreeSet<&str> = ledger
            .agents
            .iter()
            .filter(|record| !record.ended)
            .map(|record| record.id.as_str())
            .collect();
        for ((to, subject), posted) in news.filter(|((to, _), _)| live.contains(to.as_str())) {
            owed.news.entry(to.clone()).or_default().insert(
                subject.clone(),
                News {
                    line: posted.cell.line.clone(),
                    revision: posted.cell.revision,
                    episode: posted.cell.episode,
                },
            );
        }
        owed
    }

    /// Takes up what a core before this one still owed, once, from the first
    /// ledger this core reads: the news of each registration that is live
    /// still, and what its heal owed.
    pub(in crate::runtime) fn take_up_owed_notices(&mut self) {
        let Ok(ledger) = self.delivery_ledger.clone() else {
            return;
        };
        if std::mem::replace(&mut self.status_cells.owed_read, true) {
            return;
        }
        // What is not taken up, since its receiver ended, leaves the ledger.
        self.status_cells.owed_moved = true;
        self.heal_letters.take_up(&ledger.owed_notices);
        for (to, cells) in &ledger.owed_notices.news {
            let Some(actor) = registered_actor(Some(&ledger), to) else {
                continue;
            };
            for (subject, news) in cells {
                self.status_cells
                    .posted
                    .entry((to.clone(), subject.clone()))
                    .or_insert_with(|| Posted {
                        actor: actor.clone(),
                        cell: Cell {
                            subject: subject.clone(),
                            line: news.line.clone(),
                            news: true,
                            revision: news.revision,
                            episode: news.episode,
                            mid_turn: false,
                        },
                    });
            }
        }
    }

    /// A ledger was published: what it keeps as owed, and the registrations
    /// anything can be owed to, may differ from the last one's.
    pub(in crate::runtime) fn owed_ledger_published(&mut self) {
        self.status_cells.owed_moved = true;
    }

    /// Writes what Hide owes behind to the ledger when the ledger holds
    /// something else: compared with the ledger itself, so one read again
    /// from its file is written over by what is owed now. They are compared
    /// only once either moved. A write the store could not make is asked for
    /// again when it next publishes a ledger.
    pub(in crate::runtime) fn save_owed_notices(&mut self) {
        let (Ok(ledger), Some(client)) =
            (self.delivery_ledger.clone(), self.delivery_client.clone())
        else {
            return;
        };
        let moved = self.heal_letters.take_moved();
        if !std::mem::take(&mut self.status_cells.owed_moved) && !moved {
            return;
        }
        self.drop_ended_counts();
        let owed = self.owed_notices(&ledger);
        if owed == ledger.owed_notices {
            return;
        }
        if let Err(code) = client.post(crate::delivery::worker::Effect::NoticesOwed(owed)) {
            self.status_cells.owed_moved = true;
            crate::diagnostic!(json!({
                "component": "status", "kind": "status.owed_unsaved", "code": code,
            }));
        }
    }

    /// Writes what registration `recipient` saw behind to the ledger; a
    /// pane's is memory only. What is owed goes with it, so the news it was
    /// given leaves the ledger in the write that says it was seen.
    fn save_seen(&self, recipient: &str, seen: BTreeMap<String, u64>) {
        if recipient.starts_with("pane:") {
            return;
        }
        let owed = self
            .delivery_ledger
            .as_deref()
            .ok()
            .map(|ledger| self.owed_notices(ledger));
        if let Some(client) = self.delivery_client.clone()
            && let Err(code) = client.post(crate::delivery::worker::Effect::StatusSeen {
                recipient: recipient.to_owned(),
                seen,
                owed,
            })
        {
            crate::diagnostic!(json!({
                "component": "status", "kind": "status.seen_unsaved",
                "recipient": recipient, "code": code,
            }));
        }
    }
}

#[cfg(test)]
impl Runtime {
    /// The cells `mission`'s Conductor reads now, taken as its turn's
    /// prompt would take them, with room for all.
    pub(crate) fn take_conductor_cells(&mut self, mission: &str) -> Vec<Cell> {
        let ledger = self.delivery_ledger.clone().ok();
        let conductor = &self.missions.book.get(mission).expect("mission").conductor;
        let recipient = conductor
            .agent_id
            .clone()
            .unwrap_or_else(|| recipient_key(ledger.as_deref(), &conductor.actor));
        self.take_status_of(&recipient, ledger.as_deref(), Some(usize::MAX))
    }

    /// As a core started while the ledger does not read: nothing of what
    /// the record says was seen is loaded yet.
    pub(crate) fn forget_status_seen(&mut self) {
        self.status_cells.seen = None;
    }

    /// What `recipient` saw, as the record keeps it once a ledger read.
    pub(crate) fn status_seen_of(&mut self, recipient: &str) -> BTreeMap<String, u64> {
        self.status_seen()
            .and_then(|seen| seen.get(recipient).cloned())
            .unwrap_or_default()
    }

    /// Every cell standing now for `recipient`, seen or not.
    pub(crate) fn cells_of(&self, recipient: &str) -> Vec<Cell> {
        let ledger = self.delivery_ledger.clone().ok();
        self.status_cells(ledger.as_deref())
            .into_iter()
            .filter(|addressed| addressed.recipient == recipient)
            .map(|addressed| addressed.cell)
            .collect()
    }
}

/// Whom a mission's recorded wake is for: the worker it names, else the
/// Conductor (`conductor_recipient`).
fn wake_recipient(
    mission: &crate::missions::Mission,
    wake: &PendingWake,
    ledger: Option<&Ledger>,
) -> String {
    wake.to
        .clone()
        .unwrap_or_else(|| conductor_recipient(mission, ledger))
}

/// The key `mission`'s Conductor's cells are kept under: its registration,
/// else its pane.
fn conductor_recipient(mission: &crate::missions::Mission, ledger: Option<&Ledger>) -> String {
    mission
        .conductor
        .agent_id
        .clone()
        .unwrap_or_else(|| recipient_key(ledger, &mission.conductor.actor))
}

/// Whether a mission's Conductor got Hide's notice about one of its nodes
/// (the node's cell, `node_subject`), the one verdict the safety net, `hide
/// mission show` and the held counts read: "told" means received, never
/// queued.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ConductorNotice {
    /// What the Conductor saw (at a turn's prompt or in `hide inbox`)
    /// covers the episode of the node's cell now standing.
    Told,
    /// The ring for that episode waits on something the operator lifts
    /// (`delivery::held::HeldFor`), since when it first waited.
    Held {
        reason: crate::delivery::held::HeldFor,
        since_unix_ms: u64,
    },
    /// Not received: the cell waits for the Conductor's next turn or its
    /// ring, or no cell stands to be received (a cancelled mission tells no
    /// one), so nothing can say it was.
    Untold,
}

impl Runtime {
    /// Where Hide's notice about `mission`'s node `node` stands for its
    /// Conductor: told only once what the Conductor saw covers the episode
    /// of the node's cell, held while the doorbell holds the ring for that
    /// exact episode for a reason the operator lifts, untold otherwise,
    /// with no cell standing among them.
    pub(crate) fn conductor_notice(
        &self,
        mission: &crate::missions::Mission,
        node: &str,
        ledger: Option<&Ledger>,
    ) -> ConductorNotice {
        // The cell the Conductor is given is the node's newest wake to it
        // (`status_cells` keeps the newest revision), and its episode the
        // one that wake began with.
        let Some(episode) = mission
            .wakes
            .iter()
            .filter(|wake| wake.node == node && wake.to.is_none())
            .max_by_key(|wake| wake.seq)
            .map(|wake| wake.opened_seq.unwrap_or(wake.seq))
        else {
            return ConductorNotice::Untold;
        };
        let recipient = conductor_recipient(mission, ledger);
        let subject = node_subject(&mission.id, node);
        let seen = self
            .status_cells
            .seen
            .as_ref()
            .or(ledger.map(|ledger| &ledger.status_seen));
        if seen
            .and_then(|seen| seen.get(&recipient)?.get(&subject))
            .is_some_and(|&looked| looked >= episode)
        {
            return ConductorNotice::Told;
        }
        match self
            .delivery_holds
            .notice_held(&recipient, &subject, episode)
        {
            Some((reason, since_unix_ms)) => ConductorNotice::Held {
                reason,
                since_unix_ms,
            },
            None => ConductorNotice::Untold,
        }
    }

    /// Keeps in a doorbell's held notices only the cells still due, by
    /// the rule a ring is due by (`status_rings_due`): the recipient's cell
    /// of that subject stands with the same episode, and that episode is
    /// neither seen nor rung. A pass read its rings before it publishes
    /// them, and a take in between (a prompt pull or `hide inbox`) can have
    /// given the cell and, for a news cell, forgotten it at once: what it
    /// gave never comes back as held. Called only for notices that moved.
    pub(super) fn keep_notices_still_due(
        &mut self,
        notices: &mut BTreeMap<String, crate::delivery::held::NoticeHold>,
    ) {
        if notices.is_empty() {
            return;
        }
        let ledger = self.delivery_ledger.clone().ok();
        let mut standing: BTreeMap<(String, String), u64> = BTreeMap::new();
        for addressed in self.status_cells(ledger.as_deref()) {
            if notices.contains_key(&addressed.recipient) {
                standing.insert(
                    (addressed.recipient, addressed.cell.subject),
                    addressed.cell.episode,
                );
            }
        }
        let Some(seen) = self.status_seen().cloned() else {
            return;
        };
        let rung = &self.status_cells.rung;
        crate::delivery::held::retain_notices(notices, |recipient, subject, episode| {
            standing.get(&(recipient.to_owned(), subject.to_owned())) == Some(&episode)
                && !ring_known(&seen, rung, recipient, subject, episode)
        });
    }
}

/// Adds the caller's changed status cells to a delivery answer: for a
/// prompt, after the letters in its context, in the room the hook's limit
/// leaves (`take` answers none for an agent whose prompt hook carries no
/// context, which then reads them with `hide inbox`); for `hide inbox`, as
/// its `status` list.
pub(crate) fn with_status(
    result: &mut Value,
    inbox: bool,
    take: impl FnOnce(Option<usize>) -> Option<(String, Value)>,
) {
    let Value::Object(fields) = result else {
        return;
    };
    // The hook refuses a context past its limit, letters and all
    // (`hide_agent_hooks::delivery`), so the cells take what is left.
    let used = match fields.get("context") {
        Some(Value::String(context)) => context.len() + 1,
        _ => 0,
    };
    let room = (!inbox).then(|| crate::delivery::HOOK_LIMIT.saturating_sub(used));
    let Some((text, cells)) = take(room) else {
        return;
    };
    if inbox {
        fields.insert("status".to_owned(), cells);
    } else if !text.is_empty()
        && let Some(Value::String(context)) = fields.get_mut("context")
    {
        if !context.is_empty() && !context.ends_with('\n') {
            context.push('\n');
        }
        context.push_str(&text);
    }
}

/// Whether the receiver keyed `to` still lives: a registration not ended,
/// or a pane Hide observes.
fn receiver_live(
    ledger: Option<&Ledger>,
    observations: &std::collections::HashMap<String, super::delivery::Observation>,
    to: &str,
) -> bool {
    match to.strip_prefix("pane:") {
        Some(rest) => rest.split_once(':').is_some_and(|(device, pane)| {
            observations
                .get(pane)
                .is_some_and(|observation| observation.actor.device_id == device)
        }),
        None => ledger.is_some_and(|ledger| {
            ledger
                .agents
                .iter()
                .any(|record| record.id == to && !record.ended)
        }),
    }
}

/// The identity of live registration `agent`.
fn registered_actor(ledger: Option<&Ledger>, agent: &str) -> Option<Actor> {
    ledger?
        .agents
        .iter()
        .find(|record| record.id == agent && !record.ended)
        .map(|record| record.actor.clone())
}

/// A watch whose target went quiet is its observer's cell about that target
/// (`delivery::watch`): standing until the target moves again, updated by
/// the second warning.
fn watch_cells(ledger: &Ledger) -> Vec<Addressed> {
    ledger
        .watches
        .iter()
        .filter(|watch| watch.warning_count > 0 && !watch.parent.code_owned())
        .filter_map(|watch| {
            let first = watch.first_warning_at_unix_ms?;
            let revision = crate::delivery::watch::warned_at(watch)?;
            Some(Addressed {
                recipient: recipient_key(Some(ledger), &watch.parent),
                actor: Some(watch.parent.clone()),
                cell: Cell {
                    subject: child_subject(&watch.target.pane_id),
                    line: crate::delivery::watch::warning_line(watch),
                    news: false,
                    revision,
                    episode: first,
                    mid_turn: false,
                },
            })
        })
        .collect()
}

/// The changed cells as the prompt's context shows them, after the letters.
pub(crate) fn render(cells: &[Cell]) -> String {
    let mut text = String::from(HEADING);
    for cell in cells {
        let mut lines = cell.line.lines();
        if let Some(first) = lines.next() {
            text.push_str("- ");
            text.push_str(first);
            text.push('\n');
        }
        for line in lines {
            text.push_str("  ");
            text.push_str(line);
            text.push('\n');
        }
    }
    text
}
