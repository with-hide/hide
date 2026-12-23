//! Which connected clients are looking at a screen whose data costs the core a
//! probe.
//!
//! The core keeps one runtime-wide flag for the Settings agents tab
//! (`ai_settings.observing`): while it is set, the provider probe and the hook
//! diagnosis run on the coordinator. One browser tab closing that screen must
//! not stop another tab's, and a tab that disconnects without saying so must
//! not leave the probe running, so the daemon owns the flag and each
//! connection only owns its own demand.

use hide_core::links::ledger::BacklogOriginIdentity;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Takes a hold's lock whether or not a caller's callback panicked under it.
/// Every callback here (`announce`, `close`, `dispatch`) runs while the lock
/// is held, and each hold changes its set before it calls out, so the set
/// stays valid after a panic; refusing every later caller would turn one
/// failed callback into a daemon that panics on each connection event.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
pub struct ObservationDemand {
    observers: Mutex<HashSet<u64>>,
}

impl ObservationDemand {
    /// Records one connection's demand. When that changes the aggregate,
    /// `announce` receives the flag the core should now hold, called while the
    /// demand is still locked, so two transitions reach the core in the order
    /// they happened. Returns the flag it announced, if any.
    pub fn set(
        &self,
        connection: u64,
        observing: bool,
        announce: impl FnOnce(bool),
    ) -> Option<bool> {
        let mut observers = lock(&self.observers);
        let before = !observers.is_empty();
        if observing {
            observers.insert(connection);
        } else {
            observers.remove(&connection);
        }
        let after = !observers.is_empty();
        let changed = (before != after).then_some(after);
        if let Some(flag) = changed {
            announce(flag);
        }
        changed
    }

    /// Drops whatever demand a closed connection held.
    pub fn release(&self, connection: u64, announce: impl FnOnce(bool)) -> Option<bool> {
        self.set(connection, false, announce)
    }

    #[cfg(test)]
    fn observers(&self) -> usize {
        lock(&self.observers).len()
    }
}

/// What a window holding the keyboard shows, whose View in front of it is
/// then seen (PRD unseen-agent-views D-07; 한눈에 for Desk's desk).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FocusScreen {
    Workspace,
    Desk,
}

impl FocusScreen {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Desk => "desk",
        }
    }

    pub fn parse(screen: &str) -> Option<Self> {
        match screen {
            "workspace" => Some(Self::Workspace),
            "desk" => Some(Self::Desk),
            _ => None,
        }
    }
}

/// Which window holds the keyboard and on what screen (`window_focus`): each
/// connection reports its own, and the core hears the screen of the window
/// that took the keyboard last, which is the one the operator is in, or none
/// once no window holds it. A connection that closes lets go of its report.
#[derive(Default)]
pub struct FocusDemand {
    /// Focused connections, the one that took the keyboard last at the end.
    focused: Mutex<Vec<(u64, FocusScreen)>>,
}

impl FocusDemand {
    /// Records one connection's report. When that changes what the core
    /// should hold, `announce` receives it, called while the demand is still
    /// locked, so two changes reach the core in the order they happened.
    pub fn set(
        &self,
        connection: u64,
        screen: Option<FocusScreen>,
        announce: impl FnOnce(Option<FocusScreen>),
    ) -> Option<Option<FocusScreen>> {
        let mut focused = self.focused.lock().expect("focus demand");
        let before = focused.last().map(|(_, screen)| *screen);
        let kept = focused.iter().position(|(held, _)| *held == connection);
        match (kept, screen) {
            // The same window on the same screen keeps its place.
            (Some(at), Some(screen)) if focused[at].1 == screen => {}
            (kept, screen) => {
                if let Some(at) = kept {
                    focused.remove(at);
                }
                if let Some(screen) = screen {
                    focused.push((connection, screen));
                }
            }
        }
        let after = focused.last().map(|(_, screen)| *screen);
        let changed = (before != after).then_some(after);
        if let Some(now) = changed {
            announce(now);
        }
        changed
    }

    /// Drops whatever report a closed connection held.
    pub fn release(
        &self,
        connection: u64,
        announce: impl FnOnce(Option<FocusScreen>),
    ) -> Option<Option<FocusScreen>> {
        self.set(connection, None, announce)
    }
}

/// Which machine's screen a window shows (`window_screen`): this machine's
/// own, or another computer's in the rail's tile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowScreen {
    Own,
    Computer,
}

impl WindowScreen {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Computer => "computer",
        }
    }

    pub fn parse(screen: &str) -> Option<Self> {
        match screen {
            "own" => Some(Self::Own),
            "computer" => Some(Self::Computer),
            _ => None,
        }
    }
}

