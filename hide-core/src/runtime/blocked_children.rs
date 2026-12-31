//! A delegated child held at a blocked prompt (an approval, a selection, a
//! question its runtime asks in its own pane): its parent hears at once, and
//! its lineage root is raised only once the block has lasted the grace
//! (`escalation::CHILD_BLOCKED_GRACE_MS`), so the parent handles what it can
//! and the operator gets what it cannot (docs/delivery.md, A blocked child).
//!
//! The block's start is the core's own reading: the session projection pass
//! that first reads the row blocked, whatever made it blocked (the hook's
//! wait, the session's question, the engine's prompt). The block ends when the
//! core reads the row settled and not blocked, blocked on another ask, another
//! known session in its pane, or the pane gone. A row still being restored (sequence 0, an unknown
//! activity, no session named yet) and a disconnected device's last row keep
//! it, so a device that reconnects keeps the same block, deadline and note.
//! It is memory only: a restart of the core starts the grace again and may
//! send the parent one more note, a known limit.
//!
//! "Once" is the note's intent, `child-blocked:<pane>:<start>`: the ledger
//! takes one letter per sender and intent, so a send repeated converges on
//! the first. Nothing is retried: a parent that cannot be addressed, or a
//! note that cannot go, leaves the grace running, and the operator gets the
//! child when it ends.

use std::collections::{BTreeMap, HashSet};

use serde_json::json;

use super::Runtime;
use super::delivery::Observation;
use crate::agent_state::escalation::CHILD_BLOCKED_GRACE_MS;
use crate::model::SidebarAgentSnapshot;

/// The Hide role that tells a parent its child is blocked.
pub(crate) const BLOCKED_ROLE: &str = "blocked";

#[derive(Default)]
pub(in crate::runtime) struct BlockedChildren {
    /// Each delegated child's block, by pane, while it lasts. Bounded by the
    /// session rows: a pane that leaves them takes its block with it.
    starts: BTreeMap<String, Start>,
    /// The notes the last pass found owed, by pane, until the tick takes them.
    owed: BTreeMap<String, Owed>,
    /// The block each pane's parent was told of, by its note's key, while
    /// that block lasts.
    told: BTreeMap<String, String>,
    /// The panes whose block ended since the last tick, whose parent's
    /// cell goes (`drive_blocked_notes`).
    ended: Vec<String>,
}

struct Start {
    /// The session the block was read in; `None` until the row names one.
    session: Option<String>,
    /// The ask the child's turn stands in (`agent_turn::stands_since`), which
    /// another ask differs in; `None` on a row no core laid a turn on.
    ask: Option<u64>,
    since: u64,
}

struct Owed {
    key: String,
    /// The block as the engine dated it: the moment the child last changed
    /// state, which a restart keeps (`labels::store`), else when this core
    /// first read the block. The parent's cell's revision.
    fact: u64,
    parent: String,
    /// The parent session the child's lineage was written for.
    parent_session: Option<String>,
    /// The row's title, for a child Hide does not observe by a registration.
    label: String,
}

