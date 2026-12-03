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
//! end it sees to the store, which judges it once, in the ledger change that
//! records it on the registration (`coordination::turn_end`): whether the
//! child sent that parent a ringing letter (`Letter::rings`) during the
//! turn. The parent is told the recorded end that was silent. A mission's
//! Conductor, workers and checkers are left out (the mission tells its
//! Conductor), and so is a session with no parent, the operator's own; a
//! program that ended while something it started still runs is told once
//! that work rests too. Each parent hears it its own way: a Hide Bot thread
//! as a Hide line in its conversation that wakes it (`desk/parent.rs`), an
//! agent in a pane as a standing status cell its doorbell rings
//! (`status_cells.rs`).
//!
//! What is owed is the ledger's, so a restart reads it the same. What was
//! told is kept where each parent reads it: the thread's record of the ends
//! it holds, in its file with the line (`thread_store::ThreadEnds`), and the
//! cell's revision (the turn's start) in the ledger's `seen` table. A restart
//! never loses an end owed; it repeats one cell only when it lands between a
//! parent reading the cell and the store saving that it saw it, as for every
//! status cell.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Weak};

use serde_json::json;

use super::Runtime;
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

/// The rows' revisions (`Runtime::published_rows_revisions`) and the ledger
/// a pass read the ends at.
type ReadAt = (Option<(u64, u64)>, Weak<Ledger>);

