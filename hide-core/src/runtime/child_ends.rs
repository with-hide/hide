//! A delegated child that ends its turn without a word to its parent: the
//! parent is told at once, once per turn (operator decision 2026-12-03;
//! `docs/delivery/notices-persistence-watch.md`, A child that ends without a
//! word). Before, its parent learned it only from the watch's quiet warning
//! twenty minutes later, so a Hide Bot thread that promised the session's
//! result stayed silent.
//!
//! The one decision is here ([`Runtime::child_ends`]), read from facts Hide
//! already records, with no duty for any agent: the child's own turn
//! (`agent_state::turn::turn_end`: finished or stopped, nothing under it
//! still running, asking nothing) or its program ending mid-turn (its pane
//! went, or the operator closed it, while it worked and asked nothing), and
//! its registration's parent in the coordination ledger. The core hands each
//! end it sees to the store, which records it on the registration with
//! whether the child spoke that turn (`coordination::turn_end`, from the
//! registration's own record of its last ringing letter to that parent,
//! `AgentRecord::said_at`). The parent is told the recorded end that was
//! silent, once nothing below the child in the lineage still works. A
//! mission's Conductor, workers and checkers are left out (the mission tells
//! its Conductor), and so is a session with no parent, the operator's own.
//! Each parent hears it its own way: a Hide Bot thread as a Hide line in its
//! conversation that wakes it (`desk/parent.rs`), an agent in a pane as a
//! standing status cell its doorbell rings (`status_cells.rs`).
//!
//! What is owed is the ledger's, so a restart reads it the same. What was
//! told is kept where each parent reads it: the thread's index line's record
//! of its ends (`thread_store::ThreadEnds`), and the cell's revision (the
//! core's turn number) in the ledger's `seen` table. A restart never loses an end
//! owed; it can give one cell once more when it lands after the bell was
//! typed and before the store saved that the parent saw the cell, as for
//! every status cell.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Weak};

use serde_json::json;

use super::Runtime;
use crate::agent_state::agent_turn::TurnCheckpoint;
use crate::coordination::turn_end::{self, TurnEnd};
use crate::delivery::Actor;
use crate::delivery::ledger::Ledger;
pub(in crate::runtime) use crate::desk::thread_store::ChildEnd;
use crate::model::{SessionEnd, SidebarAgentSnapshot};

/// The parent an end is told to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::runtime) enum Parent {
    /// A Hide Bot thread, by its number.
    Thread(u64),
    /// An agent in a pane, by its registration's identity.
    Agent(Actor),
}

#[derive(Default)]
pub(in crate::runtime) struct ChildEnds {
    /// The rows (`Runtime::reachable_agent_rows`), the machines' pane reads
    /// (`panes_read`) and the ledger the ends were last read at, so a pass
    /// that moved none reads nothing. The rows are the core's own as it
    /// applies them, compared as the snapshot's sections are, never the last
    /// snapshot a window took: with no window open an end is still seen.
    /// While nothing moves, a tick walks the rows once with no copy: this
    /// machine's agents and its connected devices', each at most the panes
    /// its engine holds.
    rows: Vec<SidebarAgentSnapshot>,
    read_for: Option<Weak<Ledger>>,
    panes_seen: u64,
    /// Earliest expiry of a report whose turn a session read could clarify.
    recheck_at: Option<u64>,
    /// Moves with every read of a machine that changed its panes
    /// (`Runtime::observe_registration_panes`) or the agents in them
    /// (`Runtime::observe_delivery`).
    pub(in crate::runtime) panes_read: u64,
    /// The ends the core saw that the store has still to record, by
    /// registration and turn (`Runtime::delivery_child_ends`): a row at rest
    /// on its turn's end and a pane that went mid-turn, each kept until the
    /// ledger holds it or a later end, so a session's next end never takes
    /// the place of one its parent was not told yet. At most
    /// [`SEEN_LIMIT`]: past it the oldest goes, logged.
    seen: BTreeMap<(String, u64), TurnEnd>,
    checkpoints: BTreeMap<String, TurnCheckpoint>,
    /// A registration that this core saw in this pane before its observation
    /// changed or disappeared. Pruned with the ledger and bound by its cap.
    observed: HashMap<String, SeenAgent>,
    /// A registration whose agent left its pane mid-turn, with that exit as
    /// the rows stood before it left: the end its parent hears once the
    /// engine finds the pane its shell alone, by when the row is long gone.
    /// Replaced by its agent's next departure, pruned with the ledger.
    departed: HashMap<String, TurnEnd>,
    /// The cells about an end posted to pane parents, by subject, so one no
    /// longer owed is taken back.
    posted: BTreeSet<String>,
    /// The ends a full set of cells refused (`status_cells.rs`,
    /// `POSTED_LIMIT`): posted again, alone, once a cell is taken back, so a
    /// full set that does not move reads nothing again.
    refused: Vec<(Actor, ChildEnd)>,
}