impl BlockedChildren {
    /// Follows each row's block at `at`, this machine's and every device's
    /// rows in one pass, and lays a blocked delegated child's start on its
    /// row, and a mission worker's standing as its own root
    /// (`mission_workers`), whose block its mission raises after the same
    /// grace; then finds the notes owed, which only a child with a parent
    /// is. Memory only, under the runtime lock.
    pub(in crate::runtime) fn observe(
        &mut self,
        rows: &mut [SidebarAgentSnapshot],
        at: u64,
        mission_workers: &HashSet<String>,
    ) {
        for row in rows.iter_mut() {
            row.blocked_since_unix_ms = None;
            // Another session the pane names is another agent; its block, if
            // any, starts now. A session not named yet is no other session.
            // Nor is a block the same whose turn stands in another ask: the
            // first was answered and no pass read the child at work between.
            let ask = crate::agent_state::agent_turn::stands_since(row).filter(|_| row.blocked);
            let moved = |was: Option<u64>| was.is_some() && ask.is_some() && was != ask;
            if let Some(start) = self.starts.get(&row.pane_id)
                && (moved(start.ask)
                    || matches!((&start.session, &row.lineage_session),
                        (Some(was), Some(now)) if was != now))
            {
                self.starts.remove(&row.pane_id);
                self.ended.push(row.pane_id.clone());
            }
            if row.blocked || crate::agent_state::stopped_at_limit(row) {
                // A child whose lineage a restore has not given back yet
                // keeps its block and lays nothing until it has.
                let child = row.delegated && row.lineage_parent_pane_id.is_some();
                if child || (!row.delegated && mission_workers.contains(&row.pane_id)) {
                    // The turn says since when it asks, across a start of the
                    // core too, so a raise goes on under the key it had.
                    let start = self.starts.entry(row.pane_id.clone()).or_insert(Start {
                        session: row.lineage_session.clone(),
                        ask,
                        since: crate::agent_state::agent_turn::stands_since(row).unwrap_or(at),
                    });
                    if start.session.is_none() {
                        start.session = row.lineage_session.clone();
                    }
                    start.ask = start.ask.or(ask);
                    row.blocked_since_unix_ms = Some(start.since);
                }
            } else if crate::agent_state::settled(row) && self.starts.remove(&row.pane_id).is_some()
            {
                self.ended.push(row.pane_id.clone());
            }
        }
        let panes: HashSet<&str> = rows.iter().map(|row| row.pane_id.as_str()).collect();
        let ended = &mut self.ended;
        self.starts.retain(|pane, _| {
            let stays = panes.contains(pane.as_str());
            if !stays {
                ended.push(pane.clone());
            }
            stays
        });
        let starts = &self.starts;
        self.told.retain(|pane, _| starts.contains_key(pane));
        let told = &self.told;
        self.owed = rows
            .iter()
            // A person's turn skips the parent, which cannot sign in for it.
            .filter(|row| row.declared_human_turn.is_none())
            // A child at its usage limit is told by its turn's end, which says
            // so (`runtime::child_ends`).
            .filter(|row| row.blocked)
            .filter_map(|row| {
                let since = row.blocked_since_unix_ms?;
                let key = format!("{}:{since}", row.pane_id);
                let fact = row.changed_at_unix_ms.unwrap_or(since);
                (told.get(&row.pane_id) != Some(&key)).then(|| {
                    Some((
                        row.pane_id.clone(),
                        Owed {
                            key,
                            fact,
                            parent: row.lineage_parent_pane_id.clone()?,
                            parent_session: row.declared_parent_session.clone(),
                            label: row.identity_label.clone(),
                        },
                    ))
                })?
            })
            .collect();
    }
}

impl Runtime {
    /// Gives each blocked child's parent its cell about the child once per
    /// block, and takes the cell back once the child moves again, another
    /// session runs in its pane or the pane is gone (B10). Run by the
    /// coordinator's tick; a tick with nothing owed or ended is two tests.
    pub(crate) fn drive_blocked_notes(&mut self) {
        for pane in std::mem::take(&mut self.blocked_children.ended) {
            self.retract_status(&super::status_cells::child_subject(&pane));
        }
        if self.blocked_children.owed.is_empty() {
            return;
        }
        let owed = std::mem::take(&mut self.blocked_children.owed);
        for (pane, owed) in owed {
            let Some(target) = self.blocked_parent(&owed) else {
                crate::diagnostic!(json!({
                    "component": "delivery", "kind": "child_blocked.note_unaddressed",
                    "pane_id": pane, "parent_pane_id": owed.parent,
                }));
                self.blocked_children.told.insert(pane, owed.key);
                continue;
            };
            crate::diagnostic!(json!({
                "component": "delivery", "kind": "child_blocked.noted",
                "pane_id": pane, "parent_pane_id": target.actor.pane_id,
            }));
            let child = self
                .delivery_observations
                .get(&pane)
                .map_or(owed.label.clone(), |observation| {
                    observation.actor.name.clone()
                });
            match self.post_status(
                &target.actor,
                super::status_cells::child_subject(&pane),
                note_body(&child, &pane),
                false,
                owed.fact,
            ) {
                Ok(()) => {
                    self.blocked_children.told.insert(pane, owed.key);
                }
                // Refused for room: still owed, the next tick tries again.
                Err(_) => {
                    self.blocked_children.owed.insert(pane, owed);
                }
            }
        }
    }