/// The most panes of this machine's that paired machines' screens are told
/// to show at once (PRD device-connect-iroh D-55): one per window, and the
/// core refuses more (`look.rs`). Past it the first by name are kept and the
/// rest dropped with a diagnostic.
pub const MAX_SHOWN_THERE: usize = 16;

/// One window's report (`window_screen`): the screen it shows and, on a
/// paired machine's screen, the pane of this machine's work that screen
/// shows (D-55), by the core's pane id.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScreenReport {
    pub screen: WindowScreen,
    pub shown_there: Option<String>,
}

/// What the core hears of this machine's windows together: the screen they
/// show and every pane of this machine's their paired screens show.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScreenSum {
    pub screen: WindowScreen,
    pub shown_there: BTreeSet<String>,
}

/// What this machine's windows show (`window_screen`): each connection
/// reports its own, whether or not it holds the keyboard, and the core hears
/// another computer's screen while every window that reports shows one, so
/// a look chosen on this machine waits until a window shows its own screen
/// again (`docs/status-model.md`, Hide owns the read axis). A connection
/// that closes lets go of its report, and when the last report goes the core
/// keeps the screen it was last told: a window that closed, or is
/// reconnecting, shows nothing, so a turn it never showed is not read for it.
/// A launch starts at this machine's own screen, as the core does, and a
/// window that never reports (an older app) keeps it there; quitting the app
/// on another computer's screen and opening it again opens on this machine's
/// own, which that window then says. The panes of this machine's that a
/// window's paired screen shows count only while that window reports them,
/// so a window that goes takes its pane with it.
pub struct ScreenDemand {
    reports: Mutex<ScreenReports>,
}

struct ScreenReports {
    windows: HashMap<u64, ScreenReport>,
    /// What the core was last told; a launch's is this machine's own, with
    /// no pane shown elsewhere.
    told: ScreenSum,
}

impl Default for ScreenDemand {
    fn default() -> Self {
        Self {
            reports: Mutex::new(ScreenReports {
                windows: HashMap::new(),
                told: ScreenSum {
                    screen: WindowScreen::Own,
                    shown_there: BTreeSet::new(),
                },
            }),
        }
    }
}

impl ScreenDemand {
    /// What the reporting windows show together; while no window reports,
    /// the screen last told and no pane.
    fn summed(windows: &HashMap<u64, ScreenReport>, told: WindowScreen) -> ScreenSum {
        let screen = if windows
            .values()
            .any(|report| report.screen == WindowScreen::Own)
        {
            WindowScreen::Own
        } else if windows.is_empty() {
            told
        } else {
            WindowScreen::Computer
        };
        let mut shown_there = windows
            .values()
            .filter(|report| report.screen == WindowScreen::Computer)
            .filter_map(|report| report.shown_there.clone())
            .collect::<BTreeSet<_>>();
        if shown_there.len() > MAX_SHOWN_THERE {
            hide_core::diagnostic!(serde_json::json!({
                "component": "hided", "kind": "window_screen.shown_there_capped",
                "panes": shown_there.len(), "limit": MAX_SHOWN_THERE,
            }));
            shown_there = shown_there.into_iter().take(MAX_SHOWN_THERE).collect();
        }
        ScreenSum {
            screen,
            shown_there,
        }
    }

    /// Records one connection's report, or lets it go with none. When that
    /// changes what the core should hold, `announce` receives it, called
    /// while the demand is still locked, so two changes reach the core in the
    /// order they happened.
    pub fn set(
        &self,
        connection: u64,
        report: Option<ScreenReport>,
        announce: impl FnOnce(&ScreenSum),
    ) -> Option<ScreenSum> {
        let mut reports = lock(&self.reports);
        match report {
            Some(report) => reports.windows.insert(connection, report),
            None => reports.windows.remove(&connection),
        };
        let now = Self::summed(&reports.windows, reports.told.screen);
        if now == reports.told {
            return None;
        }
        reports.told = now.clone();
        announce(&now);
        Some(now)
    }

    /// Drops whatever report a closed connection held.
    pub fn release(&self, connection: u64, announce: impl FnOnce(&ScreenSum)) -> Option<ScreenSum> {
        self.set(connection, None, announce)
    }
}

/// The most Hide Bot threads the core is told are shown at once: up to two per
/// window or view, and the core refuses more (`look.rs`). Past it the lowest
/// numbers are kept and the rest dropped with a diagnostic.
pub const MAX_SHOWN_THREADS: usize = 32;

/// Which Hide Bot thread's replies each window, or paired machine's view,
/// shows (`window_thread`), whether or not it holds the keyboard: each
/// connection reports its own and the core hears every shown thread, which it
/// reads as it reads a pane looked at. A connection that closes lets go of
/// its thread, so a reply that arrives after is news.
#[derive(Default)]
pub struct ThreadDemand {
    shown: Mutex<ShownThreads>,
}

