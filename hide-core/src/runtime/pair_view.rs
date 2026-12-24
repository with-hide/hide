//! Pair view (PRD lane-desk-pair-view D-08, D-09, D-16, D-22, D-45..D-47,
//! D-53): one mode for the window, kept in `workspace-views.json` with its
//! divider's ratio (`PairMode`). While it is on, the pane the operator is on
//! is drawn on the left: beside its tab's desk, with the View its agent
//! opened in front (the View named, else the one of its Views the operator
//! last had in front, else its newest, operator decision 2026-12-19,
//! replacing B17, B18 and D-49's unseen first) and the rest of its Views
//! behind it, or alone at the
//! body's full width while its agent has no View to show (a shell, an agent
//! that opened none), and beside the desk once its agent opens one (D-53). Going to another pane by any way (a
//! pane chord, the sidebar, a tab switch) takes the mode with it
//! (`follow_pair_focus`, `follow_pair_look`). The engine's layout, zoom and
//! focus are not touched, and the shell draws the pane's terminal over them
//! (D-26). It ends only on ⌘., the pressed ◧ or the band's way back
//! (`PairEnd::Left`) and when the drawn pane closes (`end_pairs_of_gone_panes`);
//! the drawn desk's last View closing leaves it on, the pane alone (D-64). Every
//! desk the mode leaves, by a move or its end, folds, and the lane of a
//! Workspace the mode leaves closes; the operator leaving also ends the zoom
//! of the tab on screen, so leaving always shows that tab's terminals and
//! nothing beside them (operator decision 2026-11-24, replacing D-51).

use serde::Deserialize;

use super::workspace_view::WorkspaceKey;
use super::*;
use crate::links::ledger::SessionIdentity;
use crate::model::DetailItem;
use crate::workspace_views::Place;

/// What the pair rules read once for a publish or an event
/// (`Runtime::pair_reads`).
pub(super) struct PairReads {
    /// The machine's live agents' sessions, by pane.
    sessions: Vec<(String, SessionIdentity)>,
    /// The pane each View a terminal link opened belongs to now, by the
    /// View's id.
    links: std::collections::BTreeMap<String, String>,
}

/// The pane pair view draws on the left, with its Workspace and tab.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PairLeft {
    pub(super) key: WorkspaceKey,
    pub(super) tab: String,
    pub(super) pane: String,
}

/// A desk pair view drew, which folds when the mode leaves it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PairDrawn {
    key: WorkspaceKey,
    tab: String,
}

impl PairLeft {
    fn is_in(&self, key: &WorkspaceKey, tab: &str) -> bool {
        self.key == *key && self.tab == tab
    }
}

/// Why a pair view ended, which the diagnostic names and which decides
/// whether the tab's zoom ends with it.
#[derive(Clone, Copy, Debug)]
pub(super) enum PairEnd {
    /// The operator left: ⌘., the pressed ◧, the band's way back.
    Left,
    /// The drawn pane closed or left its tab (B28).
    PaneGone,
}

impl PairEnd {
    fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::PaneGone => "pane_gone",
        }
    }

    /// The operator leaving ends the tab's zoom; a pane that went leaves it,
    /// the engine ending a zoom of its own pane.
    fn is_operators(self) -> bool {
        matches!(self, Self::Left)
    }
}

/// `pair_view_desk`: whether the desk stands beside the pane focus mode
/// draws (D-57).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PairDeskPayload {
    pub(super) shown: bool,
}

/// `pair_view`: the pane to draw on the left, which turns the mode on, or
/// none to turn it off.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PairViewPayload {
    #[serde(default)]
    pub(super) pane_id: Option<String>,
    /// The desk tab whose pin was pressed, which comes in front (B17).
    #[serde(default)]
    pub(super) display_id: Option<String>,
    /// The pane's Workspace, and its device, come forward first, in the same
    /// event: a View's chip pressed in a list, wherever the operator is
    /// (operator decision 2026-11-23). Without it a pane of another
    /// Workspace is refused.
    #[serde(default)]
    pub(super) bring_forward: bool,
}

impl Runtime {
    /// Whether the window is in pair view mode.
    pub(super) fn pair_mode_on(&self) -> bool {
        self.workspace_views
            .as_ref()
            .is_some_and(|store| store.views.pair.on)
    }

