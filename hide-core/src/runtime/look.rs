//! What the operator looks at: every input of the operator's look, owned
//! here so nothing else writes them, what each feature reads of it, and the
//! one boundary a selection completes at (`Runtime::change_look`).
//!
//! An open Hide Bot thread is read by the same look as a pane
//! (`looked_threads`): through its last reply while a window or a phone shows
//! it, and a reply that arrives meanwhile as it arrives.
//!
//! The operator looks at this machine on screens: this machine's own
//! windows, together, and each paired machine's view of this one
//! (`LookScreen`), which is the operator as much as a window here is
//! (`docs/adr/0063-a-paired-view-is-the-operator.md`). Each screen has the
//! same two levels: whether it shows now, and what it draws while it holds
//! the keyboard. A row is read while its screen shows; a View, and the tab
//! in front of Desk's desk, are seen only while a screen that shows holds
//! the keyboard (PRD unseen-agent-views D-07). Every feature that asks
//! whether the operator looks reads one of the answers below and never an
//! input: the rows' read (`looking_focus`, `chosen_shows`, `phones`,
//! `shown_there`), the View to look at and Desk's desk (`keyboard_draws`),
//! and agent sleep's "on screen" (`any_shows`, `shown_there`).
//!
//! A pane is read when it had the operator's look after its last state
//! change (`docs/status-model.md`, Hide owns the read axis). The look is made
//! of this machine's focus pane as the operator chose it, the device in front
//! (whose own focus counts while its window shows that pane's tab), whether
//! this machine's windows show its own screen, the views other machines show
//! of this one, the agents phones have open, this machine's panes a
//! paired machine's screen shows in a window of this one, and the panes a
//! window shows outside their tab (`pane_viewing.rs`). The focus and the device in
//! front count only while the screen they were chosen on shows: this
//! machine's own screen while a window of it shows it rather than another
//! computer's, another machine's view only while that machine shows it; and
//! this machine's own windows look at nothing while nobody sits there
//! (`away.rs`). One
//! selection can move several of them, such as
//! a device brought forward and then its tab chosen; it is read once, as it
//! completes, and never at a value it passed through. Two selections are two
//! reads, whatever runs between them and whether or not a window reads the
//! snapshot (with-hide/hide-private#685).

mod away;

use super::*;

/// The paired machines a view can come from at once: a host grants 32
/// machines at most (`hide_peer::store`), and each holds one view; hided
/// seats four at most (`remote_screen::MAX_VIEWS`). A longer list is refused
/// whole and the one before stays, so it is a bound on a wrong caller, never
/// reached by hided.
const MAX_VIEWING_MACHINES: usize = 32;

/// This machine's panes paired machines' screens can show in its windows at
/// once: each window shows one screen with one pane in front, and hided
/// keeps this many at most (`demand::MAX_SHOWN_THERE`). A longer list is
/// refused whole and the one before stays.
const MAX_SHOWN_THERE: usize = 16;

/// Hide Bot threads windows and paired machines' views can show at once: one
/// per window, and hided keeps this many at most
/// (`demand::MAX_SHOWN_THREADS`). A longer list is refused whole and the one
/// before stays.
const MAX_SHOWN_THREADS: usize = 32;

/// The screen a window's or a view's event was sent from, as the operator's
/// look reads it (`Core::dispatch_bytes_from`); a tool's event names none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LookScreen {
    /// This machine's own windows (a linked node's window it relays
    /// included): a look chosen there counts as long as it stands, while a
    /// window of this machine shows its own screen rather than another
    /// computer's (`WindowScreen`). A tool's event names no screen.
    #[default]
    Own,
    /// Another machine's view of this one (`hided/src/remote_screen.rs`), by
    /// that machine's key: a look chosen there counts only while that
    /// machine shows the view, so leaving its tile, its socket closing or its
    /// window going ends it, and showing the tile again starts it again.
    View(String),
}