#[derive(Default)]
struct ShownThreads {
    windows: HashMap<u64, [Option<u64>; 2]>,
    /// What the core was last told.
    told: BTreeSet<u64>,
}

impl ThreadDemand {
    /// Records one connection's report, or lets it go with none. When that
    /// changes what the core should hold, `announce` receives it, called
    /// while the demand is still locked, so two changes reach the core in the
    /// order they happened.
    pub fn set(
        &self,
        connection: u64,
        visible: [Option<u64>; 2],
        announce: impl FnOnce(&BTreeSet<u64>),
    ) -> Option<BTreeSet<u64>> {
        let mut shown = lock(&self.shown);
        if visible == [None, None] {
            shown.windows.remove(&connection);
        } else {
            shown.windows.insert(connection, visible);
        }
        let mut now = shown
            .windows
            .values()
            .flatten()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>();
        if now.len() > MAX_SHOWN_THREADS {
            hide_core::diagnostic!(serde_json::json!({
                "component": "hided", "kind": "window_thread.capped",
                "threads": now.len(), "limit": MAX_SHOWN_THREADS,
            }));
            now = now.into_iter().take(MAX_SHOWN_THREADS).collect();
        }
        if now == shown.told {
            return None;
        }
        shown.told = now.clone();
        announce(&now);
        Some(now)
    }

    /// Drops whatever report a closed connection held.
    pub fn release(
        &self,
        connection: u64,
        announce: impl FnOnce(&BTreeSet<u64>),
    ) -> Option<BTreeSet<u64>> {
        self.set(connection, [None, None], announce)
    }
}

/// The most Hide Bot boxes the core is told are written in, and the most one
/// connection holds: past it the box that started longest ago is dropped,
/// with a diagnostic, so the newest writing keeps its seat (the core's
/// `MAX_WRITING`, `hide-core/src/runtime/desk/preload.rs`).
pub const MAX_WRITING_BOXES: usize = 16;

/// A Hide Bot box a window writes in (`desk_typing`): a thread's reply box,
/// or a bot's box for a new post, none naming the default bot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WritingBox {
    Thread(u64),
    Post(Option<String>),
}

/// Which Hide Bot boxes each window, or paired machine's view, writes in
/// (`desk_typing`, mission-132): each connection reports its own as it starts
/// and stops, and the core hears every box some connection writes in, which
/// it opens a seat ahead of. A connection that closes, reloads or is lost
/// lets go of its boxes, so no window that went keeps a process open.
#[derive(Default)]
pub struct BoxDemand {
    writing: Mutex<WrittenBoxes>,
}

#[derive(Default)]
struct WrittenBoxes {
    /// Each connection's boxes, oldest first.
    windows: HashMap<u64, Vec<WritingBox>>,
    /// Every box some connection writes in, in the order the first of them
    /// started; a box keeps its place while any connection writes in it.
    every: Vec<WritingBox>,
    /// What the core was last told.
    told: Vec<WritingBox>,
}

impl BoxDemand {
    /// Records that `connection` started (`typing`) or stopped writing in
    /// box `of`, or, with none, lets all of its boxes go. When that changes
    /// what the core should hold, `announce` receives every box written in,
    /// the one started longest ago first, called while the demand is still
    /// locked, so two changes reach the core in the order they happened.
    pub fn set(
        &self,
        connection: u64,
        of: Option<(WritingBox, bool)>,
        announce: impl FnOnce(&[WritingBox]),
    ) -> Option<Vec<WritingBox>> {
        let mut writing = lock(&self.writing);
        let writing = &mut *writing;
        match of {
            Some((of, true)) => {
                let own = writing.windows.entry(connection).or_default();
                if !own.contains(&of) {
                    if own.len() == MAX_WRITING_BOXES {
                        own.remove(0);
                        hide_core::diagnostic!(serde_json::json!({
                            "component": "hided", "kind": "desk_typing.capped",
                            "connection": connection, "limit": MAX_WRITING_BOXES,
                        }));
                    }
                    own.push(of.clone());
                }
                if !writing.every.contains(&of) {
                    writing.every.push(of);
                }
            }
            Some((of, false)) => {
                if let Some(own) = writing.windows.get_mut(&connection) {
                    own.retain(|held| *held != of);
                    if own.is_empty() {
                        writing.windows.remove(&connection);
                    }
                }
            }
            None => {
                writing.windows.remove(&connection);
            }
        }
        let windows = &writing.windows;
        writing
            .every
            .retain(|of| windows.values().any(|own| own.contains(of)));
        let past = writing.every.len().saturating_sub(MAX_WRITING_BOXES);
        if past > 0 {
            hide_core::diagnostic!(serde_json::json!({
                "component": "hided", "kind": "desk_typing.capped",
                "boxes": writing.every.len(), "limit": MAX_WRITING_BOXES,
            }));
        }
        let now = writing.every[past..].to_vec();
        if now == writing.told {
            return None;
        }
        writing.told = now.clone();
        announce(&now);
        Some(now)
    }

