//! The places the operator has been, newest first: the order Ctrl+Tab walks
//! outside a View area (issue 301): the terminal panes the keyboard has been
//! in, the missions and automations whose detail was in front, and each bot's
//! room in Desk and the threads at its right.
//!
//! The shell decides what a visit is, because only the page knows where the
//! keyboard is (moving between a checkout's terminal and its View area
//! changes no core state) and which screen it shows, and reports each one
//! with `place_visit`. The core keeps the order in `ui_state.recent_places`
//! and saves it with the rest of the UI state, so it outlives a reload, the
//! app and the daemon.
//!
//! A record leaves past `RECENT_PLACE_LIMIT`, a bot's room and its threads
//! when the bot is deleted (`forget_bot_place`), and a thread when it leaves
//! (`forget_thread_places`), never because its place is not listed:
//! after a restart the panes and the devices' sessions arrive after the
//! first frame, so pruning against them would empty the list on every
//! start. The shell leaves out a place it cannot draw.

use super::*;
use crate::model::{RECENT_PLACE_LIMIT, RecentPlace};
use serde::Deserialize;

/// `place_visit`: the place the operator is on now.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PlaceVisitPayload {
    pub(super) place: RecentPlace,
}

impl Runtime {
    /// Moves `place` to the head of the recent place order. A place the core
    /// does not hold (a pane no listed tab holds, a mission or automation its
    /// book does not keep) is refused into the diagnostic log: the shell
    /// only reports a place it draws, so one the core does not hold is a
    /// stale report the operator cannot act on.
    pub(super) fn record_place_visit(&mut self, place: RecentPlace) -> bool {
        if !self.place_held(&place) {
            crate::diagnostic!(serde_json::json!({
                "component": "recent_places",
                "kind": "visit.unheld_place",
                "place": place,
            }));
            return false;
        }
        let recent = &mut self.snapshot.ui_state.recent_places;
        if recent.first() == Some(&place) {
            return false;
        }
        // A bot's room left for one of its threads gives the thread its spot
        // (operator 2026-12-18): opening a thread goes through its room, and
        // the recent chord from the thread goes back to where the operator was
        // before the room, as it did when the room was one place.
        if let (
            RecentPlace::Desk {
                bot,
                thread: Some(_),
            },
            Some(RecentPlace::Desk {
                bot: room,
                thread: None,
            }),
        ) = (&place, recent.first())
            && bot == room
        {
            recent.remove(0);
        }
        recent.retain(|held| *held != place);
        recent.insert(0, place);
        recent.truncate(RECENT_PLACE_LIMIT);
        self.persist_ui_state();
        true
    }

    /// A deleted bot's room and its threads leave the recent place order.
    pub(super) fn forget_bot_place(&mut self, id: &str) {
        self.forget_places(|held| matches!(held, RecentPlace::Desk { bot, .. } if bot == id));
    }

    /// Threads that left (deleted, swept, or gone with their bot) leave the
    /// recent place order.
    pub(super) fn forget_thread_places(&mut self, numbers: &[u64]) {
        self.forget_places(|held| {
            matches!(held, RecentPlace::Desk { thread: Some(thread), .. } if numbers.contains(thread))
        });
    }

    fn forget_places(&mut self, gone: impl Fn(&RecentPlace) -> bool) {
        let recent = &mut self.snapshot.ui_state.recent_places;
        let before = recent.len();
        recent.retain(|held| !gone(held));
        if recent.len() != before {
            self.persist_ui_state();
        }
    }

    /// Whether the core holds what `place` names now.
    fn place_held(&self, place: &RecentPlace) -> bool {
        match place {
            RecentPlace::Pane { pane_id } => self.pane_listed(pane_id),
            RecentPlace::Mission { mission_id } => self.missions.book.get(mission_id).is_some(),
            RecentPlace::Automation { automation_id } => self.automation_held(automation_id),
            RecentPlace::Desk { bot, thread: None } => self.desk_bot_live(bot),
            RecentPlace::Desk {
                bot,
                thread: Some(thread),
            } => self.desk_bot_live(bot) && self.desk_thread_place_live(bot, *thread),
        }
    }

    /// Whether a tab the shell can draw holds `pane_id`.
    pub(super) fn pane_listed(&self, pane_id: &str) -> bool {
        self.listed_pane(pane_id).is_some()
    }

    /// The pane `pane_id` in a tab the shell can draw: this machine's
    /// checkouts, or a connected device's, whose pane ids are already scoped
    /// to the device.
    pub(super) fn listed_pane(&self, pane_id: &str) -> Option<&crate::model::PaneSnapshot> {
        let remote = self
            .snapshot
            .status
            .remote
            .iter()
            .filter_map(|remote| remote.session.as_ref())
            .flat_map(|session| &session.workspaces);
        self.snapshot
            .navigator
            .workspaces
            .iter()
            .chain(remote)
            .flat_map(|workspace| &workspace.checkouts)
            .flat_map(|checkout| &checkout.tabs)
            .flat_map(|tab| &tab.panes)
            .find(|pane| pane.id == pane_id)
    }
}