/// What this machine's windows show, as hided sums every window's report
/// (`window_screen`, `hided/src/demand.rs`): this machine's own screen, in
/// one window at least, or another computer's screen (a paired machine's own
/// Hide drawn in the rail's tile, `web/src/RemoteStage.tsx`) in every window
/// that reports. A window shows a screen whether or not it holds the
/// keyboard, so a window behind other apps shows what it showed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WindowScreen {
    Own,
    Computer,
}

impl WindowScreen {
    fn as_str(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Computer => "computer",
        }
    }
}

/// What a screen draws while it holds the keyboard (`window_focus.screen`):
/// the Workspace screen, whose front tray's tab is then in front of the
/// operator, or Desk's desk, whose front tab is. Every screen draws the same
/// front Workspace and the same Desk's desk, since the core keeps one of
/// each.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FocusScreen {
    #[default]
    Workspace,
    Desk,
}

impl FocusScreen {
    fn as_str(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Desk => "desk",
        }
    }
}

/// This machine's own windows, as one screen: what they show, and what the
/// one holding the keyboard draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OwnWindows {
    /// What the windows of this machine show (`window_screen`). They show
    /// this machine's screen while one shows its own, and not while every
    /// window that reports shows another computer's screen, so a look chosen
    /// here waits. While no window reports, the screen last told stays, and
    /// a launch starts at this machine's own: a machine with no window of
    /// its own counts its own screen as shown, as it did before windows
    /// reported (a known follow-up, ADR 0063: pages that never report and
    /// the e2e fixtures rely on it).
    screen: WindowScreen,
    /// What the window of this machine that took the keyboard last draws, as
    /// hided sums every window's report (`window_focus`); none while no
    /// window holds it. It counts only while `shows`: a window that names a
    /// screen before it says it came back from another computer's is read
    /// once it has.
    keyboard: Option<FocusScreen>,
}

impl OwnWindows {
    /// A launch: this machine's own screen, no keyboard.
    const LAUNCH: Self = Self {
        screen: WindowScreen::Own,
        keyboard: None,
    };

    /// Whether a window of this machine shows its own screen.
    fn shows(self) -> bool {
        self.screen == WindowScreen::Own
    }
}

