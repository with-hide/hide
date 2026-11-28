# 0063. A paired machine's view is the operator

- Status: Accepted
- Date: 2026-11-29
- Code: `hide-core/src/runtime/look.rs`, `hide-core/src/runtime/unseen_views.rs`, `hided/src/remote_screen.rs`, `hided/src/demand.rs`, `web/src/windowFocus.ts`

## Context

The operator's MacBook rail shows the Mac mini's own Hide screen ([0042](0042-another-machines-screen.md)).
An agent of the Mac mini's core opened a View, the operator looked at it in that tile with the keyboard there, and its `볼 것` never cleared.
A View is seen only in front of a screen that holds the keyboard (PRD unseen-agent-views D-07), and the core heard the keyboard only from this machine's own windows (`window_focus`): the page in another machine's view said nothing of its focus (0042), hided refused it from a `remote` connection ([0041](0041-peer-connection.md#which-connection-may-send-what)), and the core kept it outside the operator's look, in `Runtime::window_focus`.
The Mac mini has no window of its own, so nothing on it was ever seen, while the rows of the same pane were read through that very view (`remote_views`).
About twenty fixes since 2026-11-07 each wired one way of looking into one feature, and the features disagreed: with no window connected a look chosen on this machine kept being read, agent sleep counted the tabs in front as on screen while nothing showed them, and a mission's first plan opened under another computer's screen.

## Decision

A paired machine that shows this machine's screen is the operator, for every feature that asks whether the operator looks (operator decision 2026-11-29, mission-116): a row's read, a View to look at, the tab in front of Desk's desk, the desktop notice that follows them, and agent sleep's "on screen".
For the look only, this replaces 0042's "says nothing of its focus" and PRD device-connect-iroh D-60 and D-67's "no one in front of this machine": whether someone sits at this machine (`desktop_activity`) and the phone's rest that follows it stay this machine's windows' alone, and a view never says which screen this machine's windows show (`window_screen`).

**One model.**
Every input of the operator's look lives in `hide-core/src/runtime/look.rs`, on screens: this machine's own windows, taken together (`LookScreen::Own`), and each paired machine's view of this one, by that machine's key (`LookScreen::View`).
Each screen has the same two levels: whether it shows now, and what it draws while it holds the keyboard, the Workspace screen or Desk's desk (`FocusScreen`).
A row is read while the screen its focus was chosen on shows ([status-model.md](../status-model.md#hide-owns-the-read-axis-at-pane-level)); a View in front of the Workspace and the tab in front of Desk's desk are seen while a screen that shows holds the keyboard drawing it (`LookInputs::keyboard_draws`), on every screen by the same rule ([status-model.md](../status-model.md#a-view-to-look-at)).
Every screen draws the core's one front Workspace and one Desk's desk, so two screens holding the keyboard at once see the View in front of each.
A feature reads only what `look.rs` answers (`looking_focus` and `chosen_shows` for a row, `keyboard_draws` for a View, `any_shows` and `shown_there` for agent sleep) and never an input; `Runtime::window_focus` is gone.

**The view's keyboard.**
The page in another machine's view says `window_focus` as a window of this machine does, from the same rule (`keyboardScreen` in `web/src/windowFocus.ts`: shown, focused, and the screen it draws), and the class table admits it from a `remote` connection (`Window` class, `hided/src/server/event_class.rs`).
hided keeps it on the view's seat (`remote_screen::Seat::hold_keyboard`), never in the sum of this machine's windows (`demand::FocusDemand`), and tells the core the views seated now with what each that holds the keyboard draws (`remote_views` `keyboards`), under the seats' lock, so the changes arrive in order.
The keyboard ends with its seat: a newer view of the same guest starts with none, the view it replaced can no longer move it, and the seat's end, whether its tile was hidden, its socket closed or its window went, takes it along in the same message.
The core refuses a keyboard named for a machine that shows no view.

**No window.**
A screen no window draws shows nothing: while no window of this machine reports what it shows, hided tells the core `none` (`demand::ScreenDemand`), and a launch starts there.
A look chosen on this machine's own windows then waits until a window shows its own screen, as it waits while every window shows another computer's; the Mac mini is looked at only through the views that show it.
Agent sleep's "on screen" holds no tab while no screen shows this machine, and holds this machine's panes a paired machine's screen shows in a window of this one, as the read axis reads them (`agent_sleep_on_screen`).

**What the page decides by itself.**
A page reads the same rule for what it decides without the core: a mission's first plan opens pinned only on the pane of the Workspace this window's keyboard draws (`missionReveal.ts` reads `keyboardScreen`), so never under another computer's screen.

## Consequences

In the reported setting the View the operator looks at in the Mac mini's tile with the keyboard there is seen, and its `볼 것`, its badge and its notice go with it; leaving the tile, or the keyboard leaving the tile, leaves the next one unseen.
A window that reconnects shows nothing for that moment, so a turn that ends then is news until the window says it is back, which reads it at once; an older page that never says what it shows counts as no window, which costs a notification and never misses one, the trade the operator chose on 2026-11-27.
A paired machine's page draws this machine's work there as a terminal (`web/src/GuestPaneScreen.tsx`), never this machine's Views, so a View an agent in that work opened is seen only on a screen that draws this machine's Views.
The table of every way of looking against each feature is one test, `hide-core/src/runtime/tests/look_table.rs`; the wire is held by `a_view_with_the_keyboard_sees_what_is_in_front_of_it_and_nothing_once_it_lets_go` in `hided/tests/it/pairing/remote_view.rs`, `a_remote_screen_works_but_lets_nothing_in` in `hided/src/server/event_class.rs`, `the_machines_showing_this_one_are_the_guests_seated_now_each_with_its_own_keyboard` in `hided/src/remote_screen.rs` and `the_core_hears_another_computer_until_a_window_shows_its_own_and_none_when_the_last_goes` in `hided/src/demand.rs`.