    pub(super) fn set_pair_view(&mut self, payload: PairViewPayload) -> bool {
        let Some(pane) = payload.pane_id else {
            return self.end_pair_view(PairEnd::Left);
        };
        if payload.bring_forward
            && let Some(owner) = self.pane_workspace_of(&pane)
            && self.front_workspace_key().as_ref() != Some(&owner)
            && !self.choose_agent_workspace(&owner)
        {
            return true;
        }
        let Some(key) = self.front_workspace_key() else {
            crate::diagnostic!(serde_json::json!({
                "component": "pair_view", "kind": "pair_view.no_workspace",
            }));
            return false;
        };
        // A terminal outside every Agent tab, such as an automation run's
        // chat, has no desk to pair with (inventory X02); a pane of another
        // Workspace pairs only once that Workspace is in front.
        let Some(tab) = self.pane_tab(&key, &pane) else {
            if self.pane_workspace_of(&pane).is_some() {
                self.set_error(
                    "pair_view.other_workspace",
                    "Pair view shows a pane beside the desk of its own Workspace; bring that Workspace forward first",
                    false,
                );
            } else {
                self.set_error(
                    "pair_view.no_agent_tab",
                    "Pair view shows a pane of an Agent tab beside its tray; this pane is in none",
                    false,
                );
            }
            return true;
        };
        // The operator's own tab (nobody's) the mode is entered on, by ⌘. with
        // the keyboard on it or the desk's ◧, reads as one they opened during
        // the mode: it stays on the strip, and it stands the desk beside a
        // pane with nothing of its own (D-21, D-60).
        let operator_tab = payload.display_id.as_ref().filter(|id| {
            let sessions = self.live_sessions();
            self.view_display(&key, id)
                .is_some_and(|display| self.owner_pane_of(display, None, &sessions).is_none())
        });
        let operator_tab = operator_tab.cloned();
        // A pane with no View to show is drawn alone (D-53).
        let content = match payload.display_id {
            Some(id) if self.view_display(&key, &id).is_some() => Some(id),
            Some(id) => {
                let error = crate::view_layout::LayoutError::UnknownDisplay(id);
                self.set_error(error.kind(), error.message(), false);
                return true;
            }
            None => self.pair_content(&key, &pane, &self.pair_reads(&key)),
        };
        let on = self.pair_mode_on();
        let left = PairLeft {
            key: key.clone(),
            tab: tab.clone(),
            pane: pane.clone(),
        };
        // The same pane again, with its View already in front of its desk or
        // with none to show, changes nothing and publishes nothing.
        let store = self.workspace_views.as_ref();
        let unchanged = on
            && store.is_some_and(|store| store.pair_left.as_ref() == Some(&left))
            && content.as_ref().is_none_or(|content| {
                self.view_layout_at(&key, &Place::Tray(tab.clone()))
                    .is_some_and(|layout| layout.active_area().active.as_ref() == Some(content))
            });
        if unchanged {
            return false;
        }
        // Later than every focus already stamped on the Workspace's desks,
        // which a burst of focuses can carry past the clock, so what was in
        // front before the mode reads as before it (D-60).
        let since = self
            .view_displays(&key)
            .map(|display| display.last_focused_unix_ms + 1)
            .fold(unix_milliseconds(), u64::max);
        if let Some(store) = self.workspace_views.as_mut() {
            if !on {
                store.views.pair.on = true;
                store.pair_since = since;
            }
            store.generation += 1;
        }
        if !on {
            self.persist_workspace_views();
            self.note_feature_used(crate::product_analytics::Feature::Focus);
        }
        self.show_pair(left, content);
        self.focus_tab_pane(&key, &pane);
        if let Some(id) = operator_tab {
            self.stamp_pair_shown(&key, &id);
        }
        true
    }

    /// Stamps `id` no earlier than the mode's start, so the strip shows it
    /// as a tab the operator brought in front during the mode (`pair_shows`)
    /// whichever tab is chosen after it. A tab already in front takes no new
    /// stamp from being shown again, so the mode's own entry gives it one.
    fn stamp_pair_shown(&mut self, key: &WorkspaceKey, id: &str) {
        let Some(store) = self.workspace_views.as_mut() else {
            return;
        };
        let since = store.pair_since;
        let Some(display) = store
            .views
            .get_mut(&key.0, &key.1)
            .and_then(|view| view.view_mut(id))
        else {
            return;
        };
        if display.last_focused_unix_ms < since {
            display.last_focused_unix_ms = since;
            store.generation += 1;
        }
    }

    /// Draws `left` with its tab's desk, `content` in front of the desk;
    /// none leaves the front as it is, as a pane drawn alone or a desk tab
    /// the operator brought in front does. Every other View the pane owns
    /// comes onto the desk behind it (`bring_pair_views`). The desk is
    /// recorded even for a pane drawn alone, so a desk its agent stands
    /// later folds with the mode (D-53).
    fn show_pair(&mut self, left: PairLeft, content: Option<String>) {
        let key = left.key.clone();
        let pane = left.pane.clone();
        let place = Place::Tray(left.tab.clone());
        self.fold_pair_desks(Some((&left.key, &left.tab)));
        self.note_pair_desk(&left.key, &left.tab);
        if let Some(store) = self.workspace_views.as_mut() {
            if store.pair_desk_folded.as_ref() != Some(&left) {
                store.pair_desk_folded = None;
            }
            store.pair_left = Some(left);
            store.generation += 1;
        }
        if let Some(id) = content {
            if self.view_place(&key, &id).as_ref() != Some(&place)
                && !self.bring_view_to(&key, &id, &place)
            {
                let error = crate::view_layout::LayoutError::DisplayLimit;
                self.set_error(error.kind(), error.message(), false);
                return;
            }
            let _ = self.change_view_layout(&key, &place, |layout, stamp| {
                layout.focus(&id, stamp).map(|changed| ((), changed))
            });
        }
        self.bring_pair_views(&key, &place, &pane);
    }