/// The inputs of the operator's look, and how many selections that move
/// them are under way. The fields are private to this module, so every write
/// is one of the setters below and a new path that moves the look goes
/// through the boundary that reads it.
pub(super) struct LookInputs {
    /// The pane the operator chose on this machine. The engine's own focus
    /// is not the operator's look: the engine keeps a focus for every tab,
    /// bringing a tab forward makes it report a focus nobody asked for, a
    /// spawned pane takes focus on its own, and a relaunch inherits whatever
    /// focus the arriving session names. Counting those cleared rows the
    /// operator never saw (one click on a Done row cleared two rows, a restart
    /// cleared the last unread one). Only a focus Hide dispatched on the
    /// operator's behalf sets this, and it is memory only: a launch starts
    /// with the operator having looked at nothing.
    focus: Option<String>,
    /// The device in front. `navigator.focused_device_id` is its projection
    /// on the wire, written with it and never read for a decision.
    front: Option<String>,
    /// The screen `focus` and `front` were last chosen on. A window's or a
    /// view's event that writes either sets it, to the same value too, since
    /// choosing the pane again on another screen moves where it is looked at,
    /// and so does a press of one whose landing comes after the event (a
    /// fork's pane, a moved pane), on the screen it was pressed on. A tool's
    /// command (an agent's `hide` call), a daemon's event and a move Hide
    /// makes on its own (a pane that closed, the engine moving the focus off
    /// a pane) keep the screen the look was chosen on, since none is the
    /// operator choosing somewhere: an agent's command after the operator
    /// left a view never makes the view's choice count again. Memory only.
    chosen: LookScreen,
    /// This machine's own windows (`OwnWindows`). Memory only; a launch
    /// starts on this machine's own screen with nothing holding the
    /// keyboard until a window says so.
    own: OwnWindows,
    /// The machines whose view of this one shows now, by key, each with what
    /// it draws while it holds the keyboard there: hided names every view
    /// seated now with its keyboard whenever a view is seated or ends or its
    /// keyboard moves (`remote_views`). A view's keyboard is that view's, so
    /// it never counts as a window of this machine's and ends with its seat.
    /// Memory only; a launch starts with none.
    views: BTreeMap<String, Option<FocusScreen>>,
    /// The agents a phone has open now, by the core's pane id (a device's
    /// pane carries its device): hided names every one whenever a phone opens
    /// or closes an agent's detail or disconnects (`phone_viewing`). Memory
    /// only; a launch starts with no phone looking.
    phones: BTreeSet<String>,
    /// The Hide Bot threads a phone has open now, by number, told with the
    /// agents (`phone_viewing`). Memory only.
    phone_threads: BTreeSet<u64>,
    /// This machine's panes that a paired machine's screen shows now in a
    /// window of this machine, by the core's pane id: this machine's work
    /// that runs on that machine, opened in its tile on the page that reads
    /// and types into it (PRD device-connect-iroh D-55). Read as a phone's
    /// look is, and nothing else moves. hided names every one with what the
    /// windows show (`window_screen`). Memory only; a launch starts with
    /// none.
    shown_there: BTreeSet<String>,
    /// The Hide Bot threads whose replies a window, or a paired machine's
    /// view, shows now, by number. Read as a pane looked at is, and nothing
    /// else moves. hided names every one each time they change, and drops a
    /// window's with its connection (`window_thread`). Memory only; a launch
    /// starts with none.
    shown_threads: BTreeSet<u64>,
    /// Nobody sits at this machine, as its desktop hosts say
    /// (`computer_use`): its windows show what they show and look at
    /// nothing (`away.rs`). Memory only; a launch starts with someone there,
    /// and so does a machine whose hosts never say.
    away: bool,
    /// The reads this machine's windows made since the computer was last in
    /// use (`away.rs`).
    unseen: away::UnseenReads,
    /// The screen the step running now was sent from: a window's or a
    /// view's event being dispatched, or the landing of a press it made
    /// (`Runtime::on_screen`); none otherwise.
    sent_from: Option<LookScreen>,
    /// Selections under way (`Runtime::change_look`), nested.
    open: u32,
}

impl LookInputs {
    /// What a launch starts with: the device in front as the last session
    /// left it, and no look of the operator's or a phone's. Restoring is not
    /// looking, so nothing is read for it.
    pub(super) fn restored(front: Option<String>) -> Self {
        Self {
            focus: None,
            front,
            chosen: LookScreen::Own,
            own: OwnWindows::LAUNCH,
            views: BTreeMap::new(),
            phones: BTreeSet::new(),
            phone_threads: BTreeSet::new(),
            shown_there: BTreeSet::new(),
            shown_threads: BTreeSet::new(),
            away: false,
            unseen: away::UnseenReads::default(),
            sent_from: None,
            open: 0,
        }
    }