struct SeenAgent {
    actor: Actor,
    raw_pane: String,
    left: bool,
}

impl ChildEnds {
    pub(super) fn remember_agent(
        &mut self,
        ledger: Option<&Ledger>,
        observation: &super::delivery::Observation,
    ) {
        let actor = &observation.actor;
        if observation.observed_at_unix_ms != 0
            && actor.session.is_some()
            && let Some(id) =
                ledger.and_then(|ledger| crate::coordination::registered_id(ledger, actor))
        {
            self.observed.insert(
                id,
                SeenAgent {
                    actor: actor.clone(),
                    raw_pane: observation.raw_pane_id.clone(),
                    left: false,
                },
            );
        }
    }

    /// Whether this core saw `record`'s own agent in its pane and then saw
    /// it leave (`remember_agent`): what a pane read as its shell alone is
    /// known to follow, so its registration may end there.
    pub(super) fn saw_leave(&self, record: &crate::coordination::AgentRecord) -> bool {
        self.observed.get(&record.id).is_some_and(|seen| {
            seen.raw_pane == record.pane && seen.actor.same_identity(&record.actor)
        })
    }

    pub(super) fn read_departures(
        &mut self,
        device: &str,
        payload: &crate::sidebar::SessionSnapshotPayload,
    ) {
        let mut seen = self
            .observed
            .values_mut()
            .filter(|seen| seen.actor.device_id == device)
            .peekable();
        if seen.peek().is_none() {
            return;
        }
        // Inspect the raw agents, including agents without a delivery
        // observation. An unnamed or stale agent could still be the one seen.
        let agents: HashMap<_, _> = payload
            .agents
            .iter()
            .filter_map(|agent| Some((agent.pane_id.as_deref().or(agent.id.as_deref())?, agent)))
            .collect();
        // The engine's one reading of a pane its agent left: its shell alone,
        // the agent's process gone (`ProjectedPane::runs_no_agent`), never a
        // job the shell stopped, which still runs there.
        let shells: BTreeSet<_> = payload
            .panes
            .iter()
            .filter(|pane| pane.runs_no_agent)
            .map(|pane| pane.pane_id.as_str())
            .collect();
        for seen in seen {
            let left = match agents.get(seen.raw_pane.as_str()) {
                Some(agent) => {
                    !agent.telemetry_stale
                        && agent
                            .lineage_session
                            .as_ref()
                            .is_some_and(|session| Some(session) != seen.actor.session.as_ref())
                }
                None => shells.contains(seen.raw_pane.as_str()),
            };
            if seen.left != left {
                seen.left = left;
                self.panes_read += 1;
            }
        }
    }
}

/// The ends the core keeps for the store to record ([`ChildEnds::seen`]):
/// one a registration, as many as the ledger holds
/// (`coordination::AGENT_LIMIT`); the store records each within a
/// pass of its upkeep, so more wait only while it refuses to save, and then
/// a session's older end goes before another session's.
const SEEN_LIMIT: usize = crate::coordination::AGENT_LIMIT;
/// Give the session reader its usual follow-up to place an early report.
/// After that the report counts if the request is still unknown.
pub(super) const REPORT_READ_WAIT_MS: u64 =
    crate::labels::worker::FOLLOW_UP_READ.as_millis() as u64;

/// The subject of a pane parent's cell about the end of its child in `pane`.
pub(crate) fn end_subject(pane: &str) -> String {
    format!("end:{pane}")
}