    /// Every View `pane` owns (`owner_pane_of`, the rule its `N views` list
    /// and the strip read) that sits on no desk or on another tab's comes
    /// onto `place` behind the tab in front, so the strip beside the pane
    /// lists what its `N views` list does, each one not looked at with its
    /// `볼 것` mark (operator decision 2026-11-24). Newest first and only
    /// while the desk has room: none is taken off the desk for them, and
    /// what does not fit stays in the list. A run's summary card stays on
    /// its run's desk.
    fn bring_pair_views(&mut self, key: &WorkspaceKey, place: &Place, pane: &str) {
        let sessions = self.live_sessions();
        let mut owned: Vec<(u64, String)> = self
            .view_displays(key)
            .filter(|display| !display.is_run_summary())
            .filter(|display| self.owner_pane_of(display, None, &sessions).as_deref() == Some(pane))
            .map(|display| (display.opened_stamp, display.id.clone()))
            .collect();
        owned.sort_by_key(|(opened, _)| std::cmp::Reverse(*opened));
        for (_, id) in owned {
            if self.view_place(key, &id).as_ref() == Some(place) {
                continue;
            }
            if self.views_at(key, place) >= crate::view_layout::MAX_VIEW_DISPLAYS {
                break;
            }
            self.bring_view_to(key, &id, place);
        }
    }

    /// Gives the keyboard to `pane`, on this machine or on its device,
    /// bringing its tab in front: the left of a pair view entered or chosen,
    /// or the pane it returns the keyboard to.
    fn focus_tab_pane(&mut self, key: &WorkspaceKey, pane: &str) {
        if key.0 == self.node.as_str() {
            if self.local_tab_pane(pane) {
                self.focus_pane(pane.to_owned(), PaneFocusOrigin::Operator, None);
            }
            return;
        }
        self.request_remote_control(RemoteControlPayload {
            target_id: key.0.clone(),
            request_id: format!("pair-view:{}:{pane}", unix_milliseconds()),
            report_pane_focus_outcome: false,
            focus_device: false,
            request: RemoteControlRequest::FocusPane {
                pane_id: pane.to_owned(),
            },
        });
    }

    /// Turns the mode off, everywhere (D-45); whether it was on. Every desk
    /// it drew folds and the lane closes, keeping each desk's Views; the
    /// operator leaving keeps the keyboard on the pane the mode showed last
    /// and ends the zoom of the tab on screen on that pane, so the screen is
    /// that tab's terminals alone (operator decisions 2026-11-24, replacing
    /// D-51, and 2026-12-01, replacing B26's return of the keyboard).
    pub(super) fn end_pair_view(&mut self, cause: PairEnd) -> bool {
        if !self.pair_mode_on() {
            return false;
        }
        // After a restart nothing has set `pair_left` yet, and the pair the
        // screen shows stands for it.
        let shown = self
            .published_pair()
            .map(|(key, tab, pane)| PairLeft { key, tab, pane });
        self.fold_pair_desks(None);
        let Some(store) = self.workspace_views.as_mut() else {
            return false;
        };
        store.views.pair.on = false;
        store.pair_desk_folded = None;
        let left = store.pair_left.take();
        store.generation += 1;
        crate::diagnostic!(serde_json::json!({
            "component": "pair_view", "kind": "pair_view.ended",
            "device": left.as_ref().map(|left| left.key.0.clone()),
            "tab": left.as_ref().map(|left| left.tab.clone()),
            "pane": left.as_ref().map(|left| left.pane.clone()),
            "cause": cause.as_str(),
        }));
        self.persist_workspace_views();
        if !cause.is_operators() {
            return true;
        }
        let Some(left) = left.or(shown) else {
            return true;
        };
        self.unzoom_tab(&left.key, &left.tab, &left.pane);
        true
    }

