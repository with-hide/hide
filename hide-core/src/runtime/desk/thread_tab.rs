//! Where a session a bot thread started goes (operator decision 2026-12-04,
//! ADR 0066): its bot's group in the session's checkout, one group per bot
//! named after it, and in that group the thread's one tab, which the
//! thread's first session there makes and every later one is split into.
//! A session the thread handed off, a mission's Conductor, goes there too,
//! by the spawn the thread made for it (`Runtime::bot_starts`): who started
//! it, not whose it is, since a Conductor stays the operator's (D-39).
//!
//! The step that moves a delegated child to its own tab asks this module
//! for that target (`Runtime::relocate_delegated_child_panes`), so a pane is
//! placed by one step: a tab's group is the core's own and moves here at
//! once, while a pane joining the thread's tab is an engine move that step
//! asks for, one per tab at a time.

use serde_json::json;

use super::super::Runtime;
use crate::model::{PaneLayoutDirection, PaneLayoutNodeSnapshot};

/// What a bot thread's session needs next.
pub(in crate::runtime) enum ThreadPlace {
    /// It is where it goes, or not Hide's to move.
    Settled,
    /// The engine moves it into its thread's tab.
    Join(ThreadJoin),
    /// Its thread tab's layout is not read yet: the frame that brings it
    /// runs the placing step again, which places it then.
    Unread,
    /// Its tab could not join its bot's group (the checkout's groups are
    /// full) or become its thread's tab; asked again after the relocation
    /// interval.
    Retry,
}

/// A session joining its thread's tab: the engine moves the pane beside
/// `target` in `tab`, below it when `down`, else to its right.
pub(in crate::runtime) struct ThreadJoin {
    pub(in crate::runtime) tab: String,
    pub(in crate::runtime) target: String,
    pub(in crate::runtime) down: bool,
}

/// Where a job's tab stands for its bot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime) enum Standing {
    /// In its own bot's group.
    Own,
    /// In another bot's group: on the first start after an update, the one
    /// group an older Hide kept for every bot, read as the default bot's.
    OtherBot,
    /// Among the operator's own tabs, ungrouped or in a group of theirs.
    Operator,
}

/// The size a tab no window measured is taken to have, in columns and
/// rows, to tell a pane's long side: a window's usual shape.
const UNMEASURED_TAB: (f64, f64) = (160.0, 44.0);

impl Runtime {
    /// Where the session in `pane` of this machine, which thread `thread`
    /// started by the spawn `intent`, goes now; see the module. Once Hide
    /// placed it, it stays wherever the operator puts it, and so does a
    /// session they closed or moved out of the group an older Hide kept for
    /// every bot. One an older Hide placed in that group is handed to its own
    /// bot's group by membership when it is its thread's first there, and
    /// joins its thread's tab when the thread has one.
    pub(in crate::runtime) fn desk_thread_place(
        &mut self,
        pane: &str,
        thread: u64,
        intent: &str,
    ) -> ThreadPlace {
        let mut mark = self.desk_mark(intent).cloned().unwrap_or_default();
        mark.follow_pane(pane);
        if mark.bot_placed || mark.closed || mark.moved_out || self.desk_pane_closed(pane) {
            return ThreadPlace::Settled;
        }
        let Some(bot) = self.desk_thread_bot(thread) else {
            return ThreadPlace::Settled;
        };
        let Some((path, tab, standing)) = self.desk_job_standing(pane, &bot) else {
            return ThreadPlace::Settled;
        };
        let thread_tab = self
            .workspace_views
            .as_ref()
            .and_then(|store| store.views.get(self.node.as_str(), &path))
            .and_then(|view| view.thread_tab(&bot, thread))
            .map(str::to_owned);
        match (standing, thread_tab) {
            (Standing::Own, Some(thread_tab)) if thread_tab == tab => {
                self.desk_placed(intent, pane);
                ThreadPlace::Settled
            }
            // In its bot's group, its thread's tab closed or never made.
            (Standing::Own, None) => {
                if !self.desk_adopt_thread_tab(&path, &tab, &bot, thread) {
                    return ThreadPlace::Retry;
                }
                self.desk_placed(intent, pane);
                ThreadPlace::Settled
            }
            // An older Hide placed it and the operator took it out since.
            (Standing::Operator, _) if mark.grouped => ThreadPlace::Settled,
            // A later session of the thread, wherever it opened: in a tab of
            // its own, or in one an older Hide gave it in a bot's group.
            (_, Some(thread_tab)) => match self.desk_thread_halved(&thread_tab, thread) {
                Some((target, down)) => ThreadPlace::Join(ThreadJoin {
                    tab: thread_tab,
                    target,
                    down,
                }),
                // Its layout is not read yet.
                None => ThreadPlace::Unread,
            },
            // The thread's first session here, or the first after its tab
            // closed, makes its tab; an older Hide's tab of it moves to its
            // own bot's group as it is.
            (_, None) => {
                if !self.desk_tab_to_thread(&path, &tab, &bot, thread) {
                    return ThreadPlace::Retry;
                }
                self.desk_placed(intent, pane);
                ThreadPlace::Settled
            }
        }
    }