#[derive(Default)]
pub(in crate::runtime) struct ChildEnds {
    /// Where the ends were last read, so a pass that moved neither the rows
    /// nor the ledger reads nothing.
    read_for: Option<ReadAt>,
    /// The ends the core saw that the store has still to record, by
    /// registration (`Runtime::delivery_child_ends`): a row at rest on its
    /// turn's end, read again each pass, and a pane that went mid-turn,
    /// kept until the ledger holds it.
    seen: BTreeMap<String, TurnEnd>,
    /// The cells about an end posted to pane parents, by subject, so one no
    /// longer owed is taken back.
    posted: BTreeSet<String>,
    /// The ends a full set of cells refused (`status_cells.rs`,
    /// `POSTED_LIMIT`): posted again, alone, once a cell is taken back, so a
    /// full set that does not move reads nothing again.
    refused: Vec<(Actor, ChildEnd)>,
}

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
        SessionEnd::Exited => "exited: its program ended and its pane went",
    };
    let next = if *how == SessionEnd::Exited {
        String::new()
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
    pub(in crate::runtime) fn child_ends(&mut self) -> Vec<(Parent, ChildEnd)> {
        let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone) else {
            return Vec::new();
        };
        self.child_ends
            .seen
            .retain(|id, seen| turn_end::unrecorded(&ledger, id, seen));
        let node = self.node.as_str();
        let rows: HashMap<&str, &SidebarAgentSnapshot> = self
            .reachable_agent_rows()
            .map(|row| (row.pane_id.as_str(), row))
            .collect();
        let row_of = |record: &crate::coordination::AgentRecord| {
            rows.get(record.pane_on(node).as_str())
                .copied()
                .filter(|row| !record.ended && row.lineage_session == record.actor.session)
        };
        let live: HashMap<&str, &crate::coordination::AgentRecord> = ledger
            .agents
            .iter()
            .filter(|record| !record.ended)
            .map(|record| (record.id.as_str(), record))
            .collect();
        // The registrations a live child of theirs still works or asks under.
        let busy: BTreeSet<&str> = live
            .values()
            .filter(|record| {
                row_of(record).is_some_and(|row| !crate::agent_state::turn::rests_on_nothing(row))
            })
            .filter_map(|record| record.parent.as_deref())
            .collect();
        let kept: BTreeSet<&str> = self
            .bot_work_kept()
            .into_iter()
            .filter_map(|work| work.agent_id.as_deref())
            .collect();
        let parties = self.missions.book.parties();
        let mut seen = Vec::new();
        let mut out = Vec::new();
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
            if let Some(row) = row
                && let (Some(end), Some(turn)) = (
                    crate::agent_state::turn::turn_end(row),
                    row.turn.rested_start_unix_ms,
                )
                && record.end.is_none_or(|recorded| recorded.turn < turn)
            {
                seen.push((
                    record.id.clone(),
                    TurnEnd {
                        turn,
                        end,
                        at: row.changed_at_unix_ms.unwrap_or(turn),
                        spoke: false,
                    },
                ));
            }
            let Some(end) = record.end.filter(|end| !end.spoke) else {
                continue;
            };
            if end.end == SessionEnd::Exited && busy.contains(record.id.as_str()) {
                continue;
            }
            if matches!(parent, Parent::Agent(_)) {
                // Still at rest on that turn, which a restart may read as
                // starting at the session's earlier request; a later turn
                // takes the cell back.
                let stands = match row {
                    Some(row) => {
                        row.turn
                            .rested_start_unix_ms
                            .is_some_and(|start| start <= end.turn)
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
                    name: row.map_or_else(
                        || {
                            record
                                .name
                                .clone()
                                .unwrap_or_else(|| record.actor.name.clone())
                        },
                        |row| row.identity_label.clone(),
                    ),
                    end: end.end,
                    turn: end.turn,
                    at_ms: end.at.max(end.turn),
                },
            ));
        }
        for (id, end) in seen {
            self.child_saw(id, end);
        }
        out
    }

    /// The store is to record `end` on registration `id`, unless an end of
    /// a later turn waits already.
    fn child_saw(&mut self, id: String, end: TurnEnd) {
        let seen = self.child_ends.seen.entry(id).or_insert(end);
        if seen.turn < end.turn {
            *seen = end;
        }
    }

    /// Registration `id`'s pane went: when its row, as the rows stand, still
    /// worked on nothing it asks (`turn::exited_mid_turn`), its program ended
    /// mid-turn, which the store records as its end.
    pub(in crate::runtime) fn child_exited(&mut self, ledger: &Ledger, id: &str) {
        let Some(record) = ledger
            .agents
            .iter()
            .find(|record| record.id == id && record.parent.is_some())
        else {
            return;
        };
        let Some(turn) = self
            .agent_row(&record.pane_on(self.node.as_str()))
            .filter(|row| row.lineage_session == record.actor.session)
            .filter(|row| crate::agent_state::turn::exited_mid_turn(row))
            .and_then(|row| {
                row.turn
                    .started_at_unix_ms
                    .or(row.turn.rested_start_unix_ms)
            })
        else {
            return;
        };
        let end = TurnEnd {
            turn,
            end: SessionEnd::Exited,
            at: crate::observed::now_unix_ms(),
            spoke: false,
        };
        if turn_end::unrecorded(ledger, id, &end) {
            self.child_saw(id.to_owned(), end);
        }
    }

    /// The ends the store has still to record (`coordination::turn_end`).
    pub(crate) fn delivery_child_ends(&self) -> BTreeMap<String, TurnEnd> {
        self.child_ends.seen.clone()
    }

    /// Tells each parent the ends it is owed, read again only when the rows
    /// or the ledger moved since the last pass: a Hide Bot thread through its
    /// parent seat, an agent in a pane as its cell about the child, taken back
    /// once the end is no longer owed (the child moved, wrote, or left).
    /// Run on the coordinator's tick; a pass that moved nothing compares two
    /// revisions and a pointer.
    pub(crate) fn drive_child_ends(&mut self) {
        let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone) else {
            return;
        };
        let rows = self.published_rows_revisions();
        let same = self
            .child_ends
            .read_for
            .as_ref()
            .is_some_and(|(read, was)| {
                rows.is_some()
                    && *read == rows
                    && was.upgrade().is_some_and(|was| Arc::ptr_eq(&was, &ledger))
            });
        if same {
            if !self.child_ends.seen.is_empty() {
                // Recorded, or no longer the store's to record: the store
                // does not look again.
                self.child_ends
                    .seen
                    .retain(|id, seen| turn_end::unrecorded(&ledger, id, seen));
            }
            if !self.child_ends.refused.is_empty() && self.status_room() {
                let refused = std::mem::take(&mut self.child_ends.refused);
                for (actor, end) in refused {
                    self.post_end(&actor, &end, true);
                }
            }
            return;
        }
        self.child_ends.read_for = Some((rows, Arc::downgrade(&ledger)));
        let ended = self.child_ends();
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
    /// The cell's revision is the turn's start, so the ledger's record of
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