    /// Ends the zoom of `tab` of `key`, on this machine or its device, by a
    /// toggle on `pane`, the pane that keeps the keyboard, since a toggle
    /// focuses the pane it names; a tab not zoomed is left alone. One more
    /// geometry operation in the tab's line, as ⇧⌘↩ would send.
    fn unzoom_tab(&mut self, key: &WorkspaceKey, tab: &str, pane: &str) {
        if key.0 == self.node.as_str() {
            let Some(layout) = self
                .snapshot
                .pane_layouts
                .iter()
                .find(|layout| layout.tab_id == tab && layout.zoomed)
            else {
                return;
            };
            let pane_id = if layout.pane_ids().contains(&pane) {
                pane.to_owned()
            } else {
                layout.focused_pane_id.clone()
            };
            if self.live.is_none() {
                crate::diagnostic!(serde_json::json!({
                    "component": "pair_view", "kind": "pair_view.unzoom_without_engine",
                    "tab": tab, "pane": pane_id,
                }));
                return;
            }
            self.begin_pane_operation(PaneControlAction::ToggleZoom { pane_id }, None);
            return;
        }
        let Some(layout) = self
            .snapshot
            .status
            .remote
            .iter()
            .find(|remote| remote.target_id == key.0)
            .and_then(|remote| remote.session.as_ref())
            .and_then(|session| {
                session
                    .pane_layouts
                    .iter()
                    .find(|layout| layout.tab_id == tab && layout.zoomed)
            })
        else {
            return;
        };
        let pane_id = if layout.frames.iter().any(|frame| frame.pane_id == pane) {
            pane.to_owned()
        } else {
            layout.focused_pane_id.clone()
        };
        self.request_remote_control(RemoteControlPayload {
            target_id: key.0.clone(),
            request_id: format!("pair-view-unzoom:{}:{tab}", unix_milliseconds()),
            report_pane_focus_outcome: false,
            focus_device: false,
            request: RemoteControlRequest::TogglePaneZoom { pane_id },
        });
    }

    /// Records `tab`'s desk of `key` as one pair view drew, unless it is
    /// recorded already, so it folds when the mode leaves it.
    pub(super) fn note_pair_desk(&mut self, key: &WorkspaceKey, tab: &str) {
        let Some(store) = self.workspace_views.as_mut() else {
            return;
        };
        if store
            .pair_drawn
            .iter()
            .any(|desk| desk.key == *key && desk.tab == tab)
        {
            return;
        }
        store.pair_drawn.push(PairDrawn {
            key: key.clone(),
            tab: tab.to_owned(),
        });
    }

    /// Folds every desk pair view drew (`pair_drawn`) but the one the mode
    /// stays on (`staying`), keeping its Views, and closes the lane of each
    /// Workspace the mode is no longer in, its tool column with it: a screen
    /// the mode leaves, for another tab or Workspace or out of the mode,
    /// shows its terminals alone (operator decision 2026-11-24, replacing
    /// D-51). A move inside one Workspace keeps its lane, and a tool open
    /// in it, beside the desk the mode draws next.
    fn fold_pair_desks(&mut self, staying: Option<(&WorkspaceKey, &str)>) {
        let Some(store) = self.workspace_views.as_mut() else {
            return;
        };
        let (kept, left): (Vec<_>, Vec<_>) = std::mem::take(&mut store.pair_drawn)
            .into_iter()
            .partition(|desk| {
                staying.is_some_and(|(key, tab)| desk.key == *key && desk.tab == tab)
            });
        store.pair_drawn = kept;
        for desk in left {
            let Some(view) = store.views.get_mut(&desk.key.0, &desk.key.1) else {
                continue;
            };
            if let Some(tray) = view.tray_mut(&desk.tab) {
                tray.shown = false;
            }
            if staying.is_none_or(|(key, _)| *key != desk.key) {
                view.open = false;
            }
        }
    }

    /// The pair view the last published snapshot drew: its Workspace, tab
    /// and pane, alone or beside the desk. What the screen shows now, read
    /// by the ends that follow a change already applied (an emptied desk, a
    /// pane gone).
    pub(super) fn published_pair(&self) -> Option<(WorkspaceKey, String, String)> {
        if !self.pair_mode_on() {
            return None;
        }
        let view = self.snapshot.workspace_view.as_ref()?;
        let pair = view.tray.pair.as_ref()?;
        Some((
            (view.device_id.clone(), view.path.clone()),
            pair.tab_id.clone(),
            pair.pane_id.clone(),
        ))
    }

    /// The pane pair view draws beside `tab`'s desk now (D-45, D-53): the
    /// mode is on, the pane the operator is on there has something to show,
    /// and the desk has a View; the pane is drawn alone otherwise. The one
    /// rule the snapshot, the desk's visibility (`drawn_tray_layout`) and a
    /// desk tab brought in front (`follow_pair_front`) read, so the core
    /// never treats as drawn a desk the screen does not draw. Free while the
    /// mode is off; while it is on, each read takes the pair's reads once
    /// (`pair_reads`) and walks the Workspace's Views once (`pair_content`),
    /// work under the lock bounded by the agents and the Views a Workspace
    /// holds, as every snapshot's own reads of them are.
    pub(super) fn pair_desk(&self, key: &WorkspaceKey, tab: &str) -> Option<String> {
        let pane = self.pair_left_of(key, tab)?;
        self.pair_desk_beside(key, tab, &pane, &self.pair_reads(key))
            .then_some(pane)
    }