    /// Records that Hide placed the session in `pane`, which the spawn
    /// `intent` started, as it places it: the operator can move it on before
    /// the jobs' pass reads its group (`refresh_desk_jobs`), and that move is
    /// theirs.
    fn desk_placed(&mut self, intent: &str, pane: &str) {
        let mark = self.desk_mark_mut(intent);
        mark.follow_pane(pane);
        mark.grouped = true;
        mark.bot_placed = true;
        mark.changed_at_ms = crate::links::now_ms();
        self.save_desk();
    }

    /// Every bot group follows its bot (`WorkspaceView::follow_bots`): its
    /// name, and its delete. Asked when a bot is renamed or deleted and as
    /// Hide Bot starts; never while the bot list is unread, which would read
    /// every bot as gone.
    pub(in crate::runtime) fn desk_follow_bots(&mut self) {
        let Some(names) = self.desk.bots.names() else {
            return;
        };
        let Some(store) = self.workspace_views.as_mut() else {
            return;
        };
        let moved: Vec<(String, String)> = store
            .views
            .workspaces
            .iter_mut()
            .filter_map(|view| {
                view.follow_bots(|bot| names.get(bot).cloned())
                    .then(|| (view.device_id.clone(), view.path.clone()))
            })
            .collect();
        if moved.is_empty() {
            return;
        }
        for key in &moved {
            self.prune_agent_group_canvases(key);
        }
        self.persist_workspace_views();
    }

    /// The checkout path and tab holding `pane` on this machine, and where
    /// that tab stands for bot `bot`.
    pub(in crate::runtime) fn desk_job_standing(
        &self,
        pane: &str,
        bot: &str,
    ) -> Option<(String, String, Standing)> {
        let (checkout_id, tab) = self.checkout_tab_holding_pane(pane)?;
        let path = self
            .catalog_workspaces()
            .filter(|workspace| workspace.device_id == self.node.as_str())
            .flat_map(|workspace| &workspace.checkouts)
            .find(|checkout| checkout.id == checkout_id)?
            .path
            .clone();
        let view = self
            .workspace_views
            .as_ref()?
            .views
            .get(self.node.as_str(), &path)?;
        let group = view.agent_tab_group(&tab)?;
        let standing = match group.and_then(|id| {
            view.agent_groups
                .items
                .iter()
                .find(|item| item.id == id)?
                .bot
                .as_deref()
        }) {
            Some(owner) if owner == bot => Standing::Own,
            Some(_) => Standing::OtherBot,
            None => Standing::Operator,
        };
        Some((path, tab, standing))
    }