    /// Drops every box a closed connection wrote in.
    pub fn release(
        &self,
        connection: u64,
        announce: impl FnOnce(&[WritingBox]),
    ) -> Option<Vec<WritingBox>> {
        self.set(connection, None, announce)
    }
}

/// Items a single window may hold the origin of at once: its panel and its
/// Start dialog, with room for a few left open.
pub const ORIGIN_HOLDS_PER_CONNECTION: usize = 8;

/// Which connections show a backlog item's origin (PRD overview-device-tasks
/// B31, B33). The core keeps an item's origin, with its turn's words, while
/// any window shows it: one window closing the item's panel must not empty
/// another's, and a window that disconnects without saying so must not keep
/// the words in the snapshot.
#[derive(Default)]
pub struct OriginHolds {
    holders: Mutex<HashMap<BacklogOriginIdentity, HashSet<u64>>>,
}

impl OriginHolds {
    /// Records that `connection` shows this owner's origin; refused for an
    /// invalid identity and past `ORIGIN_HOLDS_PER_CONNECTION` items.
    pub fn hold(&self, connection: u64, key: &BacklogOriginIdentity) -> Result<(), String> {
        key.validate()?;
        let mut holders = lock(&self.holders);
        let held = holders
            .values()
            .filter(|connections| connections.contains(&connection))
            .count();
        let already = holders
            .get(key)
            .is_some_and(|connections| connections.contains(&connection));
        if !already && held >= ORIGIN_HOLDS_PER_CONNECTION {
            return Err(format!(
                "backlog_origin: one window holds at most {ORIGIN_HOLDS_PER_CONNECTION} items' origins"
            ));
        }
        holders
            .entry(key.to_owned())
            .or_default()
            .insert(connection);
        Ok(())
    }

    /// `connection` no longer shows `key`'s origin. When no connection does,
    /// `close` tells the core to drop it, called while the holds are still
    /// locked: another window's hold and read of the same item then reach the
    /// core after this close, never before it. Returns whether it closed.
    pub fn let_go(
        &self,
        connection: u64,
        key: &BacklogOriginIdentity,
        close: impl FnOnce(&BacklogOriginIdentity),
    ) -> bool {
        let mut holders = lock(&self.holders);
        let Some(connections) = holders.get_mut(key) else {
            return false;
        };
        if !connections.remove(&connection) || !connections.is_empty() {
            return false;
        }
        holders.remove(key);
        close(key);
        true
    }

    /// Drops what a closed connection held, calling `close` under the lock,
    /// in key order, for each key no connection shows any more.
    pub fn release(&self, connection: u64, mut close: impl FnMut(&BacklogOriginIdentity)) {
        let mut holders = lock(&self.holders);
        let mut emptied = Vec::new();
        holders.retain(|key, connections| {
            if connections.remove(&connection) && connections.is_empty() {
                emptied.push(key.clone());
                return false;
            }
            !connections.is_empty()
        });
        emptied.sort();
        for key in &emptied {
            close(key);
        }
    }
}

/// Which windows show the core's one session thread, and how many panels of
/// each (`session_thread_open`, `session_thread_close`). One window closing
/// its panel must not empty another's, and a window that reloads, crashes or
/// loses its socket says nothing, so the daemon counts each connection's holds
/// and tells the core to close only when the last one is let go or leaves.
/// The core holds one thread: another pane's open replaces it, and the holds
/// on the replaced one with it, so they can never close the new thread. A
/// tool draws no thread and holds none; its close closes the thread.
#[derive(Default)]
pub struct ThreadHolds {
    held: Mutex<HeldThread>,
}

#[derive(Default)]
struct HeldThread {
    pane: Option<String>,
    windows: HashMap<u64, usize>,
}