    /// The parent a blocked child's note goes to: the agent the lineage names
    /// observed in its pane, else that pane's agent asleep, whose mailbox
    /// keeps the note for its next wake.
    fn blocked_parent(&self, owed: &Owed) -> Option<Observation> {
        if let Some(observed) = self.delivery_observations.get(&owed.parent) {
            let same = owed
                .parent_session
                .as_ref()
                .is_none_or(|session| observed.actor.session.as_ref() == Some(session));
            return (same && !observed.actor.code_owned()).then(|| observed.clone());
        }
        let ledger: &crate::delivery::ledger::Ledger = self.delivery_ledger.as_ref().ok()?;
        self.sleeping_target(ledger, None, &owed.parent)
    }
}

/// What a parent is told: who is blocked and the one command to start with,
/// on the first line the operator reads in a wake summary; how to answer;
/// when the operator is asked; and who may answer which screen.
fn note_body(child: &str, pane: &str) -> String {
    prompt_note(child, pane, NoteThen::Grace)
}

/// Who is asked after the parent a note tells of a blocked prompt.
pub(in crate::runtime) enum NoteThen {
    /// A pane parent's: the operator, once the grace ended.
    Grace,
    /// A Hide Bot thread's (PRD Hide Bot 2 D-22, D-34): the operator only
    /// when the thread asks them, or ends its turn with the prompt still
    /// open, and a sign-in or a permission step is theirs alone.
    Thread,
}

/// The note one blocked prompt gets, the same words for a pane parent's
/// cell and a Hide Bot thread's turn.
pub(in crate::runtime) fn prompt_note(child: &str, pane: &str, then: NoteThen) -> String {
    let then = match then {
        NoteThen::Grace => format!(
            "The operator is asked too if it is still blocked {} seconds after Hide saw it stop.",
            CHILD_BLOCKED_GRACE_MS / 1_000
        ),
        NoteThen::Thread => "The operator is asked only when you ask them with `hide thread ask`, \
             or when your turn ends with it still open; a sign-in or a permission step is theirs, \
             never answer it."
            .to_owned(),
    };
    format!(
        "{child} is blocked at a prompt: read it with `hide pane read {pane}`.\n\
         Answer it with `hide pane send {pane} --key <name>` (esc, enter, up, down, tab, ...) or \
         with text and `--enter`, or send {child} a safer instruction; its runtime may time the \
         prompt out on its own. {then}\n{}",
        crate::delivery::typed::SCREEN_CONSENT,
    )
}

