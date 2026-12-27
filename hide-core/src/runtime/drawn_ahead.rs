//! What the core draws ahead of the engine (PRD instant-pane-topology D-05, D-07,
//! D-08): a created tab from the moment the engine names it, and each tab's pane
//! geometry line (`operations.rs`) as it will stand once the engine applies it.
//!
//! Both are laid over the session as it is ingested, after the session's
//! confirmations have read the engine's own layout, so every reader of the session
//! sees one layout and nothing drawn here can confirm what it predicts. The
//! core asks the coordinator for a republish whenever what is drawn changes
//! (`request_drawn_republish`), and the engine's own layout replaces each drawing when
//! it arrives.

use super::*;

/// How many created tabs can wait for their layout at once; the oldest is
/// dropped past it and logged (engineering 15).
const PROVISIONAL_TAB_LIMIT: usize = 8;
/// How long a created tab is drawn without the engine's layout before it is taken
/// back; the same bound as every operation stage.
const PROVISIONAL_TAB_TIMEOUT_MS: u64 = CLOSE_STAGE_TIMEOUT_MS;

/// A tab the engine acknowledged creating, pending until its ordered layout
/// arrives. When its workspace is already known, draw it as one pane (D-05).
#[derive(Clone, Debug)]
pub(super) struct ProvisionalTab {
    // Opening an owner may create a workspace too. Its identity is learned
    // from the session, never guessed from the returned tab or pane id.
    pub(super) workspace_id: Option<String>,
    /// The workspace as the project's opening read it, for a tab whose
    /// workspace opened with it: a session read before then lists neither.
    pub(super) opened: Option<crate::sidebar::SessionWorkspacePayload>,
    pub(super) tab_id: String,
    pub(super) pane_id: String,
    pub(super) cwd: String,
    pub(super) label: String,
    /// The stage record of the creation, when it has one.
    pub(super) timing_id: Option<String>,
    pub(super) recorded_at_unix_ms: u64,
}

impl Runtime {
    /// Lays everything drawn ahead of the engine over a session about to be
    /// ingested.
    pub(super) fn overlay_drawn_ahead(&mut self, payload: &mut SessionSnapshotPayload) {
        self.overlay_created_tabs(payload);
        self.overlay_geometry(payload);
    }

    /// Holds the acknowledged creation until the engine lays it out. A known
    /// workspace can draw it already; opening an owner waits for that identity.
    pub(super) fn draw_created_tab(&mut self, tab: ProvisionalTab) {
        if self
            .snapshot
            .pane_layouts
            .iter()
            .any(|layout| layout.tab_id == tab.tab_id)
            || self
                .provisional_tabs
                .iter()
                .any(|drawn| drawn.tab_id == tab.tab_id)
        {
            return;
        }
        self.hold_created_tab(tab);
        self.request_drawn_republish();
    }

    /// The first tab of a project just opened, whose `pane_id` the opening
    /// made, as `session`, the opening's own read, lists it.
    pub(super) fn opened_project_tab(
        session: &SessionSnapshotPayload,
        pane_id: &str,
    ) -> Option<ProvisionalTab> {
        let layout = session
            .layouts
            .iter()
            .find(|layout| layout.panes.iter().any(|pane| pane.pane_id == pane_id))?;
        let workspace = session
            .workspaces
            .iter()
            .find(|workspace| workspace.workspace_id == layout.workspace_id)?;
        let tab = session
            .tabs
            .iter()
            .find(|tab| tab.tab_id == layout.tab_id)?;
        Some(ProvisionalTab {
            workspace_id: Some(layout.workspace_id.clone()),
            opened: Some(workspace.clone()),
            tab_id: layout.tab_id.clone(),
            pane_id: pane_id.to_owned(),
            cwd: Self::pane_cwd(session, pane_id)?,
            label: tab.label.clone(),
            timing_id: None,
            recorded_at_unix_ms: unix_milliseconds(),
        })
    }