impl ThreadHolds {
    fn lock(&self) -> MutexGuard<'_, HeldThread> {
        lock(&self.held)
    }

    /// A window (`Some(connection)`) or a tool (`None`) opens `pane`'s
    /// thread. `dispatch` hands the open to the core while the holds are
    /// still locked, so the holds kept and the order the core hears agree; a
    /// refused dispatch changes nothing.
    pub fn open(
        &self,
        window: Option<u64>,
        pane: &str,
        dispatch: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut held = self.lock();
        dispatch()?;
        if held.pane.as_deref() != Some(pane) {
            held.pane = Some(pane.to_owned());
            held.windows.clear();
        }
        if let Some(connection) = window {
            *held.windows.entry(connection).or_default() += 1;
        }
        Ok(())
    }

    /// A window lets go of one hold (`Some(connection)`), or a tool closes
    /// the thread (`None`). The core hears the close, through `dispatch`
    /// under the lock, only when no window holds the thread any more.
    /// Returns whether it was told.
    pub fn close(
        &self,
        window: Option<u64>,
        dispatch: impl FnOnce() -> Result<(), String>,
    ) -> Result<bool, String> {
        let mut held = self.lock();
        if let Some(connection) = window
            && let Some(holds) = held.windows.get_mut(&connection)
        {
            *holds -= 1;
            if *holds == 0 {
                held.windows.remove(&connection);
            }
        }
        if !held.windows.is_empty() {
            return Ok(false);
        }
        dispatch()?;
        *held = HeldThread::default();
        Ok(true)
    }

    /// Drops the holds of a closed connection; when they were the last, the
    /// thread is closed through `close`, called under the lock. Returns
    /// whether it was.
    pub fn release(&self, connection: u64, close: impl FnOnce()) -> bool {
        let mut held = self.lock();
        if held.windows.remove(&connection).is_none() || !held.windows.is_empty() {
            return false;
        }
        *held = HeldThread::default();
        close();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_core_hears_the_screen_of_the_window_that_took_the_keyboard_last() {
        let demand = FocusDemand::default();
        let heard = std::cell::RefCell::new(Vec::new());
        let say = |now| heard.borrow_mut().push(now);
        demand.set(1, Some(FocusScreen::Workspace), say);
        demand.set(1, Some(FocusScreen::Workspace), say);
        demand.set(2, Some(FocusScreen::Desk), say);
        demand.set(2, None, say);
        demand.set(1, Some(FocusScreen::Desk), say);
        demand.release(1, say);
        assert_eq!(
            heard.into_inner(),
            [
                Some(FocusScreen::Workspace),
                Some(FocusScreen::Desk),
                Some(FocusScreen::Workspace),
                Some(FocusScreen::Desk),
                None,
            ]
        );
    }

    /// Every shown thread reaches the core, two windows on one thread once,
    /// and a window that goes takes its thread with it.
    #[test]
    fn the_core_hears_each_shown_thread_until_the_last_window_showing_it_goes() {
        let demand = ThreadDemand::default();
        let heard = std::cell::RefCell::new(Vec::new());
        let say = |now: &BTreeSet<u64>| {
            heard
                .borrow_mut()
                .push(now.iter().copied().collect::<Vec<_>>())
        };
        demand.set(1, [Some(4), Some(9)], say);
        demand.set(2, [Some(4), None], say);
        demand.set(2, [Some(7), Some(9)], say);
        demand.set(1, [None, None], say);
        demand.set(2, [Some(7), None], say);
        demand.release(2, say);
        assert_eq!(
            heard.into_inner(),
            [vec![4, 9], vec![4, 7, 9], vec![7, 9], vec![7], vec![]]
        );
    }

    /// Mission-132: every box some window writes in reaches the core, the one
    /// started first first; two windows in one box hold it until both stop,
    /// and a window that goes takes its boxes with it.
    #[test]
    fn the_core_hears_each_box_written_in_until_the_last_window_writing_in_it_goes() {
        let demand = BoxDemand::default();
        let heard = std::cell::RefCell::new(Vec::new());
        let say = |now: &[WritingBox]| heard.borrow_mut().push(now.to_vec());
        let thread = |number| Some((WritingBox::Thread(number), true));
        demand.set(1, thread(4), say);
        demand.set(2, Some((WritingBox::Post(None), true)), say);
        demand.set(2, thread(4), say);
        demand.set(1, Some((WritingBox::Thread(4), false)), say);
        demand.set(1, thread(7), say);
        demand.release(2, say);
        demand.release(1, say);
        assert_eq!(
            heard.into_inner(),
            [
                vec![WritingBox::Thread(4)],
                vec![WritingBox::Thread(4), WritingBox::Post(None)],
                vec![
                    WritingBox::Thread(4),
                    WritingBox::Post(None),
                    WritingBox::Thread(7)
                ],
                vec![WritingBox::Thread(7)],
                vec![],
            ]
        );
    }

    /// Mission-132, engineering principle 15: a window holds its newest
    /// boxes, and the core hears the newest of every window's.
    #[test]
    fn the_core_hears_the_newest_boxes_written_in() {
        let demand = BoxDemand::default();
        for number in 1..=MAX_WRITING_BOXES as u64 + 1 {
            demand.set(1, Some((WritingBox::Thread(number), true)), |_| {});
        }
        let now = demand
            .set(2, Some((WritingBox::Post(Some("b1".into())), true)), |_| {})
            .unwrap();
        assert_eq!(now.len(), MAX_WRITING_BOXES);
        assert_eq!(now[0], WritingBox::Thread(3), "the oldest two went");
        assert_eq!(now.last(), Some(&WritingBox::Post(Some("b1".into()))));
    }

    /// Another computer's screen reaches the core while every window that
    /// reports shows one; one window on this machine's own screen brings it
    /// back. The last report going tells nothing, so a window that closed or
    /// is reconnecting on another computer's screen reads nothing it never
    /// showed; a relaunched app opens on this machine's own screen and says
    /// so.
    #[test]
    fn the_core_hears_another_computer_until_a_window_shows_its_own_and_keeps_it_when_the_last_goes()
     {
        let demand = ScreenDemand::default();
        let heard = std::cell::RefCell::new(Vec::new());
        let say = |now: &ScreenSum| heard.borrow_mut().push(now.screen);
        let shows = |screen| {
            Some(ScreenReport {
                screen,
                shown_there: None,
            })
        };
        demand.set(1, shows(WindowScreen::Own), say);
        demand.set(1, shows(WindowScreen::Computer), say);
        demand.set(1, shows(WindowScreen::Computer), say);
        demand.set(2, shows(WindowScreen::Own), say);
        demand.set(2, shows(WindowScreen::Computer), say);
        demand.release(2, say);
        // The last window goes on another computer's screen, then the same
        // page reconnects there: the core keeps what it held.
        demand.release(1, say);
        demand.set(3, shows(WindowScreen::Computer), say);
        demand.release(3, say);
        // The app opened again opens on this machine's own screen.
        demand.set(4, shows(WindowScreen::Own), say);
        // The last window going on this machine's own screen keeps that too.
        demand.release(4, say);
        assert_eq!(
            heard.into_inner(),
            [
                WindowScreen::Computer,
                WindowScreen::Own,
                WindowScreen::Computer,
                WindowScreen::Own,
            ]
        );
    }

    /// D-55: a pane of this machine's that a window's paired screen shows is
    /// told while that window reports it on that screen, together with every
    /// other window's, and goes with the window or the screen it was on; a
    /// window on this machine's own screen names none.
    #[test]
    fn the_core_hears_this_machine_s_panes_a_paired_screen_shows_while_its_window_reports_them() {
        let demand = ScreenDemand::default();
        let heard = std::cell::RefCell::new(Vec::new());
        let say = |now: &ScreenSum| {
            heard.borrow_mut().push((
                now.screen,
                now.shown_there.iter().cloned().collect::<Vec<_>>(),
            ))
        };
        let there = |pane: &str| {
            Some(ScreenReport {
                screen: WindowScreen::Computer,
                shown_there: Some(pane.to_owned()),
            })
        };
        demand.set(1, there("remote:mini:pane:p1"), say);
        demand.set(2, there("remote:mini:pane:p2"), say);
        demand.set(2, there("remote:mini:pane:p2"), say);
        demand.set(
            2,
            Some(ScreenReport {
                screen: WindowScreen::Own,
                shown_there: Some("x".into()),
            }),
            say,
        );
        demand.release(1, say);
        demand.set(2, there("remote:mini:pane:p3"), say);
        demand.release(2, say);
        use WindowScreen::{Computer, Own};
        let p = |panes: &[&str]| {
            panes
                .iter()
                .map(|pane| (*pane).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            heard.into_inner(),
            [
                (Computer, p(&["remote:mini:pane:p1"])),
                (Computer, p(&["remote:mini:pane:p1", "remote:mini:pane:p2"])),
                (Own, p(&["remote:mini:pane:p1"])),
                (Own, p(&[])),
                (Computer, p(&["remote:mini:pane:p3"])),
                // The last window goes: the screen stays as told, its pane goes.
                (Computer, p(&[])),
            ]
        );
    }

    fn owner(key: &str) -> BacklogOriginIdentity {
        BacklogOriginIdentity {
            workspace_id: "project-a".into(),
            device_id: "device-a".into(),
            task_key: key.into(),
        }
    }

    #[test]
    fn a_session_thread_closes_only_when_the_last_window_showing_it_lets_go_or_leaves() {
        let ok = || Ok(());
        let holds = ThreadHolds::default();
        let mut closed = 0;

        // Two windows show the thread: one leaving keeps it for the other.
        holds.open(Some(1), "w1:p1", ok).unwrap();
        holds.open(Some(2), "w1:p1", ok).unwrap();
        assert!(!holds.release(1, || closed += 1), "another window shows it");
        assert!(holds.release(2, || closed += 1), "the last window left");
        assert!(!holds.release(2, || closed += 1), "closed once");
        assert_eq!(closed, 1);

        // Two panels of one window: closing one keeps the other's.
        holds.open(Some(3), "w1:p1", ok).unwrap();
        holds.open(Some(3), "w1:p1", ok).unwrap();
        assert_eq!(holds.close(Some(3), ok), Ok(false));
        assert_eq!(holds.close(Some(3), ok), Ok(true));

        // One window's panel closing does not empty another window's.
        holds.open(Some(4), "w1:p1", ok).unwrap();
        holds.open(Some(5), "w1:p1", ok).unwrap();
        assert_eq!(holds.close(Some(4), ok), Ok(false));
        assert!(holds.release(5, || closed += 1));
        assert_eq!(closed, 2);

        // Another pane's open replaces the thread: the replaced pane's
        // window leaving does not close the new one.
        holds.open(Some(6), "w1:p1", ok).unwrap();
        holds.open(Some(7), "w1:p2", ok).unwrap();
        assert!(!holds.release(6, || closed += 1));
        assert_eq!(holds.close(Some(6), ok), Ok(false), "it holds nothing now");
        assert!(holds.release(7, || closed += 1));
        assert_eq!(closed, 3);

        // A tool holds nothing, and its close reaches the core.
        holds.open(None, "w1:p1", ok).unwrap();
        assert!(!holds.release(8, || closed += 1));
        assert_eq!(holds.close(None, ok), Ok(true));

        // A refused dispatch keeps the holds it had.
        holds.open(Some(9), "w1:p1", ok).unwrap();
        assert!(
            holds
                .open(Some(10), "w1:p1", || Err("full".into()))
                .is_err()
        );
        assert!(!holds.release(10, || closed += 1));
        assert!(holds.release(9, || closed += 1));
        assert_eq!(closed, 4);
    }

    #[test]
    fn an_origin_is_let_go_only_when_the_last_window_showing_it_closes_or_leaves() {
        let holds = OriginHolds::default();
        holds.hold(1, &owner("github:acme/app#41")).unwrap();
        holds.hold(2, &owner("github:acme/app#41")).unwrap();
        holds.hold(2, &owner("github:acme/app#42")).unwrap();
        let closed = std::cell::RefCell::new(Vec::<BacklogOriginIdentity>::new());
        let close = |key: &BacklogOriginIdentity| closed.borrow_mut().push(key.clone());
        assert!(
            !holds.let_go(1, &owner("github:acme/app#41"), close),
            "window 2 still shows it"
        );
        assert!(
            !holds.let_go(1, &owner("github:acme/app#41"), close),
            "a repeated close is one"
        );
        assert!(closed.borrow().is_empty());
        holds.release(2, close);
        assert_eq!(
            *closed.borrow(),
            [owner("github:acme/app#41"), owner("github:acme/app#42")],
            "a window that disconnects lets go of everything it showed"
        );
        holds.release(2, close);
        assert_eq!(closed.borrow().len(), 2);
    }

    #[test]
    fn the_last_close_reaches_the_core_before_another_window_can_hold_the_item_again() {
        // Window 1 lets go while window 2 is about to open the same item; the
        // close is said before the holds are unlocked, so window 2's read can
        // only follow it and is never emptied by it.
        let holds = std::sync::Arc::new(OriginHolds::default());
        holds.hold(1, &owner("github:acme/app#41")).unwrap();
        let (entered, wait) = std::sync::mpsc::channel();
        let (finish, finished) = std::sync::mpsc::channel::<()>();
        let closing = {
            let holds = holds.clone();
            std::thread::spawn(move || {
                holds.let_go(1, &owner("github:acme/app#41"), |_| {
                    entered.send(()).unwrap();
                    finished.recv().unwrap();
                })
            })
        };
        wait.recv().unwrap();
        let (held, holding) = std::sync::mpsc::channel();
        let opener = {
            let holds = holds.clone();
            std::thread::spawn(move || {
                holds.hold(2, &owner("github:acme/app#41")).unwrap();
                held.send(()).unwrap();
            })
        };
        assert!(
            holding
                .recv_timeout(std::time::Duration::from_millis(100))
                .is_err(),
            "window 2 holds the item only after window 1's close was said"
        );
        finish.send(()).unwrap();
        assert!(closing.join().unwrap());
        holding.recv().unwrap();
        opener.join().unwrap();
    }

    #[test]
    fn an_empty_or_overlong_item_key_is_refused() {
        let holds = OriginHolds::default();
        assert!(holds.hold(1, &owner("")).is_err());
        assert!(holds.hold(1, &owner(&"x".repeat(257))).is_err());
        holds.hold(1, &owner(&"x".repeat(256))).unwrap();
        let mut invalid = owner("local:/repo#1");
        invalid.workspace_id.clear();
        assert!(holds.hold(1, &invalid).is_err());
        invalid.workspace_id = "project-a".into();
        invalid.device_id.clear();
        assert!(holds.hold(1, &invalid).is_err());
    }

    #[test]
    fn one_window_holds_a_bounded_number_of_origins() {
        let holds = OriginHolds::default();
        for number in 0..ORIGIN_HOLDS_PER_CONNECTION {
            holds
                .hold(1, &owner(&format!("local:/notes#{number}")))
                .unwrap();
        }
        holds.hold(1, &owner("local:/notes#0")).unwrap();
        assert!(holds.hold(1, &owner("local:/notes#99")).is_err());
        let elsewhere = BacklogOriginIdentity {
            workspace_id: "project-b".into(),
            device_id: "device-b".into(),
            ..owner("local:/notes#0")
        };
        assert!(
            holds.hold(1, &elsewhere).is_err(),
            "a same-key owner also consumes one of the eight holds"
        );
        holds.hold(2, &owner("local:/notes#99")).unwrap();
    }

    #[test]
    fn closing_and_disconnecting_one_same_key_owner_keeps_the_other_owners_hold() {
        let holds = OriginHolds::default();
        let a = owner("local:/repo#1");
        let b = BacklogOriginIdentity {
            workspace_id: "project-b".into(),
            device_id: "device-b".into(),
            ..a.clone()
        };
        holds.hold(1, &a).unwrap();
        holds.hold(2, &b).unwrap();
        holds.hold(3, &b).unwrap();
        let closed = std::cell::RefCell::new(Vec::new());
        let close = |key: &BacklogOriginIdentity| closed.borrow_mut().push(key.clone());
        assert!(holds.let_go(1, &a, close));
        assert_eq!(*closed.borrow(), [a]);
        holds.release(2, close);
        assert_eq!(closed.borrow().len(), 1);
        holds.release(3, close);
        assert_eq!(closed.borrow().as_slice().last(), Some(&b));
    }

    #[test]
    fn the_flag_follows_the_first_observer_in_and_the_last_one_out() {
        let demand = ObservationDemand::default();
        let announced = std::cell::RefCell::new(Vec::new());
        let note = |flag| announced.borrow_mut().push(flag);
        assert_eq!(demand.set(1, true, note), Some(true));
        assert_eq!(demand.set(2, true, note), None);
        assert_eq!(
            demand.set(1, true, note),
            None,
            "a repeated open is one demand"
        );
        assert_eq!(
            demand.set(1, false, note),
            None,
            "another tab is still looking"
        );
        assert_eq!(demand.release(2, note), Some(false));
        assert_eq!(demand.observers(), 0);
        assert_eq!(
            *announced.borrow(),
            [true, false],
            "only transitions are announced"
        );
    }

    #[test]
    fn a_demand_stays_usable_after_its_announce_panics() {
        let demand = ObservationDemand::default();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            demand.set(1, true, |_| panic!("the log write failed"))
        }));
        assert!(panicked.is_err(), "the callback's panic reaches the caller");
        // The set changed before it announced, and the next caller is not
        // refused: this one still sees the connection the panicked call held.
        let announced = std::cell::RefCell::new(Vec::new());
        let note = |flag| announced.borrow_mut().push(flag);
        assert_eq!(demand.observers(), 1);
        assert_eq!(
            demand.set(2, true, note),
            None,
            "connection 1 still holds it"
        );
        assert_eq!(demand.release(1, note), None);
        assert_eq!(demand.release(2, note), Some(false));
        assert_eq!(*announced.borrow(), [false]);
    }

    #[test]
    fn origin_and_thread_holds_stay_usable_after_their_callback_panics() {
        let origins = OriginHolds::default();
        origins.hold(1, &owner("local:/repo#1")).unwrap();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            origins.let_go(1, &owner("local:/repo#1"), |_| {
                panic!("the log write failed")
            })
        }));
        assert!(panicked.is_err());
        origins.hold(2, &owner("local:/repo#1")).unwrap();
        assert!(origins.let_go(2, &owner("local:/repo#1"), |_| {}));

        let threads = ThreadHolds::default();
        threads.open(Some(1), "w1:p1", || Ok(())).unwrap();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            threads.release(1, || panic!("the log write failed"))
        }));
        assert!(panicked.is_err());
        threads.open(Some(2), "w1:p1", || Ok(())).unwrap();
        assert!(threads.release(2, || {}));
    }

    #[test]
    fn a_connection_that_never_observed_releases_nothing() {
        let demand = ObservationDemand::default();
        assert_eq!(demand.release(7, |_| panic!("nothing to announce")), None);
        assert_eq!(
            demand.set(3, false, |_| panic!("nothing to announce")),
            None
        );
    }
}