/// What a parent reads of `end`, a pane parent in its cell and a Hide Bot
/// thread with its next turn: the first line the conversation draws as the
/// end's line (`hide_session::bell_line::end_notice`), then what happened
/// and what it may do next.
pub(in crate::runtime) fn end_note(end: &ChildEnd) -> String {
    let ChildEnd {
        agent_id,
        pane_id,
        name,
        end: how,
        ..
    } = end;
    let first = hide_session::bell_line::end_notice(name, how.reason());
    let what = match how {
        SessionEnd::Done => "ended its turn",
        SessionEnd::Interrupted => "stopped: its turn was interrupted",
        SessionEnd::Error => "stopped on an error from its provider",
        SessionEnd::Limit => "stopped at its account's usage limit",
        SessionEnd::Exited => "exited: its program ended",
    };
    let next = if *how == SessionEnd::Exited {
        format!(
            " Its pane went, or stays as a shell, where `hide pane read {pane_id}` shows what \
             it left."
        )
    } else {
        format!(
            " Read its screen with `hide pane read {pane_id}`, then send it the next step with \
             `hide letter send {agent_id}`, or end it with `hide agent end {agent_id}` once its \
             work is done."
        )
    };
    format!("{first}\n{name} {what} without a report or a question to you.{next}")
}