    /// Whether `tab`'s desk stands beside `pane`, the pane focus mode draws
    /// there (`pair_desk`): the one rule is that the desk holds a tab the
    /// strip beside `pane` shows (`pair_shown_count`): the pane's own, or one
    /// the operator opened during the mode, an Explorer, ⌘P or ⌘K open or
    /// the tab the mode was entered on (D-21, D-53, D-60, D-64), or that the
    /// Workspace's file tree is on, which stands in the desk's list column
    /// (mission-152); unless ⌘E or the rail's desk button folded it
    /// (`pair_desk_folded`, D-57, D-63).
    /// A desk left with only folded tabs, another agent's or the operator's
    /// from before the mode, stands for nobody, so the pane is drawn alone
    /// and no folded tab comes in front.
    pub(super) fn pair_desk_beside(
        &self,
        key: &WorkspaceKey,
        tab: &str,
        pane: &str,
        reads: &PairReads,
    ) -> bool {
        !self.pair_desk_folded(key, tab, pane)
            && (self.lane_explorer(key) || self.pair_shown_count(key, tab, pane, reads) > 0)
    }

    /// Whether `key`'s lane has the file tree on (`WorkspaceView::explorer`).
    fn lane_explorer(&self, key: &WorkspaceKey) -> bool {
        self.workspace_views
            .as_ref()
            .and_then(|store| store.views.get(&key.0, &key.1))
            .is_some_and(|view| view.explorer)
    }

    /// How many of `tab`'s desk tabs the strip beside `pane` shows
    /// (`pair_shows`); the desk can stand only with one, and the snapshot
    /// publishes the number so the web asks for nothing the core refuses.
    pub(super) fn pair_shown_count(
        &self,
        key: &WorkspaceKey,
        tab: &str,
        pane: &str,
        reads: &PairReads,
    ) -> usize {
        self.view_layout_at(key, &Place::Tray(tab.to_owned()))
            .map_or(0, |layout| {
                layout
                    .displays()
                    .filter(|display| {
                        let owner = self.owner_pane_of(display, None, &reads.sessions);
                        self.pair_shows(pane, owner.as_deref(), display.last_focused_unix_ms)
                    })
                    .count()
            })
    }

    /// What the pair rules read of the machine and of `key`'s Views, once
    /// for a publish or an event: the live agents' sessions by pane, and the
    /// pane each View a terminal link opened belongs to now, each link's
    /// terminal looked up once (D-54).
    pub(super) fn pair_reads(&self, key: &WorkspaceKey) -> PairReads {
        PairReads {
            sessions: self.live_sessions(),
            links: self
                .view_displays(key)
                .filter_map(|display| {
                    self.link_pane_of(display)
                        .map(|pane| (display.id.clone(), pane))
                })
                .collect(),
        }
    }

    /// Whether `tab`'s desk of `key` is on screen while focus mode draws a
    /// pane of that tab: only beside it (`pair_desk`). `None` while the mode
    /// draws no pane there, where the lane's own state decides. The one rule
    /// the desk's drawing (`drawn_tray_layout`) and a View landing in view
    /// (`tray_in_view`) read, so an open lane under a pane drawn alone is
    /// never taken for a desk on screen.
    pub(super) fn pair_desk_drawn(&self, key: &WorkspaceKey, tab: &str) -> Option<bool> {
        self.pair_left_of(key, tab)
            .map(|_| self.pair_desk(key, tab).is_some())
    }

    /// Whether ⌘E or the rail's desk button folded the desk beside `pane`,
    /// drawn by focus mode on `tab` (`pair_desk_folded`).
    fn pair_desk_folded(&self, key: &WorkspaceKey, tab: &str, pane: &str) -> bool {
        self.workspace_views
            .as_ref()
            .and_then(|store| store.pair_desk_folded.as_ref())
            .is_some_and(|folded| folded.is_in(key, tab) && folded.pane == pane)
    }

    /// A View is opened, or chosen, onto `tab`'s desk while ⌘E folded it
    /// beside the pane focus mode draws: the desk stands again with that
    /// View in front, and the pane stays (D-21, D-57, D-63). Whether it was
    /// folded.
    pub(super) fn unfold_pair_desk(&mut self, key: &WorkspaceKey, tab: &str) -> bool {
        let Some(store) = self.workspace_views.as_mut() else {
            return false;
        };
        let folded = store
            .pair_desk_folded
            .as_ref()
            .is_some_and(|folded| folded.is_in(key, tab));
        if folded {
            store.pair_desk_folded = None;
            store.generation += 1;
        }
        folded
    }