#[cfg(test)]
impl Runtime {
    /// The block each pane's parent was told of, by its note's key.
    pub(in crate::runtime) fn blocked_notes_told(&self) -> Vec<(String, String)> {
        self.blocked_children
            .told
            .iter()
            .map(|(pane, key)| (pane.clone(), key.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A delegated child in `pane` that the engine reports as `status` at
    /// sequence `seq`, running `session`.
    fn child(pane: &str, status: &str, seq: u64, session: Option<&str>) -> SidebarAgentSnapshot {
        let payload: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"pane_id": pane, "agent": "claude", "agent_status": status, "state_change_seq": seq}]
        }))
        .unwrap();
        let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
        row.delegated = true;
        row.lineage_parent_pane_id = Some("parent".into());
        row.lineage_session = session.map(Into::into);
        row.changed_at_unix_ms = Some(1);
        row
    }

    /// Observes `row` alone at `at` and answers the start laid on it and the
    /// note owed for it.
    fn pass(
        blocks: &mut BlockedChildren,
        row: SidebarAgentSnapshot,
        at: u64,
    ) -> (Option<u64>, Option<String>) {
        let mut rows = [row];
        blocks.observe(&mut rows, at, &HashSet::new());
        let owed = blocks
            .owed
            .get(&rows[0].pane_id)
            .map(|owed| owed.key.clone());
        (rows[0].blocked_since_unix_ms, owed)
    }

    /// The block starts when the core first reads it, not when the engine
    /// last changed state, lasts while it is read blocked, and ends once the
    /// row reads settled and not blocked; the next block starts again, with
    /// the engine's sequence unchanged as Grok's wait leaves it.
    #[test]
    fn a_block_starts_when_first_read_and_a_second_block_starts_again() {
        let mut blocks = BlockedChildren::default();
        assert!(child("w1:p2", "blocked", 1, Some("s")).blocked);
        assert_eq!(
            pass(&mut blocks, child("w1:p2", "blocked", 1, Some("s")), 100),
            (Some(100), Some("w1:p2:100".into()))
        );
        assert_eq!(
            pass(&mut blocks, child("w1:p2", "blocked", 1, Some("s")), 200).0,
            Some(100)
        );
        assert_eq!(
            pass(&mut blocks, child("w1:p2", "working", 1, Some("s")), 300),
            (None, None),
            "answered: settled and not blocked"
        );
        assert_eq!(
            pass(&mut blocks, child("w1:p2", "blocked", 1, Some("s")), 400),
            (Some(400), Some("w1:p2:400".into()))
        );
    }

    /// The child asks again before any pass read it at work: its turn stands
    /// in another ask, so it is another block, which its parent hears of too.
    #[test]
    fn a_second_ask_no_pass_saw_begin_is_another_block() {
        let asking = |since: u64| {
            let mut row = child("w1:p2", "blocked", 1, Some("s"));
            row.turn.since_unix_ms = since;
            row
        };
        let mut blocks = BlockedChildren::default();
        assert_eq!(
            pass(&mut blocks, asking(100), 110),
            (Some(100), Some("w1:p2:100".into()))
        );
        blocks.told.insert("w1:p2".into(), "w1:p2:100".into());
        assert_eq!(
            pass(&mut blocks, asking(100), 200),
            (Some(100), None),
            "the ask its parent was told of"
        );
        assert_eq!(
            pass(&mut blocks, asking(300), 310),
            (Some(300), Some("w1:p2:300".into()))
        );
    }

    /// A pane still being restored (sequence 0, an unknown state, no session
    /// named yet, its lineage not given back yet) keeps its block, on this
    /// machine and on a device alike; only another known session in the pane
    /// starts a new one.
    #[test]
    fn a_restore_keeps_the_block_and_only_another_known_session_replaces_it() {
        for pane in ["w1:p2", "remote:mini:pane:w1:p2"] {
            let mut blocks = BlockedChildren::default();
            pass(&mut blocks, child(pane, "blocked", 4, Some("s")), 100);
            pass(&mut blocks, child(pane, "idle", 0, Some("s")), 150);
            pass(&mut blocks, child(pane, "unknown", 2, None), 160);
            let mut away = child(pane, "blocked", 3, None);
            away.delegated = false;
            away.lineage_parent_pane_id = None;
            assert_eq!(pass(&mut blocks, away, 170).0, None, "{pane}");
            assert_eq!(
                pass(&mut blocks, child(pane, "blocked", 3, None), 180).0,
                Some(100),
                "{pane}"
            );
            assert_eq!(
                pass(&mut blocks, child(pane, "blocked", 3, Some("s")), 190).0,
                Some(100),
                "{pane}"
            );
            assert_eq!(
                pass(&mut blocks, child(pane, "blocked", 3, Some("t")), 200),
                (Some(200), Some(format!("{pane}:200"))),
                "{pane}"
            );
        }
    }

    /// One note per block: once taken it is no longer owed while the block
    /// lasts; a root and a child that declared a person's turn owe none; a
    /// pane that leaves the rows takes its block and its note with it.
    #[test]
    fn a_block_owes_its_parent_one_note_and_a_root_or_a_persons_turn_owes_none() {
        let mut blocks = BlockedChildren::default();
        pass(&mut blocks, child("w1:p2", "blocked", 1, Some("s")), 100);
        blocks.told.insert("w1:p2".into(), "w1:p2:100".into());
        assert_eq!(
            pass(&mut blocks, child("w1:p2", "blocked", 1, Some("s")), 110),
            (Some(100), None)
        );
        let mut root = child("w1:p3", "blocked", 1, Some("r"));
        root.delegated = false;
        root.lineage_parent_pane_id = None;
        assert_eq!(pass(&mut blocks, root, 120), (None, None));
        let mut declared = child("w1:p4", "blocked", 1, Some("d"));
        declared.declared_human_turn = Some(crate::model::DeclaredHumanTurn {
            id: "agent-4.1".into(),
            kind: crate::coordination::human_turn::HumanKind::Auth,
            place: "github.com/login".into(),
            device: None,
            since_unix_ms: 120,
        });
        assert_eq!(pass(&mut blocks, declared, 130), (Some(130), None));
        blocks.observe(&mut [], 140, &HashSet::new());
        assert!(blocks.starts.is_empty() && blocks.told.is_empty());
    }
}