    /// Puts `tab` in bot `bot`'s group of its checkout, made when missing,
    /// and makes it thread `thread`'s tab there unless the thread has one,
    /// without changing the group in front (PRD desk-2-ui B20): the
    /// operator's own tabs stay in front even when the tab was the one they
    /// showed, which then shows another of theirs or none (operator decision
    /// 2026-12-13, replacing with-hide/hide-private#466's follow).
    fn desk_tab_to_thread(&mut self, path: &str, tab: &str, bot: &str, thread: u64) -> bool {
        let Some(name) = self.desk.bots.list.get(bot).map(|bot| bot.name.clone()) else {
            return false;
        };
        let key = (self.node.as_str().to_owned(), path.to_owned());
        let Some(store) = self.workspace_views.as_mut() else {
            return false;
        };
        let view = store.views.entry(&key.0, &key.1);
        let selected = view.agent_groups.selected.clone();
        let shown = view.selected_agent_layout().active() == Some(tab);
        let group = match view.ensure_bot_group(bot, &name) {
            Ok(id) => id,
            Err(error) => {
                view.agent_groups.selected = selected;
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.group_refused",
                    "checkout": path,
                    "bot": bot,
                    "error": format!("{error:?}"),
                }));
                return false;
            }
        };
        let moved = view
            .move_agent_to_group(tab, Some(&group), super::super::unix_milliseconds())
            .is_ok();
        // A move selects its target group; the group in front stays.
        view.agent_groups.selected = selected;
        if moved && view.thread_tab(bot, thread).is_none() {
            // The tab is in the group now, so this cannot be refused.
            let _ = view.set_thread_tab(bot, thread, tab);
        }
        // The tab on screen left the operator's tabs: the screen shows the
        // tab their area shows now, or none, so the keyboard's pane leaves it
        // too and nothing follows it into the bot's group.
        let live = (moved && shown)
            .then(|| view.selected_agent_layout().active().map(str::to_owned))
            .flatten()
            .filter(|id| !view.agent_groups.drafts.contains(id));
        self.prune_agent_group_canvases(&key);
        self.persist_workspace_views();
        if moved && shown && self.front_workspace_key().as_ref() == Some(&key) {
            self.show_agent_workspace_tab(&key, live);
        }
        moved
    }

    /// `tab`, in bot `bot`'s group, becomes thread `thread`'s tab; false
    /// when it could not.
    fn desk_adopt_thread_tab(&mut self, path: &str, tab: &str, bot: &str, thread: u64) -> bool {
        let Some(view) = self
            .workspace_views
            .as_mut()
            .and_then(|store| store.views.get_mut(self.node.as_str(), path))
        else {
            return false;
        };
        let adopted = view.set_thread_tab(bot, thread, tab).is_ok();
        if adopted {
            self.persist_workspace_views();
        }
        adopted
    }

    /// A window measured `pane` at `rows` by `columns`: the size of the tab
    /// holding it, read through the pane's share of the tab's layout as it
    /// stands now (the whole tab while zoomed), is what a later join of that
    /// tab is cut by ([`halved`]); it is kept by the tab, so a pane that then
    /// moves carries no measure into another. Measured once per size the
    /// window reports, so a drag adds one walk of the tab's layout per report.
    pub(in crate::runtime) fn measure_pane_tab(&mut self, pane: &str, (rows, columns): (u16, u16)) {
        let Some(layout) = self.layout_holding_pane(pane) else {
            return;
        };
        let share = if layout.zoomed {
            Some((1.0, 1.0))
        } else {
            let mut leaves = Vec::new();
            shares(&layout.root, 1.0, 1.0, &mut leaves);
            leaves
                .into_iter()
                .find(|(leaf, _, _)| *leaf == pane)
                .map(|(_, width, height)| (width, height))
        };
        let Some((width, height)) = share.filter(|(width, height)| *width > 0.0 && *height > 0.0)
        else {
            return;
        };
        let tab = layout.tab_id.clone();
        self.tab_cells
            .insert(tab, (f64::from(columns) / width, f64::from(rows) / height));
    }

    /// The pane of thread `thread`'s tab `tab` its next session halves, and
    /// whether downward; see [`halved`]. The thread's sessions are aged by
    /// the order it started them in.
    fn desk_thread_halved(&self, tab: &str, thread: u64) -> Option<(String, bool)> {
        let layout = self
            .snapshot
            .pane_layouts
            .iter()
            .find(|layout| layout.tab_id == tab)?;
        let ledger = self.delivery_state().ok();
        let age = |pane: &str| -> Option<usize> {
            let ledger = ledger.as_ref()?;
            let agent = ledger
                .agents
                .iter()
                .find(|agent| !agent.ended && agent.actor.pane_id == pane)?;
            let intent = ledger
                .spawns
                .iter()
                .find(|spawn| spawn.child.as_deref() == Some(agent.id.as_str()))?
                .intent
                .as_str();
            self.desk.thread_started_at(thread, intent)
        };
        halved(&layout.root, self.tab_cells.get(tab).copied(), age)
    }
}