    pub(super) fn focus(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    /// Whether this machine's own windows are looked at: one of them shows its
    /// own screen, and someone sits there.
    fn own_looks(&self) -> bool {
        self.own.shows() && !self.away
    }

    /// Whether `screen` shows to someone now: this machine's own windows
    /// while they are looked at, another machine's view while it is seated.
    fn shows(&self, screen: &LookScreen) -> bool {
        match screen {
            LookScreen::Own => self.own_looks(),
            LookScreen::View(machine) => self.views.contains_key(machine),
        }
    }

    /// Whether the screen the focus and the front were chosen on shows to
    /// someone now.
    pub(super) fn chosen_shows(&self) -> bool {
        self.shows(&self.chosen)
    }

    /// Whether a screen that shows now holds the keyboard drawing `drawn`:
    /// a window of this machine while one shows its own screen, or a
    /// paired machine's view. The View in front of it is then seen, and so
    /// is the tab in front of Desk's desk (PRD unseen-agent-views D-07).
    pub(super) fn keyboard_draws(&self, drawn: FocusScreen) -> bool {
        (self.own_looks() && self.own.keyboard == Some(drawn))
            || self.views.values().any(|keyboard| *keyboard == Some(drawn))
    }

    /// Whether any screen of this machine shows now: its own windows while
    /// they show its own screen (also while none reports, `OwnWindows`), or
    /// a paired machine's view of it. This machine's tabs in front are on
    /// screen only then (agent sleep's `on_screen`).
    pub(super) fn any_shows(&self) -> bool {
        self.own.shows() || !self.views.is_empty()
    }

    /// Whether any screen of this machine is looked at: as [`Self::any_shows`],
    /// with someone at its own windows.
    pub(super) fn any_looks(&self) -> bool {
        self.own_looks() || !self.views.is_empty()
    }

    /// The focus pane while it counts as the operator's look: while the
    /// screen it was chosen on shows.
    pub(super) fn looking_focus(&self) -> Option<&str> {
        self.focus().filter(|_| self.chosen_shows())
    }

    /// The screen a write of the focus or the front made now is chosen on:
    /// the client event's being dispatched, else the one the look was last
    /// chosen on.
    fn choosing(&self) -> LookScreen {
        self.sent_from
            .clone()
            .unwrap_or_else(|| self.chosen.clone())
    }

    /// The screen the event being dispatched now was sent from, for a press
    /// whose landing comes after its event (a fork's pane, a moved pane) to
    /// keep and land with (`Runtime::on_screen`); none outside one.
    pub(super) fn pressed_on(&self) -> Option<LookScreen> {
        self.sent_from.clone()
    }

    /// The look is chosen on `screen` now; answers whether that moved it to
    /// another screen. A move is logged, which is what tells a look chosen
    /// in a view from this machine's own after the fact.
    fn choose_on(&mut self, screen: LookScreen) -> bool {
        if self.chosen == screen {
            return false;
        }
        let named = match &screen {
            LookScreen::Own => "own",
            LookScreen::View(machine) => machine.get(..16).unwrap_or(machine),
        };
        crate::diagnostic!(serde_json::json!({
            "component": "runtime", "kind": "look.chosen_on", "screen": named,
        }));
        self.chosen = screen;
        true
    }

    pub(super) fn front(&self) -> Option<&str> {
        self.front.as_deref()
    }

    /// The front to keep across a restart: the device in front while this
    /// machine's own window chose it, none while a view did. A front a view
    /// chose is that view's and ends with it, and a restart restores the
    /// saved front with no view showing, so saving it would bring it back
    /// as this machine's own (`Runtime::persist_current_ui_state`); none
    /// restores this machine in front, as a store that names none does.
    pub(super) fn front_to_keep(&self) -> Option<&str> {
        self.front().filter(|_| self.chosen == LookScreen::Own)
    }

    pub(super) fn phones(&self) -> &BTreeSet<String> {
        &self.phones
    }

    pub(super) fn phone_threads(&self) -> &BTreeSet<u64> {
        &self.phone_threads
    }

    pub(super) fn shown_there(&self) -> &BTreeSet<String> {
        &self.shown_there
    }

    /// [`Self::shown_there`] while someone sits at the windows that show them.
    pub(super) fn looked_there(&self) -> impl Iterator<Item = &String> {
        self.shown_there.iter().filter(|_| !self.away)
    }

    /// Every Hide Bot thread looked at now: those windows and views show,
    /// and those phones have open. hided names a window's and a view's
    /// together, so a view that shows keeps them all.
    pub(super) fn looked_threads(&self) -> BTreeSet<u64> {
        if self.away && self.views.is_empty() {
            return self.phone_threads.clone();
        }
        &self.shown_threads | &self.phone_threads
    }

    /// Whether a selection is under way: its values are not the look yet.
    pub(super) fn selecting(&self) -> bool {
        self.open > 0
    }
}

impl Runtime {
    /// Dispatches one client event sent from `screen`: whatever it chooses
    /// of the focus and the front is chosen on that screen (`LookInputs`).
    /// Otherwise as `dispatch_json`.
    pub fn dispatch_json_from(&mut self, bytes: &[u8], screen: LookScreen) -> bool {
        self.on_screen(Some(screen), |runtime| runtime.dispatch_json(bytes))
    }