    /// `pair_view_desk`: ⌘E in focus mode shows or folds the desk beside the
    /// pane it draws (D-57); folded, the pane is drawn alone at the body's
    /// full width. A desk with nothing the strip shows has nothing to stand,
    /// which the log records. Whether anything changed.
    pub(super) fn set_pair_desk(&mut self, payload: PairDeskPayload) -> bool {
        let Some(key) = self.front_workspace_key() else {
            return false;
        };
        let tab = self.front_tab(&key);
        let Some(pane) = self.pair_left_of(&key, &tab) else {
            crate::diagnostic!(serde_json::json!({
                "component": "pair_view", "kind": "pair_view.desk_without_mode",
            }));
            return false;
        };
        let reads = self.pair_reads(&key);
        if self.pair_desk_beside(&key, &tab, &pane, &reads) == payload.shown {
            return false;
        }
        // A desk with nothing the strip shows beside the pane, empty or only
        // folded tabs, has nothing to stand for (D-60, D-64); the web reads
        // the same count (`shown` on the pair) and asks for none.
        if payload.shown
            && !self.lane_explorer(&key)
            && self.pair_shown_count(&key, &tab, &pane, &reads) == 0
        {
            crate::diagnostic!(serde_json::json!({
                "component": "pair_view", "kind": "pair_view.desk_empty",
                "device": key.0, "tab": tab, "pane": pane,
            }));
            return false;
        }
        if let Some(store) = self.workspace_views.as_mut() {
            store.pair_desk_folded = (!payload.shown).then(|| PairLeft {
                key: key.clone(),
                tab,
                pane,
            });
            store.generation += 1;
        }
        true
    }

    /// The pane pair view draws on the left of `tab` while the mode is on,
    /// alone or beside the desk (`pair_desk`): the pane the operator last
    /// went to there while it is still in the tab, else, as after a restart
    /// or once that pane closed, the tab's keyboard pane.
    pub(super) fn pair_left_of(&self, key: &WorkspaceKey, tab: &str) -> Option<String> {
        let store = self.workspace_views.as_ref()?;
        if !store.views.pair.on {
            return None;
        }
        match store.pair_left.as_ref() {
            Some(left)
                if left.is_in(key, tab)
                    && self.pane_tab(key, &left.pane).as_deref() == Some(tab) =>
            {
                Some(left.pane.clone())
            }
            _ => self.tab_keyboard_pane(key, tab),
        }
    }

    /// The pane of `tab` that holds the keyboard now, on this machine or
    /// its device: the pane the operator chose, else the one the engine
    /// focuses.
    pub(super) fn tab_keyboard_pane(&self, key: &WorkspaceKey, tab: &str) -> Option<String> {
        let in_tab = |pane: &String| self.pane_tab(key, pane).as_deref() == Some(tab);
        if key.0 == self.node.as_str() {
            return self
                .look
                .focus()
                .map(str::to_owned)
                .filter(in_tab)
                .or_else(|| self.snapshot.focused.pane_id.clone().filter(in_tab));
        }
        self.snapshot
            .status
            .remote
            .iter()
            .find(|remote| remote.target_id == key.0)
            .and_then(|remote| remote.session.as_ref())
            .and_then(|session| session.focused_pane_id.clone())
            .filter(in_tab)
    }

    /// In pair view, a desk tab the operator brought in front that another
    /// agent of the drawn tab opened takes that agent's pane to the left; a
    /// tab nobody's agent opened leaves the left pane (B24, D-21).
    pub(super) fn follow_pair_front(&mut self, key: &WorkspaceKey, display_id: &str) {
        let Some(Place::Tray(tab)) = self.view_place(key, display_id) else {
            return;
        };
        let Some(left) = self.pair_desk(key, &tab) else {
            return;
        };
        let sessions = self.live_sessions();
        let Some(pane) = self
            .view_display(key, display_id)
            .and_then(|display| self.owner_pane_of(display, None, &sessions))
            .filter(|pane| {
                *pane != left && self.pane_tab(key, pane).as_deref() == Some(tab.as_str())
            })
        else {
            return;
        };
        self.show_pair(
            PairLeft {
                key: key.clone(),
                tab,
                pane: pane.clone(),
            },
            None,
        );
        // The pane on screen is the tab's keyboard pane, so ⇧⌘W, a split and
        // the sidebar reach it; the shell leaves the keys on the desk tab the
        // operator chose (`PaneView`).
        self.focus_tab_pane(key, &pane);
    }

