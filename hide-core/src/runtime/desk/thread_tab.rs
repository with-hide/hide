//! Where a session a bot thread started goes (operator decision 2026-12-04,
//! ADR 0066): its bot's group in the session's checkout, one group per bot
//! named after it, and in that group the thread's one tab, which the
//! thread's first session there makes and every later one is split into.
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
    /// full); asked again after the relocation interval.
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
    /// started, goes now; see the module. A session the operator closed, or
    /// moved out of its bot's group once it was placed, stays where they
    /// left it, and so does one an older Hide placed in the group every bot
    /// shared: it moves to its own bot's group without an engine move.
    pub(in crate::runtime) fn desk_thread_place(&mut self, pane: &str, thread: u64) -> ThreadPlace {
        let Some(bot) = self.desk_thread_bot(thread) else {
            return ThreadPlace::Settled;
        };
        let Some(mark) = self.desk_job_mark_of_pane(pane) else {
            return ThreadPlace::Settled;
        };
        if mark.closed || mark.moved_out || self.desk_pane_closed(pane) {
            return ThreadPlace::Settled;
        }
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
            (Standing::Own, Some(_)) => ThreadPlace::Settled,
            // In its bot's group, its thread's tab closed or never made.
            (Standing::Own, None) => {
                self.desk_adopt_thread_tab(&path, &tab, &bot, thread);
                ThreadPlace::Settled
            }
            // Placed once and taken out since: the operator's move.
            (Standing::Operator, _) if mark.grouped => ThreadPlace::Settled,
            (Standing::Operator, Some(thread_tab)) => {
                match self.desk_thread_halved(&thread_tab, thread) {
                    Some((target, down)) => ThreadPlace::Join(ThreadJoin {
                        tab: thread_tab,
                        target,
                        down,
                    }),
                    // Its layout is not read yet.
                    None => ThreadPlace::Unread,
                }
            }
            // The thread's first session here, or the first after its tab
            // closed, makes its tab; an older Hide's tab of it moves to its
            // own bot's group as it is.
            (_, _) => {
                if self.desk_tab_to_thread(&path, &tab, &bot, thread) {
                    ThreadPlace::Settled
                } else {
                    ThreadPlace::Retry
                }
            }
        }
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

    /// The mark of the job of Hide Bot's whose session is in `pane`, with
    /// what it says of a pane before this one reset, as the jobs' pass
    /// reads it (`refresh_desk_jobs`); none for a pane no spawn of Hide
    /// Bot's opened.
    fn desk_job_mark_of_pane(&self, pane: &str) -> Option<crate::desk::JobMark> {
        let ledger = self.delivery_state().ok()?;
        let owners: std::collections::HashSet<&str> = ledger
            .agents
            .iter()
            .filter(|agent| agent.actor.desk_owned())
            .map(|agent| agent.id.as_str())
            .collect();
        let spawn = ledger.spawns.iter().rev().find(|spawn| {
            owners.contains(spawn.parent.as_str())
                && spawn.machine.is_none()
                && spawn
                    .child
                    .as_ref()
                    .and_then(|child| ledger.agents.iter().find(|agent| &agent.id == child))
                    .map(|agent| agent.actor.pane_id.as_str())
                    .or(spawn.pane.as_deref())
                    == Some(pane)
        })?;
        let mut mark = self.desk_mark(&spawn.intent).cloned().unwrap_or_default();
        if mark.pane.as_deref().is_some_and(|before| before != pane) {
            mark.grouped = false;
            mark.moved_out = false;
        }
        Some(mark)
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
    /// without changing the screen in front (PRD desk-2-ui B20): the group in
    /// front stays, unless the tab is the one it shows, which the front then
    /// follows into the group rather than leaving the screen to another tab
    /// or to none.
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
        // A move selects its target group; only the tab on screen keeps that.
        if !(moved && shown) {
            view.agent_groups.selected = selected;
        }
        if moved && view.thread_tab(bot, thread).is_none() {
            // The tab is in the group now, so this cannot be refused.
            let _ = view.set_thread_tab(bot, thread, tab);
        }
        self.prune_agent_group_canvases(&key);
        self.persist_workspace_views();
        moved
    }

    /// `tab`, in bot `bot`'s group, becomes thread `thread`'s tab.
    fn desk_adopt_thread_tab(&mut self, path: &str, tab: &str, bot: &str, thread: u64) {
        let Some(view) = self
            .workspace_views
            .as_mut()
            .and_then(|store| store.views.get_mut(self.node.as_str(), path))
        else {
            return;
        };
        if view.set_thread_tab(bot, thread, tab).is_ok() {
            self.persist_workspace_views();
        }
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
        let started: Vec<&str> = self
            .desk
            .threads
            .line(thread)
            .map(|line| {
                line.spawned
                    .iter()
                    .map(|spawned| spawned.intent.as_str())
                    .collect()
            })
            .unwrap_or_default();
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
            started.iter().position(|started| *started == intent)
        };
        halved(
            &layout.root,
            |pane| self.terminal_sizes.get(pane).copied(),
            age,
        )
    }
}

/// The pane of a thread's tab its next session halves (operator decision
/// 2026-12-04, drawing 3-b): the one with the largest share of the tab, the
/// newest of equal ones (`age`, the order the thread started them in; a pane
/// it did not start is older than every one it did), cut across its long
/// side, so downward when it is taller than wide. A terminal cell is about
/// twice as tall as it is wide, so a pane is wider than tall when its
/// columns are at least twice its rows. `cells` is a pane's (rows, columns)
/// as its window measured it; a tab whose panes no window measured is taken
/// at [`UNMEASURED_TAB`].
fn halved(
    root: &PaneLayoutNodeSnapshot,
    cells: impl Fn(&str) -> Option<(u16, u16)>,
    age: impl Fn(&str) -> Option<usize>,
) -> Option<(String, bool)> {
    let mut leaves = Vec::new();
    shares(root, 1.0, 1.0, &mut leaves);
    // The tab's size in cells, from any pane a window measured.
    let (columns, rows) = leaves
        .iter()
        .find_map(|(pane, width, height)| {
            let (rows, columns) = cells(pane)?;
            Some((f64::from(columns) / width, f64::from(rows) / height))
        })
        .unwrap_or(UNMEASURED_TAB);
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
        // A window measured the panes as the drawing numbers them.
        let measured = |rows, columns| move |_: &str| Some((rows, columns));
        let one = pane("s1");
        assert_eq!(
            halved(&one, measured(44, 160), age),
            Some(("s1".into(), false))
        );
        let two = split(Right, pane("s1"), pane("s2"));
        assert_eq!(
            halved(&two, measured(44, 80), age),
            Some(("s2".into(), true))
        );
        let three = split(Right, pane("s1"), split(Down, pane("s2"), pane("s3")));
        assert_eq!(
            halved(&three, measured(44, 80), age),
            Some(("s1".into(), true))
        );
        let four = split(
            Right,
            split(Down, pane("s1"), pane("s4")),
            split(Down, pane("s2"), pane("s3")),
        );
        assert_eq!(
            halved(&four, measured(21, 80), age),
            Some(("s4".into(), false))
        );
        // A tab no window measured reads the same at a window's usual shape.
        let unmeasured = |_: &str| None;
        assert_eq!(halved(&two, unmeasured, age), Some(("s2".into(), true)));
        // A pane the thread did not start is older than every one it did.
        let foreign = split(Right, pane("shell"), pane("s1"));
        assert_eq!(halved(&foreign, unmeasured, age), Some(("s1".into(), true)));
    }
}
