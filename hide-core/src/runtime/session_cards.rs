//! A session open as a tab of a desk beside the session or the mission it was
//! pressed in (`DetailItem::Session`, operator decision 2026-12-15;
//! `docs/ui-behavior/views.md`, A session as a View).
//!
//! The tab names its session by the terminal it runs in, with the native
//! session it ran last, as a View names its openers. This module is the one
//! place that keeps the two current: a session found again in another
//! terminal (an agent that woke in a new pane) keeps its tab, one asleep with
//! no pane keeps it to wake from, and one that is gone leaves its record
//! there. The tab belongs to the pane it was opened beside
//! (`Display::link_terminal`), so focus mode keeps that pane at the left.

use super::*;
use crate::links::ledger::SessionIdentity;
use crate::model::DetailItem;
use crate::view_feedback::LinkTerminal;

/// What a session's tab shows from now on.
enum SessionCard {
    /// What it showed.
    Same,
    /// The session where it runs now, or the record it left.
    Now(DetailItem),
    /// Nothing: the session went and left no record to read.
    Gone,
}

impl Runtime {
    /// The pane the front tab's desk stands beside: the one focus mode draws
    /// at its left, else the tab's keyboard pane, which is the session whose
    /// list the desk shows.
    pub(super) fn desk_pane_in_use(&self) -> Option<String> {
        let key = self.front_workspace_key()?;
        let tab = self.front_tab(&key);
        self.pair_left_of(&key, &tab)
            .or_else(|| self.tab_keyboard_pane(&key, &tab))
    }

    /// The open tab of the session `card` names belongs to `beside` from now
    /// on, the pane it was opened beside last.
    pub(super) fn keep_session_card_beside(&mut self, card: &DetailItem, beside: &str) {
        let Some(terminal) = self.pane_link_terminal(beside) else {
            return;
        };
        let Some(key) = self.pane_workspace_of(beside) else {
            return;
        };
        let Some(id) = self
            .view_displays(&key)
            .find(|display| {
                display
                    .card
                    .as_ref()
                    .is_some_and(|open| open.same_card(card))
            })
            .map(|display| display.id.clone())
        else {
            return;
        };
        self.change_session_card(&key, &id, |display| {
            let changed = display.link_terminal.as_ref() != Some(&terminal);
            display.link_terminal = Some(terminal);
            changed
        });
    }

    /// Brings every session's tab of the Workspace in front up to the
    /// session it names (`session_card_now`). Runs with each Workspace view
    /// sync; with no such tab open it is one pass over the Workspace's Views.
    pub(super) fn settle_session_cards(&mut self) {
        let Some(key) = self.front_workspace_key() else {
            return;
        };
        let open: Vec<(String, LinkTerminal, Option<SessionIdentity>)> = self
            .view_displays(&key)
            .filter_map(|display| match display.card.as_ref()? {
                DetailItem::Session {
                    device_id,
                    terminal_id,
                    session,
                } => Some((
                    display.id.clone(),
                    LinkTerminal {
                        device_id: device_id.clone(),
                        terminal_id: terminal_id.clone(),
                    },
                    session.clone(),
                )),
                _ => None,
            })
            .collect();
        if open.is_empty() {
            return;
        }
        let sessions = self.live_sessions();
        for (id, terminal, session) in open {
            match self.session_card_now(&terminal, session, &sessions) {
                SessionCard::Same => {}
                SessionCard::Gone => {
                    self.close_view_display(&key, &id, None, false);
                }
                SessionCard::Now(card) => {
                    // The checkout holds a card once, so a record or a
                    // session open there already takes this tab's place.
                    let open_elsewhere = self.view_displays(&key).any(|display| {
                        display.id != id
                            && display
                                .card
                                .as_ref()
                                .is_some_and(|open| open.same_card(&card))
                    });
                    if open_elsewhere {
                        self.close_view_display(&key, &id, None, false);
                    } else {
                        self.change_session_card(&key, &id, |display| {
                            display.card = Some(card);
                            true
                        });
                    }
                }
            }
        }
    }

    /// What the tab of the session in `terminal`, which ran `session` last,
    /// shows now. Only a machine that lists its panes says one is gone, so a
    /// launch or a device that is away changes nothing.
    fn session_card_now(
        &self,
        terminal: &LinkTerminal,
        session: Option<SessionIdentity>,
        sessions: &[(String, SessionIdentity)],
    ) -> SessionCard {
        if let Some(pane) = self.link_terminal_pane(terminal) {
            // A new conversation in the same terminal is the one its record
            // is read from once the terminal goes.
            return match sessions.iter().find(|(live, _)| *live == pane) {
                Some((_, live)) if session.as_ref() != Some(live) => {
                    SessionCard::Now(DetailItem::Session {
                        device_id: terminal.device_id.clone(),
                        terminal_id: terminal.terminal_id.clone(),
                        session: Some(live.clone()),
                    })
                }
                _ => SessionCard::Same,
            };
        }
        let Some(session) = session else {
            return if self.machine_lists_panes(&terminal.device_id) {
                SessionCard::Gone
            } else {
                SessionCard::Same
            };
        };
        if let Some((pane, _)) = sessions.iter().find(|(_, live)| *live == session) {
            return match self.pane_link_terminal(pane) {
                Some(now) => SessionCard::Now(DetailItem::Session {
                    device_id: now.device_id,
                    terminal_id: now.terminal_id,
                    session: Some(session),
                }),
                None => SessionCard::Same,
            };
        }
        let asleep = self
            .snapshot
            .navigator
            .sleeping_sessions
            .iter()
            .any(|one| one.node_id == session.device_id && one.session_id == session.session_id);
        if asleep || !self.machine_lists_panes(&terminal.device_id) {
            return SessionCard::Same;
        }
        SessionCard::Now(DetailItem::Record { session })
    }

    /// Changes the open View `id` by `change`, which says whether it did.
    fn change_session_card(
        &mut self,
        key: &super::workspace_view::WorkspaceKey,
        id: &str,
        change: impl FnOnce(&mut crate::view_layout::Display) -> bool,
    ) {
        let changed = self.change_view(key, id, |layout, _| {
            let display = layout
                .display_mut(id)
                .ok_or_else(|| crate::view_layout::LayoutError::UnknownDisplay(id.to_owned()))?;
            Ok(((), change(display)))
        });
        if let Err(error) = changed {
            crate::diagnostic!(serde_json::json!({
                "component": "session_cards",
                "kind": "session_cards.change_failed",
                "device": key.0,
                "view": id,
                "error": error.kind(),
            }));
        }
    }
}