    /// The pane a desk tab belongs to, the one rule the tab's path line,
    /// pair view's left pane and its folded tabs, and the pane's `N views`
    /// list read (B24, D-41): a card's owner (`detail_owner_pane`), else the
    /// pane of whoever opened it last, its agent or the pane whose link
    /// opened it (D-54); none for what the operator opened. `opener` is the
    /// opener's snapshot when the caller already holds it, and `sessions`
    /// the machine's live sessions by pane, read once by the caller.
    pub(super) fn owner_pane_of(
        &self,
        display: &crate::view_layout::Display,
        opener: Option<&crate::model::ViewOpenerSnapshot>,
        sessions: &[(String, SessionIdentity)],
    ) -> Option<String> {
        match display.card.as_ref() {
            // A session's tab is the session's it was pressed in, never its
            // own, so focus mode keeps that one at the left.
            Some(DetailItem::Session { .. }) => return self.link_pane_of(display),
            Some(card) => return self.detail_owner_pane_among(card, sessions),
            None => {}
        }
        let agent = match opener {
            Some(opener) => opener.pane_id.clone(),
            None => display
                .opener
                .as_ref()
                .and_then(|opener| self.view_opener_snapshot(opener).pane_id),
        };
        agent.or_else(|| self.link_pane_of(display))
    }

    /// The pane whose link opened `display` last (D-54), or, for a session's
    /// tab, the pane it was opened beside.
    fn link_pane_of(&self, display: &crate::view_layout::Display) -> Option<String> {
        display
            .link_terminal
            .as_ref()
            .and_then(|terminal| self.link_terminal_pane(terminal))
    }

    /// Whether focus mode's desk beside `left` shows `display` on its strip
    /// (D-60, narrowing D-41): one the left pane owns, its agent's or one
    /// its terminal's link opened, and one nobody's agent owns that the
    /// operator brought in front since the mode came on (an Explorer, ⌘P or
    /// ⌘K open, or a folded tab chosen). Every other agent's, in this Agent
    /// tab or another, and the operator's from before the mode, fold.
    /// `owner` is the display's owner, as `owner_pane_of` reads it.
    fn pair_shows(&self, left: &str, owner: Option<&str>, focused_at: u64) -> bool {
        match owner {
            Some(owner) => owner == left,
            None => self
                .workspace_views
                .as_ref()
                .is_some_and(|store| focused_at >= store.pair_since),
        }
    }