    /// Keeps `tab` over each session that does not list it yet.
    pub(super) fn hold_created_tab(&mut self, tab: ProvisionalTab) {
        if self.provisional_tabs.len() >= PROVISIONAL_TAB_LIMIT {
            let dropped = self.provisional_tabs.remove(0);
            crate::diagnostic!(serde_json::json!({
                "component": "tab_control",
                "kind": "tab.create.provisional_dropped",
                "tab_id": dropped.tab_id,
                "limit": PROVISIONAL_TAB_LIMIT,
            }));
        }
        self.provisional_tabs.push(tab);
    }

    pub(super) fn created_pane_awaits_layout(&self, pane_id: &str, checkout: &str) -> bool {
        self.created_pane_place(pane_id)
            .is_some_and(|(made_in, _)| made_in == checkout)
    }

    /// Where a pane Hide made sits before the engine's layout lists it, as the
    /// checkout it was made in, by path, and its tab: a created tab's own, or
    /// for a drawn split, its target's, which a fork's split shares with its
    /// source.
    pub(super) fn created_pane_place(&self, pane_id: &str) -> Option<(&str, &str)> {
        if let Some(tab) = self
            .provisional_tabs
            .iter()
            .find(|tab| tab.pane_id == pane_id)
        {
            return Some((tab.cwd.as_str(), tab.tab_id.as_str()));
        }
        let target =
            self.pane_operations
                .values()
                .find_map(|operation| match &operation.prediction {
                    Some(super::pane_prediction::Prediction::Split {
                        target, created, ..
                    }) if created == pane_id => Some(target.as_str()),
                    _ => None,
                })?;
        self.snapshot
            .navigator
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.checkouts)
            .find_map(|checkout| {
                checkout
                    .tabs
                    .iter()
                    .find(|tab| tab.panes.iter().any(|pane| pane.id == target))
                    .and_then(|tab| tab.id.as_deref())
                    .map(|tab_id| (checkout.path.as_str(), tab_id))
            })
    }

    /// Takes back a created tab whose pane its worker closed before the engine
    /// laid it out.
    pub(super) fn take_back_created_tab(&mut self, tab_id: &str) {
        let Some(index) = self
            .provisional_tabs
            .iter()
            .position(|tab| tab.tab_id == tab_id)
        else {
            return;
        };
        let tab = self.provisional_tabs.remove(index);
        crate::diagnostic!(serde_json::json!({
            "component": "tab_control",
            "kind": "tab.create.taken_back",
            "tab_id": tab.tab_id,
            "pane_id": tab.pane_id,
        }));
        self.request_drawn_republish();
    }

    /// The engine workspace that holds the checkout at `path`, as the session
    /// last reported it.
    pub(super) fn owner_workspace_of_path(&self, path: &str) -> Option<String> {
        self.snapshot
            .navigator
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.checkouts)
            .find(|checkout| checkout.path == path)
            .and_then(|checkout| checkout.owner_workspace_id.clone())
    }

    /// Takes back a created tab the engine's layout has not shown within its
    /// bound, and says whether one went.
    pub(super) fn expire_provisional_tabs(&mut self, now_unix_ms: u64) -> bool {
        let before = self.provisional_tabs.len();
        self.provisional_tabs.retain(|tab| {
            let live =
                now_unix_ms.saturating_sub(tab.recorded_at_unix_ms) < PROVISIONAL_TAB_TIMEOUT_MS;
            if !live {
                crate::diagnostic!(serde_json::json!({
                    "component": "tab_control",
                    "kind": "tab.create.layout_late",
                    "tab_id": tab.tab_id,
                    "pane_id": tab.pane_id,
                }));
            }
            live
        });
        let expired = self.provisional_tabs.len() != before;
        if expired {
            self.request_drawn_republish();
        }
        expired
    }

    /// A created tab with no layout in the session yet gets its tab row, a
    /// one-pane layout the size of its workspace's other tabs, and a pane row
    /// with the folder it was created in. A tab the session already lays out
    /// is the engine's from now on.
    fn overlay_created_tabs(&mut self, payload: &mut SessionSnapshotPayload) {
        if self.provisional_tabs.is_empty() {
            return;
        }
        self.provisional_tabs.retain(|tab| {
            !payload
                .layouts
                .iter()
                .any(|layout| layout.tab_id == tab.tab_id)
        });
        let now = unix_milliseconds();
        self.expire_provisional_tabs(now);
        for tab in self.provisional_tabs.clone() {
            let Some(workspace_id) = tab.workspace_id else {
                continue;
            };
            if let Some(opened) = tab.opened
                && !payload
                    .workspaces
                    .iter()
                    .any(|row| row.workspace_id == workspace_id)
            {
                payload.workspaces.push(opened);
            }
            if !payload.tabs.iter().any(|row| row.tab_id == tab.tab_id) {
                let number = payload
                    .tabs
                    .iter()
                    .filter(|row| row.workspace_id == workspace_id)
                    .map(|row| row.number)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);
                payload.tabs.push(crate::sidebar::SessionTabPayload {
                    number,
                    tab_id: tab.tab_id.clone(),
                    workspace_id: workspace_id.clone(),
                    label: tab.label.clone(),
                });
            }
            let area = payload
                .layouts
                .iter()
                .find(|layout| layout.workspace_id == workspace_id)
                .map(|layout| layout.area)
                .unwrap_or(crate::sidebar::SessionLayoutRect {
                    x: 0,
                    y: 0,
                    width: 80,
                    height: 24,
                });
            payload.layouts.push(crate::sidebar::SessionLayoutPayload {
                workspace_id,
                tab_id: tab.tab_id.clone(),
                zoomed: false,
                area,
                focused_pane_id: tab.pane_id.clone(),
                panes: vec![crate::sidebar::SessionLayoutPanePayload {
                    pane_id: tab.pane_id.clone(),
                    rect: area,
                }],
                splits: Vec::new(),
            });
            if !payload.panes.iter().any(|pane| pane.pane_id == tab.pane_id) {
                payload.panes.push(crate::sidebar::SessionPanePayload {
                    start_claim: None,
                    terminal_id: None,
                    failed_terminal_id: None,
                    conversation_kept: false,
                    foreground_process: None,
                    no_agent: None,
                    pane_id: tab.pane_id.clone(),
                    tokens: Default::default(),
                    cwd: Some(tab.cwd.clone()),
                    label: None,
                    terminal_title: None,
                });
            }
            if let Some(id) = tab.timing_id.as_deref() {
                self.op_timings.predicted(id);
            }
        }
    }

    /// Lays every tab's line over a session about to be ingested (D-07): a
    /// tab with predictions gets its predicted layout, and a split's new
    /// pane gets a pane row with its target's cwd and nothing the engine has not
    /// said. A terminal's grid follows the drawn rectangle at once (PRD
    /// grid-ahead-of-herdr D-03): the PTY size is the controller's to set,
    /// never the engine's layout's, so nothing here holds a resize.
    ///
    /// The caller runs it after the session's confirmations have read the engine's
    /// own layout, so nothing Hide drew can confirm an operation.
    /// Takes the engine's layout of this pass as confirmed for every tab with
    /// an operation in its line, before the pass settles any: what a settled
    /// operation lets go is sent and judged on it. `overlay_geometry` keeps
    /// it for the tabs still drawn ahead.
    pub(super) fn confirm_engine_layouts(&mut self, payload: &SessionSnapshotPayload) {
        for layout in &payload.layouts {
            let in_line = self
                .pane_operations
                .values()
                .any(|operation| operation.scope_id == layout.tab_id)
                || self
                    .close_operations
                    .values()
                    .any(|operation| operation.scope_id == layout.tab_id);
            if !in_line {
                continue;
            }
            if let Ok(confirmed) = crate::live::project_layout(layout) {
                self.confirmed_layouts
                    .insert(layout.tab_id.clone(), confirmed);
            }
        }
    }

    fn overlay_geometry(&mut self, payload: &mut SessionSnapshotPayload) {
        let mut scopes = self
            .pane_operations
            .values()
            .filter(|operation| operation.prediction.is_some())
            .map(|operation| operation.scope_id.clone())
            .collect::<HashSet<_>>();
        scopes.extend(
            self.close_operations
                .values()
                .filter(|operation| {
                    matches!(
                        operation.phase.as_str(),
                        "preparing" | "transmitting" | "awaiting_topology"
                    ) && operation.leaving_tab().is_none()
                })
                .map(|operation| operation.scope_id.clone()),
        );
        let mut drawn_closes = HashMap::new();
        let mut confirmed = HashMap::new();
        for scope_id in scopes {
            // A closing pane leaves the canvas only (`draw_closes`): its row,
            // its session and its read state stay until the engine confirms, so
            // the close can still record it and a refusal finds it intact.
            let (closes, predictions): (Vec<_>, Vec<_>) = self
                .geometry_predictions(&scope_id)
                .into_iter()
                .partition(|prediction| {
                    matches!(prediction, super::pane_prediction::Prediction::Close { .. })
                });
            let Some(index) = payload
                .layouts
                .iter()
                .position(|layout| layout.tab_id == scope_id)
            else {
                continue;
            };
            // What the engine confirmed, which the next request is predicted on.
            if let Ok(layout) = crate::live::project_layout(&payload.layouts[index]) {
                confirmed.insert(scope_id.clone(), layout);
            }
            let overlaid = super::pane_prediction::overlay_session_layout(
                &payload.layouts[index],
                &predictions,
            );
            if overlaid.is_none() && closes.is_empty() {
                continue;
            }
            if !closes.is_empty() {
                drawn_closes.insert(scope_id.clone(), closes);
            }
            self.mark_geometry_drawn(&scope_id);
            let Some(overlaid) = overlaid else {
                continue;
            };
            for prediction in &predictions {
                let super::pane_prediction::Prediction::Split {
                    target, created, ..
                } = prediction
                else {
                    continue;
                };
                if payload.panes.iter().any(|pane| pane.pane_id == *created) {
                    continue;
                }
                let cwd = payload
                    .panes
                    .iter()
                    .find(|pane| pane.pane_id == *target)
                    .and_then(|pane| pane.cwd.clone());
                payload.panes.push(crate::sidebar::SessionPanePayload {
                    start_claim: None,
                    terminal_id: None,
                    failed_terminal_id: None,
                    conversation_kept: false,
                    foreground_process: None,
                    no_agent: None,
                    pane_id: created.clone(),
                    tokens: Default::default(),
                    cwd,
                    label: None,
                    terminal_title: None,
                });
            }
            payload.layouts[index] = overlaid;
        }
        self.drawn_closes = drawn_closes;
        self.confirmed_layouts = confirmed;
    }

    /// The stage records of the tab's predictions are drawn with the next
    /// snapshot the browser reads.
    fn mark_geometry_drawn(&mut self, scope_id: &str) {
        let drawn = self
            .pane_operations
            .values()
            .filter(|operation| operation.scope_id == scope_id && operation.prediction.is_some())
            .map(|operation| operation.id.clone())
            .chain(
                self.close_operations
                    .values()
                    .filter(|operation| operation.scope_id == scope_id)
                    .map(|operation| super::op_timing::pane_close_op_id(&operation.request.key)),
            )
            .collect::<Vec<_>>();
        for id in drawn {
            self.op_timings.predicted(&id);
        }
    }

    /// `layout` less the panes a close is taking away (D-07): the canvas
    /// shows the sibling in the closed pane's place at once.
    pub(super) fn draw_closes(&self, layout: PaneLayoutSnapshot) -> PaneLayoutSnapshot {
        match self.drawn_closes.get(&layout.tab_id) {
            Some(closes) => super::pane_prediction::predict(&layout, closes),
            None => layout,
        }
    }
}