    /// Runs `step` as sent from `screen`, so whatever it chooses of the focus
    /// and the front is chosen there: a window's or a view's event, or the
    /// landing of a press that came after its event (a fork's pane, a moved
    /// pane, an automation screen's call), which keeps the screen it was
    /// pressed on (`LookInputs::pressed_on`) rather than counting on the one
    /// chosen before it. With none, `step` chooses on the screen the look was
    /// last chosen on, as a tool's command or a move Hide makes does.
    pub(crate) fn on_screen<R>(
        &mut self,
        screen: Option<LookScreen>,
        step: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let Some(screen) = screen else {
            return step(self);
        };
        let before = self.look.sent_from.replace(screen);
        let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| step(self)));
        self.look.sent_from = before;
        match answer {
            Ok(answer) => answer,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }

    /// Runs one selection. `change` may move any input of the look, and the
    /// rows are read once, as of the look it leaves, when the outermost
    /// selection completes (`follow_operator_look`); a selection inside
    /// another is part of it. Answers what `change` answered and whether that
    /// read moved a row, which the caller announces with its own change. A
    /// panic ends the selection unread and goes on unwinding.
    pub(super) fn change_look<R>(&mut self, change: impl FnOnce(&mut Self) -> R) -> (R, bool) {
        self.look.open += 1;
        let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| change(self)));
        self.look.open -= 1;
        match answer {
            Ok(answer) => {
                // Pair view goes where the look went (D-45), before the rows
                // are read.
                if !self.look.selecting() {
                    self.follow_pair_look();
                    self.follow_keyboard_move();
                }
                (answer, self.follow_operator_look())
            }
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }

    /// Completes whatever moved the look outside a selection, such as a
    /// session that arrived: the rows are read if the look moved since they
    /// last were. Inside a selection it waits for that selection's end.
    /// Answers whether the read moved a row.
    pub(super) fn complete_look(&mut self) -> bool {
        self.change_look(|_| ()).1
    }

    /// The operator chose `pane` on this machine, or left none. Outside a
    /// selection this is one by itself and reads at once; answers whether
    /// that read moved a row.
    pub(super) fn set_operator_focus(&mut self, pane: Option<String>) -> bool {
        // Choosing the pane the core already has is a move too: a key typed
        // elsewhere just before it may still be on its way.
        self.terminals.keyboard_moved();
        let chosen = self.look.choosing();
        if self.look.focus == pane && self.look.chosen == chosen {
            return false;
        }
        let (moved, read) = self.change_look(|runtime| {
            runtime.look.focus = pane;
            runtime.look.choose_on(chosen)
        });
        self.keep_chosen_screen(moved);
        read
    }

    /// `device` is in front now. Outside a selection this is one by itself
    /// and reads at once; answers whether that read moved a row.
    pub(super) fn set_front_device(&mut self, device: Option<String>) -> bool {
        let chosen = self.look.choosing();
        if self.look.front == device && self.look.chosen == chosen {
            return false;
        }
        let (moved, read) = self.change_look(|runtime| {
            runtime.terminals.keyboard_moved();
            runtime.snapshot.navigator.focused_device_id = device.clone();
            runtime.look.front = device;
            runtime.look.choose_on(chosen)
        });
        self.keep_chosen_screen(moved);
        read
    }

    /// The operator chose on the screen the step running now was sent from,
    /// in a way that moves neither the focus nor the front: a pane, tab or
    /// Workspace of a device already in front (`request_remote_control`).
    /// The look is chosen there from now on, so a device a view brought
    /// forward counts again once this machine's window chooses in it; a
    /// tool's or the daemon's request keeps the screen it was chosen on.
    /// Outside a selection this is one by itself and reads at once; answers
    /// whether that read moved a row.
    pub(super) fn choose_look_screen(&mut self) -> bool {
        self.terminals.keyboard_moved();
        let chosen = self.look.choosing();
        if self.look.chosen == chosen {
            return false;
        }
        let (moved, read) = self.change_look(|runtime| runtime.look.choose_on(chosen));
        self.keep_chosen_screen(moved);
        read
    }

    /// The look moved to another screen with the front where it was: the
    /// saved front follows, so a front this machine's window chose again
    /// after a view is kept, and one a view chose after this machine's
    /// window is not (`LookInputs::front_to_keep`). Rare: it takes the
    /// operator going between a view and this machine's window.
    fn keep_chosen_screen(&mut self, moved: bool) {
        if moved {
            self.persist_current_ui_state();
        }
    }

    /// This machine's windows show `screen` now (`window_screen`), as hided
    /// sums them, and paired machines' screens in them show `shown_there`,
    /// this machine's own panes. Outside a selection this is one by itself
    /// and reads at once; answers whether that read moved a row or a View
    /// was seen.
    pub(super) fn set_window_screen(
        &mut self,
        screen: WindowScreen,
        shown_there: Vec<String>,
    ) -> bool {
        if shown_there.len() > MAX_SHOWN_THERE {
            self.push_diagnostic(
                "look.window_screen.refused",
                format!(
                    "A window report named {} panes shown on paired machines; at most {MAX_SHOWN_THERE} show at once",
                    shown_there.len()
                ),
            );
            return false;
        }
        let shown_there = shown_there.into_iter().collect::<BTreeSet<_>>();
        if self.look.own.screen == screen && self.look.shown_there == shown_there {
            return false;
        }
        crate::diagnostic!(serde_json::json!({
            "component": "runtime", "kind": "look.window_screen",
            "screen": screen.as_str(),
            "shown_there": shown_there,
        }));
        let shown_before = self.look.any_shows();
        let read = self
            .change_look(|runtime| {
                runtime.look.own.screen = screen;
                runtime.look.shown_there = shown_there;
            })
            .1;
        let woke = self.agent_sleep_screen_moved(shown_before);
        // A window holding the keyboard draws this machine's Views only
        // while one shows its own screen (`keyboard_draws`).
        self.settle_seen_views() | read | woke
    }

    /// What the window of this machine holding the keyboard draws, or none,
    /// as hided sums every window's report (`window_focus`). It moves no
    /// row's read, which a window's screen moves whether or not it holds the
    /// keyboard; answers whether it changed, the View in front of it seen
    /// then.
    pub(super) fn set_window_focus(&mut self, keyboard: Option<FocusScreen>) -> bool {
        if self.look.own.keyboard == keyboard {
            return false;
        }
        crate::diagnostic!(serde_json::json!({
            "component": "runtime", "kind": "look.keyboard",
            "screen": "own", "draws": keyboard.map(FocusScreen::as_str),
        }));
        self.look.own.keyboard = keyboard;
        self.settle_seen_views();
        true
    }

    /// Exactly `machines` show their view of this one now (`remote_views`,
    /// each by its key), and `keyboards` names what each of them that holds
    /// the keyboard draws. A keyboard of a machine that shows no view is
    /// refused with the list, which a view's keyboard never outlives.
    /// Outside a selection this is one by itself and reads at once; answers
    /// whether that read moved a row or a View was seen.
    pub(super) fn set_remote_views(
        &mut self,
        machines: Vec<String>,
        keyboards: BTreeMap<String, FocusScreen>,
    ) -> bool {
        if machines.len() > MAX_VIEWING_MACHINES {
            self.push_diagnostic(
                "look.remote_views.refused",
                format!(
                    "A view list named {} machines; at most {MAX_VIEWING_MACHINES} view this one",
                    machines.len()
                ),
            );
            return false;
        }
        if let Some(stray) = keyboards.keys().find(|key| !machines.contains(key)) {
            self.push_diagnostic(
                "look.remote_views.refused",
                format!(
                    "A view list named the keyboard of {}, which shows no view of this machine",
                    stray.get(..16).unwrap_or(stray)
                ),
            );
            return false;
        }
        let views = machines
            .into_iter()
            .map(|machine| {
                let keyboard = keyboards.get(&machine).copied();
                (machine, keyboard)
            })
            .collect::<BTreeMap<_, _>>();
        if views == self.look.views {
            return false;
        }
        let named = |key: &String| key.get(..16).unwrap_or(key).to_owned();
        crate::diagnostic!(serde_json::json!({
            "component": "runtime", "kind": "look.remote_views",
            "machines": views.keys().map(named).collect::<Vec<_>>(),
            "keyboards": views
                .iter()
                .filter_map(|(key, keyboard)| Some((named(key), keyboard.as_ref()?.as_str())))
                .collect::<BTreeMap<_, _>>(),
        }));
        let shown_before = self.look.any_shows();
        let read = self.change_look(|runtime| runtime.look.views = views).1;
        let woke = self.agent_sleep_screen_moved(shown_before);
        // A view holding the keyboard sees the View in front of it
        // (`keyboard_draws`).
        self.settle_seen_views() | read | woke
    }

    /// The phones have exactly `panes` and the Hide Bot threads `threads`
    /// open now. Outside a selection this is
    /// one by itself and reads at once; answers whether that read moved a
    /// row.
    pub(super) fn set_phone_look(
        &mut self,
        panes: BTreeSet<String>,
        threads: BTreeSet<u64>,
    ) -> bool {
        if self.look.phones == panes && self.look.phone_threads == threads {
            return false;
        }
        self.look.unseen.seen(&panes, &threads);
        self.change_look(|runtime| {
            runtime.look.phones = panes;
            runtime.look.phone_threads = threads;
        })
        .1
    }

    /// Windows and views show exactly the Hide Bot threads `threads` now
    /// (`window_thread`). Outside a selection this is one by itself and reads
    /// at once; answers whether that read moved a row.
    pub(super) fn set_shown_threads(&mut self, threads: Vec<u64>) -> bool {
        if threads.len() > MAX_SHOWN_THREADS {
            self.push_diagnostic(
                "look.window_thread.refused",
                format!(
                    "A window report named {} shown threads; at most {MAX_SHOWN_THREADS} show at once",
                    threads.len()
                ),
            );
            return false;
        }
        let threads = threads.into_iter().collect::<BTreeSet<_>>();
        if self.look.shown_threads == threads {
            return false;
        }
        crate::diagnostic!(serde_json::json!({
            "component": "runtime", "kind": "look.window_thread",
            "threads": threads,
        }));
        self.change_look(|runtime| runtime.look.shown_threads = threads)
            .1
    }

    /// Reads every row again when the operator's look has moved from the
    /// look the rows were last read with, then settles what an empty chair
    /// read (`away.rs`), and does nothing otherwise or while a selection is
    /// under way; true when that changed a row.
    ///
    /// This is the one place a moved look is read, whatever moved it: a pane
    /// or tab chosen on this machine, a device brought forward or left, the
    /// tab a device's window shows, a device's own keyboard, this machine's
    /// windows going to another computer's screen or back, a view shown or
    /// left, a phone, a pane of this machine's a paired machine's screen
    /// shows, a Hide Bot thread a window shows. A
    /// device's own keyboard that already rests on a pane sends nothing new,
    /// so the read cannot wait for the device's next session.
    fn follow_operator_look(&mut self) -> bool {
        if self.look.selecting() {
            return false;
        }
        let read = self.operator_look() != self.read_look && self.refresh_read_state_everywhere();
        read | self.settle_unseen()
    }
}