    /// The tabs of the drawn desk `root` its strip folds (`pair_shows`),
    /// read from the owner each display already carries.
    pub(super) fn pair_folded(
        &self,
        key: &WorkspaceKey,
        pair: &crate::model::PairViewSnapshot,
        root: &crate::model::ViewNodeSnapshot,
    ) -> Vec<String> {
        fn walk<'a>(
            node: &'a crate::model::ViewNodeSnapshot,
            out: &mut Vec<&'a crate::model::ViewDisplaySnapshot>,
        ) {
            match node {
                crate::model::ViewNodeSnapshot::Area(area) => out.extend(&area.displays),
                crate::model::ViewNodeSnapshot::Split(split) => {
                    walk(&split.first, out);
                    walk(&split.second, out);
                }
            }
        }
        let mut displays = Vec::new();
        walk(root, &mut displays);
        // Each tab's focus stamp, read from the desk's layout once.
        let stamps: std::collections::HashMap<&str, u64> = self
            .view_layout_at(key, &Place::Tray(pair.tab_id.clone()))
            .map(|layout| {
                layout
                    .displays()
                    .map(|display| (display.id.as_str(), display.last_focused_unix_ms))
                    .collect()
            })
            .unwrap_or_default();
        displays
            .into_iter()
            .filter(|display| {
                let focused_at = stamps.get(display.id.as_str()).copied().unwrap_or(0);
                !self.pair_shows(&pair.pane_id, display.owner_pane.as_deref(), focused_at)
            })
            .map(|display| display.id.clone())
            .collect()
    }

    /// After a View left the drawn desk with the mode still on: when the tab
    /// now in front of the desk's area in use is one the strip folds, the
    /// newest one it shows comes in front instead, so a close never puts
    /// another agent's tab, or the operator's from before the mode, in front
    /// (D-60). With none to show, the front stays as the layout chose it and
    /// the desk, holding nothing the strip shows, folds (`pair_desk_beside`);
    /// a View leaving never ends the mode (D-64, replacing D-46's end on the
    /// left pane's last View).
    pub(super) fn keep_pair_front_shown(&mut self) {
        let Some((key, tab, pane)) = self.published_pair() else {
            return;
        };
        if self.pair_left_of(&key, &tab).as_deref() != Some(pane.as_str()) {
            return;
        }
        let place = Place::Tray(tab);
        let sessions = self.live_sessions();
        let Some(layout) = self.view_layout_at(&key, &place) else {
            return;
        };
        let shows = |display: &crate::view_layout::Display| {
            let owner = self.owner_pane_of(display, None, &sessions);
            self.pair_shows(&pane, owner.as_deref(), display.last_focused_unix_ms)
        };
        let area = layout.active_area();
        let front = area.active.as_ref().and_then(|id| layout.display(id));
        if front.is_none_or(shows) {
            return;
        }
        let Some(next) = area
            .displays
            .iter()
            .filter(|display| shows(display))
            .max_by_key(|display| display.last_focused_unix_ms)
            .map(|display| display.id.clone())
        else {
            return;
        };
        let _ = self.change_view_layout(&key, &place, |layout, stamp| {
            layout.focus(&next, stamp).map(|changed| ((), changed))
        });
    }

    /// What pair view shows beside `pane` (B17, B19, D-49, D-54): of the
    /// Views its agent opened, those the operator opened from its terminal's
    /// links, and the record cards of its session the operator put on a
    /// desk, the one the operator last had in front, else the newest, so
    /// entering, coming back to the pane and leaving and entering again all
    /// show what the operator was looking at, as ⌘E's fold does (operator
    /// decision 2026-12-19, replacing D-49's unseen first); none for a pane
    /// with nothing to show, such as a shell or an agent that opened
    /// nothing, which is drawn alone (D-53). No card is opened for it.
    fn pair_content(&self, key: &WorkspaceKey, pane: &str, reads: &PairReads) -> Option<String> {
        let scope = self.session_scope_of_pane(pane);
        let own: Vec<&crate::view_layout::Display> =
            self.view_displays(key)
                .filter(|display| match &display.card {
                    Some(card @ DetailItem::Record { .. }) => {
                        self.detail_owner_pane_among(card, &reads.sessions)
                            .as_deref()
                            == Some(pane)
                    }
                    Some(_) => false,
                    None => {
                        scope.as_ref().is_some_and(|scope| {
                            display.openers.iter().any(|o| o.of_session(scope))
                        }) || reads.links.get(&display.id).map(String::as_str) == Some(pane)
                    }
                })
                .collect();
        own.iter()
            .max_by_key(|display| (display.last_focused_unix_ms, display.opened_stamp))
            .map(|display| display.id.clone())
    }

    /// The panes of `key`'s Agent tabs with a View to show beside the desk,
    /// by `pair_content`: the pane head's ◧ cell shows on
    /// these only, to keep the other heads quiet (D-53). It runs on each
    /// publish of the Workspace in front: the checkout's panes times its
    /// Views (at most `MAX_TRAYS` desks of `MAX_VIEW_DISPLAYS` and the
    /// shelf's), with the pair's reads taken once by the caller.
    pub(super) fn panes_with_views(&self, key: &WorkspaceKey, reads: &PairReads) -> Vec<String> {
        self.checkout_tabs(key)
            .flat_map(|tab| &tab.panes)
            .filter(|row| self.pair_content(key, &row.id, reads).is_some())
            .map(|row| row.id.clone())
            .collect()
    }

    /// The operator chose `pane`, from the sidebar, a pane chord or a
    /// click, on this machine or a device: while the mode is on it is drawn
    /// on the left with its own View on the right, so the two sides keep one
    /// owner (B25, D-09, D-45). A pane with nothing to show is drawn alone
    /// (D-53).
    pub(super) fn follow_pair_focus(&mut self, pane: &str) {
        if !self.pair_mode_on() {
            return;
        }
        let Some(key) = self
            .front_workspace_key()
            .filter(|key| self.pane_tab(key, pane).is_some())
            .or_else(|| self.pane_workspace_of(pane))
        else {
            return;
        };
        let Some(tab) = self.pane_tab(&key, pane) else {
            return;
        };
        self.follow_pair_to(key, tab, pane.to_owned());
    }

    /// After a selection moved the operator's look (`change_look`): while
    /// the mode is on and the tab in front is not the one pair view last
    /// drew, as after a tab switch, ⌃⇥ or a Workspace chosen in the sidebar,
    /// its keyboard pane goes to the left (D-45). A pane chosen inside the
    /// drawn tab is `follow_pair_focus`'s, and the engine's own focus moves
    /// nothing.
    pub(super) fn follow_pair_look(&mut self) {
        if !self.pair_mode_on() {
            return;
        }
        let Some(key) = self.front_workspace_key() else {
            return;
        };
        let tab = self.front_tab(&key);
        if tab == crate::workspace_views::PENDING_TRAY
            || self.workspace_views.as_ref().is_some_and(|store| {
                store
                    .pair_left
                    .as_ref()
                    .is_some_and(|left| left.is_in(&key, &tab))
            })
        {
            return;
        }
        let Some(pane) = self.tab_keyboard_pane(&key, &tab) else {
            return;
        };
        self.follow_pair_to(key, tab, pane);
    }

    /// `pane` of `tab` goes to the left, its View in front of the desk.
    fn follow_pair_to(&mut self, key: WorkspaceKey, tab: String, pane: String) {
        let left = PairLeft { key, tab, pane };
        if self
            .workspace_views
            .as_ref()
            .is_some_and(|store| store.pair_left.as_ref() == Some(&left))
        {
            return;
        }
        let content = self.pair_content(&left.key, &left.pane, &self.pair_reads(&left.key));
        self.show_pair(left, content);
    }
}
