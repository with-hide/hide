# 0063. A paired machine's view is the operator

- Status: Accepted
- Date: 2026-11-29
- Code: `hide-core/src/runtime/look.rs`, `hide-core/src/runtime/unseen_views.rs`, `hide-core/src/runtime/agent_sleep.rs`, `hided/src/remote_screen.rs`, `hided/src/server/event_class.rs`, `desktop/src/main/browser.ts`, `web/src/viewFocus.ts`, `web/src/windowFocus.ts`, `web/src/missionReveal.ts`

## Context

The operator's MacBook rail shows the Mac mini's own Hide screen ([0042](0042-another-machines-screen.md)).
An agent of the Mac mini's core opened a View, the operator looked at it in that tile with the keyboard there, and its `볼 것` never cleared.
A View is seen only in front of a screen that holds the keyboard (PRD unseen-agent-views D-07), and the core heard the keyboard only from this machine's own windows (`window_focus`): the page in another machine's view said nothing of its focus (0042), hided refused it from a `remote` connection ([0041](0041-peer-connection.md#which-connection-may-send-what)), and the core kept it outside the operator's look, in `Runtime::window_focus`.
The Mac mini has no window of its own, so nothing on it was ever seen, while the rows of the same pane were read through that very view (`remote_views`).
About twenty fixes since 2026-11-07 each wired one way of looking into one feature, and the features disagreed: agent sleep counted the tabs in front as on screen while every window showed another computer's screen, and missed this machine's panes a paired screen showed in a window here, and a mission's first plan opened under another computer's screen.

## Decision

A paired machine that shows this machine's screen is the operator, for every feature that asks whether the operator looks (operator decision 2026-11-29, mission-116): a row's read, a View to look at, the tab in front of Desk's desk, the desktop notice that follows them, and agent sleep's "on screen".
For the look only, this replaces 0042's "says nothing of its focus" and PRD device-connect-iroh D-60 and D-67's "no one in front of this machine": whether someone sits at this machine (`desktop_activity`) and the phone's rest that follows it stay this machine's windows' alone, and a view never says which screen this machine's windows show (`window_screen`).
Since 2026-12-31 that seat also ends the look of this machine's own windows: with nobody there they look at nothing, while a view that shows goes on looking ([read-axis.md](../status-model/read-axis.md)).
A machine whose hosts say nothing, or that has none, keeps counting its own screen as looked at.

**One model.**
Every input of the operator's look lives in `hide-core/src/runtime/look.rs`, on screens: this machine's own windows, taken together (`LookScreen::Own`), and each paired machine's view of this one, by that machine's key (`LookScreen::View`).
Each screen has the same two levels: whether it shows now, and what it draws while it holds the keyboard, the Workspace screen or Desk's desk (`FocusScreen`).
A row is read while the screen its focus was chosen on shows ([status-model.md](../status-model.md#hide-owns-the-read-axis-at-pane-level)); a View in front of the Workspace and the tab in front of Desk's desk are seen while a screen that shows holds the keyboard drawing it (`LookInputs::keyboard_draws`), on every screen by the same rule ([status-model.md](../status-model.md#a-view-to-look-at)).
Every screen draws the core's one front Workspace and the one desk of Desk's in front (the room's or a thread's, [0032](0032-desk.md)), so two screens holding the keyboard at once see the View in front of each.
A feature reads only what `look.rs` answers (`looking_focus` and `chosen_shows` for a row, `keyboard_draws` for a View, `any_shows` and `shown_there` for agent sleep, `shown_threads` for an open Hide Bot thread's replies) and never an input; `Runtime::window_focus` is gone.

**The view's keyboard.**
A view holds the keyboard while its tile does, never because the window it is drawn in does (operator decision 2026-11-29): that window is focused and the keyboard is in the tile's own view or in a page that view placed in it, the rule the tile's clipboard already follows (`window.isFocused() && contents.isFocused()` in `desktop/src/main/remoteScreens.ts`).
The desktop that draws the tile tells its page that, and only that (`window-focus`, `BrowserViews.tileHasKeyboard` in `desktop/src/main/browser.ts`): each tile hears its own, when it changes, so the keyboard in this window's sidebar or in another tile holds none for it.
A new screen holds none until its tile takes the keyboard and is told so at once, each new document of it is told again once it is ready, and its preload hands the last report to a listener that comes later (`desktop/src/preload/remote.ts`); the page starts with none until told (`installKeyboardOwner` in `web/src/viewFocus.ts`).
A page includes a page the view placed because that page is drawn in the tile and typed in for it, as this machine's own browser pages leave this window's keyboard where it is.
The page says `window_focus` as a window of this machine does, from the same rule (`keyboardScreen` in `web/src/windowFocus.ts`: shown, holding the keyboard, and the screen it draws; `pageLooked` in `web/src/viewFocus.ts` is the one rule a page reads for that), and the class table admits it from a `remote` connection (`Window` class, `hided/src/server/event_class.rs`).
hided keeps it on the view's seat (`remote_screen::Seat::hold_keyboard`), never in the sum of this machine's windows (`demand::FocusDemand`), and tells the core the views seated now with what each that holds the keyboard draws (`remote_views` `keyboards`), under the seats' lock, so the changes arrive in order.
The keyboard ends with its seat: a newer view of the same guest starts with none, the view it replaced can no longer move it, and the seat's end, whether its tile was hidden, its socket closed or its window went, takes it along in the same message.
So a window that closes tells its tiles nothing: Electron destroys it before it says `closed`, and the page manager lets go of it and of its screens before any page closes (`BrowserViews.attach`), so nothing that runs while they close reads that window.
The core refuses a keyboard named for a machine that shows no view.

**Agent sleep.**
Agent sleep's "on screen" holds no tab while no screen shows this machine, every window of it showing another computer's screen and no view seated, and holds this machine's panes a paired machine's screen shows in a window of this one, as the read axis reads them (`agent_sleep_on_screen`).
So while nothing shows this machine, the agent in its tab in front can sleep by the hours, `hide agent sleep` no longer refuses it as `agent_sleep_on_screen`, and a finished automation run in that tab is no longer held open as `on_screen` ([0031](0031-automations.md)).
A screen of this machine showing it again after none did, its own window back on its own screen or a paired machine's view seated, is a visit of the tab in front, this machine's or the device in front's, which wakes the agent asleep there as a visit that changes the tab on screen does (`agent_sleep_screen_moved`, [0020](0020-agent-sleep.md)); a closed run's terminal stays closed.

**A machine with no window of its own is left as it is.**
While no window of this machine reports, hided keeps the screen it last told the core and a launch starts at this machine's own (`demand::ScreenDemand`, `OwnWindows`), so the Mac mini still counts its own screen as shown: a look chosen there is read, and its tabs in front are on screen, with nobody looking.
Changing that needs its own decision (operator decision 2026-11-29): pages that never say what they show rely on it, and so do the e2e fixtures, which drive a daemon with no window and whose agents' turns are months old, so a daemon showing nothing put them to sleep as idle at once.
The table test asserts today's answer for those cells as a known follow-up (`Cell::FollowUp`).

**What the page decides by itself.**
A page reads the same rule for what it decides without the core: a mission's first plan opens pinned only on the pane of the Workspace this window's keyboard draws (`missionReveal.ts` reads `keyboardScreen`), so never under another computer's screen.

## Consequences

In the reported setting the View the operator looks at in the Mac mini's tile with the keyboard there is seen, and its `볼 것`, its badge and its notice go with it; leaving the tile, or the keyboard leaving the tile for this window's sidebar, another tile or another app, leaves the next one unseen.
A tile without the keyboard also draws no keyboard emphasis in its page, as a window in the background draws none.
On the Mac mini a pane chosen on its own screen is still read with nobody looking; a View there is seen only through a view holding the keyboard, since no window of its own holds one.
A paired machine's page draws this machine's work there as a terminal (`web/src/GuestPaneScreen.tsx`), never this machine's Views, so a View an agent in that work opened is seen only on a screen that draws this machine's Views.
The table of every way of looking against each feature is one test, `hide-core/src/runtime/tests/look_table.rs`, and the wake on return is `a_screen_showing_this_machine_again_wakes_the_agent_asleep_in_front` in `hide-core/src/runtime/tests/agent_sleep.rs` and, for a device in front, `a_screen_showing_this_machine_again_wakes_the_agent_asleep_in_the_device_in_front` in `hide-core/src/runtime/tests/device_sleep.rs`; the tile's keyboard is held by `a remote screen's keyboard` in `desktop/src/main/browserRemote.test.ts`, the preload's and `remoteScreens.ts`'s tests beside it, and `web/src/windowFocus.remote.test.ts`; the wire is held by `a_view_with_the_keyboard_sees_what_is_in_front_of_it_and_nothing_once_it_lets_go` (Unix, whose commands bind to a checkout by their working directory) and `the_host_s_core_hears_a_view_s_keyboard_with_the_views_and_never_past_its_seat` (every system) in `hided/tests/it/pairing/remote_view.rs`, `a_remote_screen_works_but_lets_nothing_in` in `hided/src/server/event_class.rs`, `the_machines_showing_this_one_are_the_guests_seated_now_each_with_its_own_keyboard` in `hided/src/remote_screen.rs` and `the_core_hears_another_computer_until_a_window_shows_its_own_and_keeps_it_when_the_last_goes` in `hided/src/demand.rs`.
