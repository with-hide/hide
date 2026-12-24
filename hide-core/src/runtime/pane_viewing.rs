//! The panes a window shows outside their tab: the terminal of the session
//! open beside Desk, which `터미널 ⌘J` shows in the session panel in place of
//! its conversation (`docs/ui-behavior/desk.md`), and of one open as a tab of
//! a Workspace's desk (`docs/ui-behavior/views.md`, A session as a View).
//!
//! The core does not know which screen a window shows, so a pane drawn
//! outside its tab is on screen only because the window says so, as a run the
//! automation screen shows is (`automation_run_viewing`, `viewed_panes`).
//! While the window says it shows the pane, the pane counts with the shown
//! tabs' panes for the attach window, the nodes' shown panes and the sleep's
//! on-screen check (`panes_on_screen_elsewhere`): it is attached again if it
//! was released, stays attached and does not sleep. The operator reads it
//! there as they would in its tab, so its row is read too (`looked_at`),
//! and nothing else of their look moves: the tab and the keyboard pane stay.
//!
//! The window says it with `pane_viewing {pane_id, on}` and says it again
//! well inside `PANE_VIEWING_HOLD_MS`, so a window that went away without
//! saying it looks away holds nothing past that; at most `PANE_VIEWING_CAP`
//! panes are held, the one said longest ago going first.

use super::*;
use serde::Deserialize;

/// How long a window's word that it shows a pane holds unless it says it
/// again (the window repeats it every five minutes, `web/src/terminalViewing.ts`).
const PANE_VIEWING_HOLD_MS: u64 = 30 * 60 * 1000;
/// Panes held on screen at once; past it the one said longest ago goes.
const PANE_VIEWING_CAP: usize = 16;

/// `pane_viewing`: a window shows `pane_id`'s terminal outside its tab, or no
/// longer does.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PaneViewingPayload {
    pub(super) pane_id: String,
    pub(super) on: bool,
}

/// The panes a window says it shows outside their tab, with when it last
/// said so.
#[derive(Debug, Default)]
pub(super) struct PaneViewing {
    /// Ordered, so the look read from it compares equal while it stands.
    since: BTreeMap<String, u64>,
}

impl PaneViewing {
    /// The panes a window shows outside their tab now.
    pub(super) fn shown(&self) -> impl Iterator<Item = &String> {
        self.since.keys()
    }

    /// Whether a window shows `pane_id` outside its tab now.
    pub(super) fn shows(&self, pane_id: &str) -> bool {
        self.since.contains_key(pane_id)
    }
}

impl Runtime {
    /// Holds or lets go of `pane_id` as on screen; the attachments follow
    /// when the held panes changed. A pane the core does not list is refused
    /// into the diagnostic log: the window only says it shows a pane it
    /// draws, so one the core does not hold is a stale word.
    pub(super) fn view_pane(&mut self, payload: PaneViewingPayload, now: u64) -> bool {
        let PaneViewingPayload { pane_id, on } = payload;
        if !on {
            if self.pane_viewing.since.remove(&pane_id).is_none() {
                return false;
            }
            return self.track_visible_tab_attachments() | self.complete_look();
        }
        if !self.pane_listed(&pane_id) {
            crate::diagnostic!(serde_json::json!({
                "component": "pane_viewing",
                "kind": "pane_viewing.unlisted_pane",
                "pane_id": pane_id,
            }));
            return false;
        }
        let views = &mut self.pane_viewing.since;
        let arriving = views.insert(pane_id.clone(), now).is_none();
        while views.len() > PANE_VIEWING_CAP {
            let oldest = views
                .iter()
                .filter(|(held, _)| **held != pane_id)
                .min_by_key(|(_, since)| **since)
                .map(|(held, _)| held.clone())
                .expect("over the cap");
            views.remove(&oldest);
        }
        if !arriving {
            return false;
        }
        self.track_visible_tab_attachments() | self.complete_look()
    }

    /// Lets go of every pane whose window has not said it shows it within
    /// `PANE_VIEWING_HOLD_MS`.
    pub(crate) fn tick_pane_viewing(&mut self, now: u64) -> bool {
        let held = self.pane_viewing.since.len();
        self.pane_viewing
            .since
            .retain(|_, since| now.saturating_sub(*since) < PANE_VIEWING_HOLD_MS);
        if held == self.pane_viewing.since.len() {
            return false;
        }
        self.track_visible_tab_attachments() | self.complete_look()
    }

    /// Every pane on screen though no tab of it is in front: a run's the
    /// automation screen shows and a pane a window shows outside its tab.
    /// A pane can be named twice; every caller gathers them into a set.
    pub(super) fn panes_on_screen_elsewhere(&self) -> impl Iterator<Item = &String> {
        self.viewed_panes()
            .iter()
            .chain(self.pane_viewing.since.keys())
    }
}