impl Runtime {
    /// Every end owed now, with the parent it is owed to: each delegated
    /// child's last end its store recorded silent (`AgentRecord::end`),
    /// whose parent lives and is a Hide Bot thread that keeps it or an agent
    /// in a pane; to a pane parent while the child still rests on it or its
    /// program is gone. A program that ended while a child of its own still
    /// works is owed once that child rests. None for a mission's own. On the
    /// way it hands the store each end at rest the record does not hold yet.
    fn child_ends(&mut self, now: u64) -> Vec<(Parent, ChildEnd)> {
        let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone) else {
            return Vec::new();
        };
        self.child_ends
            .seen
            .retain(|(id, _), seen| turn_end::unrecorded(&ledger, id, seen));
        let node = self.node.as_str();
        let live: HashMap<&str, &crate::coordination::AgentRecord> = ledger
            .agents
            .iter()
            .filter(|record| !record.ended)
            .map(|record| (record.id.as_str(), record))
            .collect();
        // The registrations with work still going on under them, through the
        // lineage, an ended registration in the middle included: each live
        // one whose row works or asks, or that has no row while nothing says
        // its pane went, marks every registration above it.
        let by_id: HashMap<&str, &crate::coordination::AgentRecord> = ledger
            .agents
            .iter()
            .map(|record| (record.id.as_str(), record))
            .collect();
        self.child_ends.observed.retain(|id, seen| {
            live.get(id.as_str())
                .is_some_and(|record| record.actor.same_identity(&seen.actor))
        });
        self.child_ends
            .departed
            .retain(|id, _| live.contains_key(id.as_str()));
        let rows: HashMap<&str, &SidebarAgentSnapshot> = self
            .reachable_agent_rows()
            .map(|row| (row.pane_id.as_str(), row))
            .collect();
        let row_of = |record: &crate::coordination::AgentRecord| {
            let pane = record.pane_on(node);
            rows.get(pane.as_str())
                .copied()
                .filter(|row| runs_in(record, &pane, row))
        };
        let mut busy: BTreeSet<&str> = BTreeSet::new();
        // A tool's or a thread's registration has no row and runs nothing.
        for record in live.values().filter(|record| {
            !record.actor.code_owned() && record.actor.desk_thread_number().is_none()
        }) {
            let at_work = match row_of(record) {
                Some(row) => !crate::agent_state::turn::rests_on_nothing(row),
                None => self.may_work_unseen(record),
            };
            if !at_work {
                continue;
            }
            let mut above = record.parent.as_deref();
            while let Some(id) = above
                && busy.insert(id)
            {
                above = by_id.get(id).and_then(|record| record.parent.as_deref());
            }
        }
        let kept: BTreeSet<&str> = self
            .bot_work_kept()
            .into_iter()
            .filter_map(|work| work.agent_id.as_deref())
            .collect();
        let parties = self.missions.book.parties();
        // Read once a pass, and only when an end may be seen.
        let mut awaiting: Option<BTreeSet<&str>> = None;
        let mut seen = Vec::new();
        let mut out = Vec::new();
        let mut checkpoints = BTreeMap::new();
        let mut recheck_at = None;
        for record in &ledger.agents {
            let Some(parent) = record.parent.as_deref().and_then(|id| live.get(id)) else {
                continue;
            };
            let parent = match parent.actor.desk_thread_number() {
                // A live session is the thread's while it keeps it; one that
                // ended is while the thread is there and Hide Bot is on.
                Some(thread)
                    if kept.contains(record.id.as_str())
                        || (record.ended && self.desk_thread_hears(thread)) =>
                {
                    Parent::Thread(thread)
                }
                Some(_) => continue,
                None if parent.actor.code_owned() => continue,
                None => Parent::Agent(parent.actor.clone()),
            };
            if parties.include(&record.id, &record.actor) {
                continue;
            }
            let row = row_of(record);
            if let Some(row) = row {
                let mut checkpoint = self.turns.checkpoint(row);
                if row.turn.number != 0
                    && record.end.is_none_or(|end| end.turn < row.turn.number)
                    && let Some(how) = crate::agent_state::turn::turn_end(row)
                    && let Some(began_at) = checkpoint
                        .and_then(|turn| turn.started_at)
                        .or(row.turn.rested_start_unix_ms)
                    && !awaiting
                        .get_or_insert_with(|| crate::delivery::typed::awaiting_record(&ledger))
                        .contains(record.id.as_str())
                {
                    let rested_at = checkpoint.and_then(|turn| turn.rested_at);
                    let report =
                        turn_report(record, row.turn.number, checkpoint.as_ref(), began_at);
                    let deadline = report
                        .unresolved
                        .and(rested_at)
                        .map(|at| at.saturating_add(REPORT_READ_WAIT_MS))
                        .filter(|deadline| now < *deadline);
                    if let Some(deadline) = deadline {
                        recheck_at = Some(recheck_at.map_or(deadline, |at: u64| at.min(deadline)));
                        if let Some(turn) = checkpoint.as_mut() {
                            turn.report_at_rest = report.said_at;
                        }
                    } else {
                        seen.push((
                            record.id.clone(),
                            TurnEnd {
                                turn: row.turn.number,
                                began_at: Some(report.cutoff(began_at)),
                                end: how,
                                at: rested_at.unwrap_or(now),
                                spoke: report.spoke_at(began_at).is_some(),
                            },
                        ));
                    }
                }
                if let Some(checkpoint) = checkpoint.filter(|turn| Some(*turn) != record.child_turn)
                {
                    checkpoints.insert(record.id.clone(), checkpoint);
                }
            }
            let Some(end) = record.end.filter(|end| !end.spoke) else {
                continue;
            };
            if busy.contains(record.id.as_str()) {
                continue;
            }
            if matches!(parent, Parent::Agent(_)) {
                let stands = match row {
                    Some(row) => {
                        row.turn.number == end.turn
                            && crate::agent_state::turn::rests_on_nothing(row)
                    }
                    None => end.end == SessionEnd::Exited,
                };
                if !stands {
                    continue;
                }
            }
            out.push((
                parent,
                ChildEnd {
                    agent_id: record.id.clone(),
                    pane_id: record.pane_on(node),
                    name: row
                        .map(|row| row.identity_label.as_str())
                        .filter(|name| crate::delivery::valid_key(name))
                        .or(record.name.as_deref())
                        .unwrap_or(&record.actor.name)
                        .to_owned(),
                    end: end.end,
                    turn: end.turn,
                    at_ms: end.at,
                    to_draw: false,
                },
            ));
        }
        self.child_ends.checkpoints = checkpoints;
        self.child_ends.recheck_at = recheck_at;
        for (id, end) in seen {
            self.child_saw(id, end);
        }
        out
    }

    /// Whether the delegated session in `row` rests on a turn that already
    /// reached its parent, so a question Hide reads from that turn's words
    /// (Hide AI's end question, the session's record asks) wakes the parent
    /// no more: the core judged the turn's end, which the parent hears by the
    /// turn's own ringing letter or else by Hide's end line
    /// ([`Runtime::child_ends`]), or the turn's letter reached the parent
    /// while a question standing on the row keeps the end from being judged
    /// (`agent_state::turn::turn_end`), counted as that judging counts it
    /// ([`turn_report`]). Thread 13 of 2026-12-04 was woken a second time by
    /// such a question after its session's report. A turn still going on
    /// reached no parent: a prompt the agent shows makes its turn
    /// `TurnPhase::Asking` (`agent_state::agent_turn::own_phase`), so a
    /// blocked child is always news, whenever the block came.
    pub(in crate::runtime) fn child_told_with_turn(&self, row: &SidebarAgentSnapshot) -> bool {
        if row.turn.phase != crate::model::TurnPhase::Resting || row.turn.number == 0 {
            return false;
        }
        let Ok(ledger) = self.delivery_ledger.as_ref() else {
            return false;
        };
        let node = self.node.as_str();
        let Some(record) = ledger
            .agents
            .iter()
            .find(|record| record.parent.is_some() && runs_in(record, &record.pane_on(node), row))
        else {
            return false;
        };
        let turn = row.turn.number;
        if record.end.is_some_and(|end| end.turn == turn)
            || self
                .child_ends
                .seen
                .contains_key(&(record.id.clone(), turn))
        {
            return true;
        }
        let checkpoint = self.turns.checkpoint(row);
        let Some(began_at) = checkpoint
            .and_then(|turn| turn.started_at)
            .or(row.turn.rested_start_unix_ms)
        else {
            return false;
        };
        turn_report(record, turn, checkpoint.as_ref(), began_at)
            .spoke_at(began_at)
            .is_some()
    }

    /// The store is to record `end` on registration `id`.
    fn child_saw(&mut self, id: String, end: TurnEnd) {
        let seen = &mut self.child_ends.seen;
        seen.entry((id, end.turn)).or_insert(end);
        if seen.len() > SEEN_LIMIT
            && let Some(oldest) = seen
                .keys()
                .zip(seen.keys().skip(1))
                .find(|(older, newer)| older.0 == newer.0)
                .map(|(older, _)| older)
                .or_else(|| seen.keys().min_by_key(|(_, turn)| *turn))
                .cloned()
        {
            seen.remove(&oldest);
            crate::diagnostic!(json!({
                "component": "delivery", "kind": "child_end.seen_dropped",
                "agent_id": oldest.0, "turn": oldest.1, "cap": SEEN_LIMIT,
            }));
        }
    }

    /// Registration `id`'s pane went, or its agent's program ended in it:
    /// when its row worked on nothing it asks (`turn::exited_mid_turn`), as
    /// the rows stood when its agent left the pane or stand now, its program
    /// ended mid-turn, which the store records as its end.
    pub(in crate::runtime) fn child_exited(&mut self, ledger: &Ledger, id: &str) {
        let end = self
            .child_ends
            .departed
            .remove(id)
            .or_else(|| self.exit_end(ledger, id));
        if let Some(end) = end
            && turn_end::unrecorded(ledger, id, &end)
        {
            self.child_saw(id.to_owned(), end);
        }
    }

    /// Registration `id`'s agent left its pane, which stays: its exit, if
    /// its row worked as the rows stand, is kept until the engine says
    /// whether it ended or was stopped there (`Runtime::child_exited`, on
    /// `coordination::PaneGone::AgentExited`).
    pub(in crate::runtime) fn child_departed(&mut self, ledger: &Ledger, id: &str) {
        match self.exit_end(ledger, id) {
            Some(end) => {
                self.child_ends.departed.insert(id.to_owned(), end);
            }
            None => {
                self.child_ends.departed.remove(id);
            }
        }
    }

    /// The exit of delegated registration `id`, as its row stands: an end
    /// mid-turn when the row still works and asks nothing.
    fn exit_end(&self, ledger: &Ledger, id: &str) -> Option<TurnEnd> {
        let record = ledger
            .agents
            .iter()
            .find(|record| record.id == id && record.parent.is_some())?;
        let row = self
            .agent_row(&record.pane_on(self.node.as_str()))
            .filter(|row| row.lineage_session == record.actor.session)
            .filter(|row| row.turn.number != 0 && crate::agent_state::turn::exited_mid_turn(row))?;
        let began_at = self
            .turns
            .checkpoint(row)
            .and_then(|turn| turn.started_at)
            .or(row.turn.started_at_unix_ms)
            .or(row.turn.rested_start_unix_ms);
        Some(TurnEnd {
            turn: row.turn.number,
            began_at,
            end: SessionEnd::Exited,
            at: crate::observed::now_unix_ms(),
            spoke: turn_end::spoke(record, began_at),
        })
    }

    /// A missing row proves nothing until a valid pane read shows the
    /// pane gone or that a session this core saw there has left it.
    fn may_work_unseen(&self, record: &crate::coordination::AgentRecord) -> bool {
        let device = &record.actor.device_id;
        if device != self.node.as_str()
            && !self
                .snapshot
                .status
                .remote
                .iter()
                .any(|remote| remote.target_id == *device && remote.state == "connected")
        {
            return true;
        }
        let Some(read) = self.delivery_panes.get(device).filter(|read| {
            self.delivery_connected.contains(device)
                && read
                    .host_scope
                    .as_ref()
                    .is_none_or(|scope| *scope == record.host_scope)
        }) else {
            return true;
        };
        let Some(panes) = &read.panes else {
            return true;
        };
        let seen = self.child_ends.observed.get(&record.id);
        if !panes.contains(&record.pane) {
            return seen.is_none() && !self.registrations_gone.contains_key(&record.id);
        }
        !seen.is_some_and(|seen| seen.left)
    }

    pub(crate) fn delivery_turn_checkpoints(&self) -> BTreeMap<String, TurnCheckpoint> {
        self.child_ends.checkpoints.clone()
    }

    /// The ends the store records next (`coordination::turn_end`): each
    /// registration's earliest waiting one, so the pass that follows tells it
    /// before a later end of the same session takes its place in the record.
    pub(crate) fn delivery_child_ends(&self) -> BTreeMap<String, TurnEnd> {
        let mut next = BTreeMap::new();
        for ((id, _), end) in &self.child_ends.seen {
            next.entry(id.clone()).or_insert(*end);
        }
        next
    }

    /// Tells each parent the ends it is owed, read again only when the rows
    /// or the ledger moved since the last pass: a Hide Bot thread through its
    /// parent seat, an agent in a pane as its cell about the child, taken back
    /// once the end is no longer owed (the child moved, wrote, or left).
    /// Run on the coordinator's tick; a pass that moved nothing compares the
    /// rows with the ones it last read (no copy unless they moved) and a
    /// pointer.
    pub(crate) fn drive_child_ends(&mut self, now: u64) {
        let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone) else {
            return;
        };
        let rows_moved = !self.reachable_agent_rows().eq(self.child_ends.rows.iter());
        let same = !rows_moved
            && self.child_ends.panes_seen == self.child_ends.panes_read
            && self.child_ends.recheck_at.is_none_or(|at| now < at)
            && self
                .child_ends
                .read_for
                .as_ref()
                .and_then(Weak::upgrade)
                .is_some_and(|was| Arc::ptr_eq(&was, &ledger));
        if same {
            // As many refused cells as there is room for now, oldest first.
            let room = self.status_room().min(self.child_ends.refused.len());
            let retry: Vec<(Actor, ChildEnd)> = self.child_ends.refused.drain(..room).collect();
            for (actor, end) in retry {
                self.post_end(&actor, &end, true);
            }
            return;
        }
        if rows_moved {
            self.child_ends.rows = self.reachable_agent_rows().cloned().collect();
        }
        self.child_ends.panes_seen = self.child_ends.panes_read;
        let ledger_moved = !self
            .child_ends
            .read_for
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|was| Arc::ptr_eq(&was, &ledger));
        if ledger_moved {
            self.desk_prune_told(&ledger);
        }
        self.child_ends.read_for = Some(Arc::downgrade(&ledger));
        let ended = self.child_ends(now);
        self.tell_threads(&ended);
        self.tell_panes(&ended);
    }

    /// Hands each Hide Bot thread the ends it is owed (`desk/parent.rs`).
    fn tell_threads(&mut self, ended: &[(Parent, ChildEnd)]) {
        let mut threads: BTreeMap<u64, Vec<ChildEnd>> = BTreeMap::new();
        for (parent, end) in ended {
            if let Parent::Thread(thread) = parent {
                threads.entry(*thread).or_default().push(end.clone());
            }
        }
        self.desk_note_session_ends(threads);
    }

    /// Posts each pane parent its cell about an end it is owed, standing
    /// while the child rests on it, and takes back the ones no longer owed.
    /// The cell's revision is the turn number, so the ledger's record of
    /// what the parent saw keeps a restart from giving it again.
    /// The cells no longer owed go first, so their room is free for the new.
    fn tell_panes(&mut self, ended: &[(Parent, ChildEnd)]) {
        let owed: Vec<(&Actor, &ChildEnd)> = ended
            .iter()
            .filter_map(|(parent, end)| match parent {
                Parent::Agent(actor) => Some((actor, end)),
                Parent::Thread(_) => None,
            })
            .collect();
        let posted: BTreeSet<String> = owed
            .iter()
            .map(|(_, end)| end_subject(&end.pane_id))
            .collect();
        let before = std::mem::replace(&mut self.child_ends.posted, posted.clone());
        for subject in before.difference(&posted) {
            self.retract_standing_status(subject);
        }
        let refused = std::mem::take(&mut self.child_ends.refused);
        for (actor, end) in owed {
            let subject = end_subject(&end.pane_id);
            let fresh = !before.contains(&subject)
                || refused.iter().any(|(_, was)| was.pane_id == end.pane_id);
            self.post_end(actor, end, fresh);
        }
    }

    /// Posts `actor` its cell about `end`, logging it when `fresh`; one a
    /// full set refused waits in `refused` for room.
    fn post_end(&mut self, actor: &Actor, end: &ChildEnd, fresh: bool) {
        let subject = end_subject(&end.pane_id);
        match self.post_status(actor, subject, end_note(end), false, end.turn) {
            Ok(()) if fresh => crate::diagnostic!(json!({
                "component": "delivery", "kind": "child_end.told",
                "agent_id": end.agent_id, "pane_id": end.pane_id,
                "parent_pane_id": actor.pane_id, "end": end.end,
            })),
            Ok(()) => {}
            Err(_) => self.child_ends.refused.push((actor.clone(), end.clone())),
        }
    }
}

