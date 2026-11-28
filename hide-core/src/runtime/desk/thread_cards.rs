//! The cards of the sessions an open session conversation names (its
//! letters' other sides, the sessions it started), so a name in a tab's
//! conversation opens the same card on a rest as one in Desk's, Desk on or
//! off. Each card is read from its sidebar row by the one function Desk's
//! cards take ([`Runtime::desk_row_card`]), on the same publish that
//! follows the rows (`refresh_desk_jobs`), and only while a conversation is
//! open; the section is replaced only when a card changed, so an unchanged
//! publish sends no delta.

use std::collections::HashSet;
use std::sync::Arc;

use super::super::Runtime;
use crate::model::{DeskJobSnapshot, SessionCardsSnapshot};

/// The cards the section holds at most; past it the sessions the
/// conversation named longest ago are let go first.
pub(in crate::runtime) const MAX_THREAD_CARDS: usize = 32;

/// The panes the cards were last read for, so a publish whose rows did not
/// move and whose conversation names the same sessions reads nothing again:
/// a live page that grows while its agent works costs one walk over its
/// sessions, not a card build.
#[derive(Default)]
pub(in crate::runtime) struct ThreadCards {
    panes: Vec<String>,
}

impl Runtime {
    /// The `session_cards` section, read again when the rows moved
    /// (`rows_moved`, the publish `refresh_desk_jobs` follows) or the open
    /// conversation names other sessions. With no conversation open the
    /// cards stay as they were, read again when one opens.
    pub(in crate::runtime) fn refresh_thread_cards(&mut self, rows_moved: bool) {
        let Some(panes) = self.thread_named_panes() else {
            return;
        };
        if !rows_moved && panes == self.thread_cards.panes && self.snapshot.session_cards.is_some()
        {
            return;
        }
        let index = self.desk_card_index();
        let cards: Vec<DeskJobSnapshot> = panes
            .iter()
            .filter_map(|pane| index.rows.get(pane.as_str()).copied())
            .map(|row| self.desk_row_card(row, &index))
            .collect();
        drop(index);
        self.thread_cards.panes = panes;
        if self
            .snapshot
            .session_cards
            .as_ref()
            .is_some_and(|section| section.cards == cards)
        {
            return;
        }
        self.snapshot.session_cards = Some(Arc::new(SessionCardsSnapshot { cards }));
    }

    /// The panes the open conversation names, newest first, each once, at
    /// most [`MAX_THREAD_CARDS`]: the live page's sessions, then each kept
    /// page's from the newest back. `None` while no conversation is open.
    fn thread_named_panes(&self) -> Option<Vec<String>> {
        let thread = self.snapshot.session_thread.as_ref()?;
        if thread.state == crate::model::ThreadState::Closed {
            return None;
        }
        let history = self
            .snapshot
            .session_thread_history
            .as_ref()
            .filter(|history| history.generation == thread.generation);
        let pages = thread.tail.iter().map(|page| &**page).chain(
            history
                .into_iter()
                .flat_map(|history| history.pages.iter().rev().map(|page| &**page)),
        );
        Some(named_panes(pages))
    }
}

/// The panes the pages name, in the order given, each once, at most
/// [`MAX_THREAD_CARDS`].
fn named_panes<'a>(
    pages: impl Iterator<Item = &'a crate::model::ThreadPageSnapshot>,
) -> Vec<String> {
    let mut seen = HashSet::new();
    pages
        .flat_map(|page| page.sessions.values())
        .map(|session| session.pane_id.as_str())
        .filter(|pane| !pane.is_empty() && seen.insert(*pane))
        .take(MAX_THREAD_CARDS)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ThreadPageSnapshot, ThreadSession};
    use std::collections::BTreeMap;

    fn page(start: u64, panes: &[&str]) -> ThreadPageSnapshot {
        ThreadPageSnapshot {
            record: "r1".to_owned(),
            start,
            updates: Vec::new(),
            parts: BTreeMap::new(),
            sessions: panes
                .iter()
                .enumerate()
                .map(|(at, pane)| {
                    (
                        format!("agent-{start}-{at:02}"),
                        ThreadSession {
                            pane_id: (*pane).to_owned(),
                            machine: "mac".to_owned(),
                        },
                    )
                })
                .collect(),
        }
    }

    /// A sidebar row for `pane`, an agent at work titled `notes-helper`.
    fn row(pane: &str) -> crate::model::SidebarAgentSnapshot {
        let payload: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(serde_json::json!({"agents": [
                {"pane_id": pane, "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": "t1",
                 "revision": 1, "focused": false, "agent_status": "working", "agent": "codex",
                 "cwd": "/checkouts/fixture", "state_change_seq": 1},
            ]}))
            .unwrap();
        let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
        row.identity_label = "notes-helper".to_owned();
        row
    }

    /// With Desk off, a conversation open in a tab carries the card of the
    /// session its letter names, read from that session's row; a publish
    /// that moves nothing keeps the same section, so it sends no delta, and
    /// a session no row lists has no card.
    #[test]
    fn a_tab_conversation_carries_the_cards_of_the_sessions_it_names_with_desk_off() {
        let mut runtime = crate::runtime::tests::runtime();
        assert!(runtime.desk.worker.is_none(), "Desk is off");
        runtime.snapshot.navigator.agents = vec![row("w1:p2")];
        runtime.snapshot.session_thread = Some(Arc::new(crate::model::SessionThreadSnapshot {
            generation: 1,
            state: crate::model::ThreadState::Ready,
            pane_id: Some("w1:p1".to_owned()),
            tail: Some(Arc::new(page(0, &["w1:p2", "w1:p9"]))),
            ..Default::default()
        }));
        runtime.refresh_thread_cards(false);
        let cards = runtime
            .snapshot
            .session_cards
            .clone()
            .expect("the conversation's cards");
        assert_eq!(cards.cards.len(), 1);
        assert_eq!(cards.cards[0].pane_id.as_deref(), Some("w1:p2"));
        assert_eq!(cards.cards[0].title, "notes-helper");
        runtime.refresh_thread_cards(false);
        runtime.refresh_thread_cards(true);
        assert!(Arc::ptr_eq(
            &cards,
            runtime.snapshot.session_cards.as_ref().unwrap()
        ));
    }

    /// The newest page's sessions come first and a session named on several
    /// pages counts once; past the cap the ones named longest ago are let go.
    #[test]
    fn the_cards_keep_the_sessions_named_most_recently_up_to_the_cap() {
        let live = page(900, &["w1:p1", "w1:p2"]);
        let older: Vec<String> = (0..MAX_THREAD_CARDS)
            .map(|at| format!("w1:q{at}"))
            .collect();
        let kept = page(0, &older.iter().map(String::as_str).collect::<Vec<_>>());
        let again = page(400, &["w1:p2"]);
        let panes = named_panes([&live, &again, &kept].into_iter());
        assert_eq!(panes.len(), MAX_THREAD_CARDS);
        assert_eq!(&panes[..2], ["w1:p1", "w1:p2"]);
        // Two places went to the newest sessions, so the two named longest ago are gone.
        assert!(
            !panes
                .iter()
                .any(|pane| pane == &older[MAX_THREAD_CARDS - 1])
        );
        assert!(
            !panes
                .iter()
                .any(|pane| pane == &older[MAX_THREAD_CARDS - 2])
        );
    }
}