/// The pane of a thread's tab its next session halves (operator decision
/// 2026-12-04, drawing 3-b): the one with the largest share of the tab, the
/// newest of equal ones (`age`, the order the thread started them in; a pane
/// it did not start is older than every one it did), cut across its long
/// side, so downward when it is taller than wide. A terminal cell is about
/// twice as tall as it is wide, so a pane is wider than tall when its
/// columns are at least twice its rows. `tab` is the tab's (columns, rows)
/// as a window measured one of its panes while in it, read through that
/// pane's share at that time (`Runtime::measure_pane_tab`); a tab no window
/// measured is taken at [`UNMEASURED_TAB`].
fn halved(
    root: &PaneLayoutNodeSnapshot,
    tab: Option<(f64, f64)>,
    age: impl Fn(&str) -> Option<usize>,
) -> Option<(String, bool)> {
    let mut leaves = Vec::new();
    shares(root, 1.0, 1.0, &mut leaves);
    let (columns, rows) = tab.unwrap_or(UNMEASURED_TAB);
    let (pane, width, height) = leaves.into_iter().max_by(|a, b| {
        let (left, right) = (a.1 * a.2, b.1 * b.2);
        if (left - right).abs() > 1e-6 {
            return left.total_cmp(&right);
        }
        age(a.0)
            .map_or(-1, |age| age as i64)
            .cmp(&age(b.0).map_or(-1, |age| age as i64))
    })?;
    Some((pane.to_owned(), width * columns < 2.0 * height * rows))
}

/// Each pane of the tree with its share of the tab's width and height.
fn shares<'a>(
    node: &'a PaneLayoutNodeSnapshot,
    width: f64,
    height: f64,
    leaves: &mut Vec<(&'a str, f64, f64)>,
) {
    match node {
        PaneLayoutNodeSnapshot::Pane { pane_id } => leaves.push((pane_id, width, height)),
        PaneLayoutNodeSnapshot::Split {
            direction,
            ratio,
            first,
            second,
        } => {
            let ratio = f64::from(*ratio).clamp(0.0, 1.0);
            match direction {
                PaneLayoutDirection::Right => {
                    shares(first, width * ratio, height, leaves);
                    shares(second, width * (1.0 - ratio), height, leaves);
                }
                PaneLayoutDirection::Down => {
                    shares(first, width, height * ratio, leaves);
                    shares(second, width, height * (1.0 - ratio), leaves);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(id: &str) -> PaneLayoutNodeSnapshot {
        PaneLayoutNodeSnapshot::Pane {
            pane_id: id.to_owned(),
        }
    }

    fn split(
        direction: PaneLayoutDirection,
        first: PaneLayoutNodeSnapshot,
        second: PaneLayoutNodeSnapshot,
    ) -> PaneLayoutNodeSnapshot {
        PaneLayoutNodeSnapshot::Split {
            direction,
            ratio: 0.5,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    /// The drawing's 160 x 44 tab and its five sessions s1..s5, each the
    /// thread's next: the pane each new one halves and which way, as the
    /// drawing (3-b) shows them.
    #[test]
    fn a_new_session_halves_the_largest_pane_across_its_long_side_newest_first() {
        use PaneLayoutDirection::{Down, Right};
        let age = |pane: &str| pane.strip_prefix('s').and_then(|n| n.parse().ok());
        // A window measured the drawing's tab.
        let measured = Some((160.0, 44.0));
        let one = pane("s1");
        assert_eq!(halved(&one, measured, age), Some(("s1".into(), false)));
        let two = split(Right, pane("s1"), pane("s2"));
        assert_eq!(halved(&two, measured, age), Some(("s2".into(), true)));
        let three = split(Right, pane("s1"), split(Down, pane("s2"), pane("s3")));
        assert_eq!(halved(&three, measured, age), Some(("s1".into(), true)));
        let four = split(
            Right,
            split(Down, pane("s1"), pane("s4")),
            split(Down, pane("s2"), pane("s3")),
        );
        assert_eq!(halved(&four, measured, age), Some(("s4".into(), false)));
        // A tab no window measured reads the same at a window's usual shape.
        let unmeasured = None;
        assert_eq!(halved(&two, unmeasured, age), Some(("s2".into(), true)));
        // A pane the thread did not start is older than every one it did.
        let foreign = split(Right, pane("shell"), pane("s1"));
        assert_eq!(halved(&foreign, unmeasured, age), Some(("s1".into(), true)));
    }
}