/// Whether `row`, the row of pane `pane`, is live registration `record`'s:
/// the pane it runs in on this machine, in the session it registered.
fn runs_in(
    record: &crate::coordination::AgentRecord,
    pane: &str,
    row: &SidebarAgentSnapshot,
) -> bool {
    !record.ended && row.pane_id == pane && row.lineage_session == record.actor.session
}

/// A child's last ringing letter to its parent as the turn it rests on
/// counts it: the one rule the end's judging ([`Runtime::child_ends`]) and
/// [`Runtime::child_told_with_turn`] both read.
struct TurnReport {
    /// The letter's moment: the report seen when the end began waiting for
    /// its native request, kept while that read is owed since a later report
    /// can belong to new work, else the registration's last one.
    said_at: Option<u64>,
    /// A report sent after the previous rest but before the core saw this
    /// turn begin, while the turn's request is unread: it may be this turn's.
    unresolved: Option<u64>,
}

impl TurnReport {
    /// From when a letter is this turn's.
    fn cutoff(&self, began_at: u64) -> u64 {
        self.unresolved.unwrap_or(began_at)
    }

    /// When the turn's letter reached the parent, if one did.
    fn spoke_at(&self, began_at: u64) -> Option<u64> {
        self.said_at.filter(|said| *said >= self.cutoff(began_at))
    }
}

/// Registration `record`'s report in its turn `turn`, which the core saw
/// begin at `began_at`.
fn turn_report(
    record: &crate::coordination::AgentRecord,
    turn: u64,
    checkpoint: Option<&TurnCheckpoint>,
    began_at: u64,
) -> TurnReport {
    let said_at = record
        .child_turn
        .filter(|child| child.number == turn)
        .and_then(|child| child.report_at_rest)
        .or(record.said_at);
    let unresolved = checkpoint
        .filter(|turn| turn.request.is_none())
        .zip(said_at)
        .filter(|(turn, said)| {
            *said < began_at
                && turn
                    .previous_rest
                    .max(record.end.map(|end| end.at))
                    .is_none_or(|previous| previous < *said)
        })
        .map(|(_, said)| said);
    TurnReport {
        said_at,
        unresolved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(turn: u64) -> TurnEnd {
        TurnEnd {
            turn,
            began_at: Some(turn),
            end: SessionEnd::Done,
            at: turn,
            spoke: false,
        }
    }

    /// Review round 4 (O2): the ends waiting for the store stay within one a
    /// registration of the ledger's; past it a session's older end goes
    /// before another session's, so an exit no row can give again stays.
    #[test]
    fn past_the_cap_a_sessions_older_end_goes_before_another_sessions() {
        let mut runtime = crate::runtime::tests::runtime();
        for at in 0..SEEN_LIMIT as u64 {
            runtime.child_saw(format!("agent-{at}"), end(1_000 + at));
        }
        runtime.child_saw("agent-7".into(), end(9_000));
        let waiting = runtime.delivery_child_ends();
        assert_eq!(runtime.child_ends.seen.len(), SEEN_LIMIT);
        assert_eq!(waiting.len(), SEEN_LIMIT, "every session keeps one");
        assert_eq!(waiting["agent-7"].turn, 9_000, "its older end went");
        assert_eq!(waiting["agent-0"].turn, 1_000);
    }
}
