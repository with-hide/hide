# Agent areas, focus mode and the pane floor

- Code: `hide-core/src/agent_groups.rs`, `web/src/TabBar.tsx`, `web/src/PaneGrid.tsx`, `web/src/PairLayer.tsx`, `web/src/pairView.ts`, `hide-core/src/runtime/pair_view.rs`, `hide-core/src/runtime/pane_floor.rs`, `hided/src/pane_sizes.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Agent areas

Each checkout has an ungrouped collection and up to 32 named groups, one level deep.
A spawn's tab goes among the ungrouped tabs unless `hide agent spawn --group <name>` names one of the operator's groups ([Registering and spawning](../delivery/registration.md#agent-registration-and-spawning)): its tab goes in the operator's group of that name in the child's checkout, on this machine or a device, found by name and never a bot's group, and made when missing as the group menu makes one, so a long-lived agent a script respawns lands in the group made for it (with-hide/hide#4265).
The group in front stays, and so does the tab each of the group's areas shows: the tab joins the group's active area behind it, as an ordinary arrival does, by the placement a created tab's group is applied by (`Runtime::place_spawned_tab_in_group`, `agent_placements`), at once when its tab is already listed.
It is placed when the spawn opens or finds its tab, before the spawn records its pane, so a later move of the operator's stands and a retry whose spawn already recorded its pane places nothing.
`--group` with `--beside`, whose child opens in the caller's tab, is refused `group_with_beside`, with `--parent`, whose child's tab is drawn under its parent's, `group_with_parent`, and a name a group cannot take `invalid_group_name`, all before anything is registered, reserved or created; a checkout whose groups cannot take the tab once the agent started (32 groups) leaves it ungrouped, with the diagnostic `spawn.group_refused`.
Moving a tab to another group is its menu's Move to group; a drag moves a tab only between the areas of the group on screen.
Existing tabs, named or unnamed, stay ungrouped; a tab name never creates a group.
The group selector, actual tabs and New tab share the existing tab-bar row, with no Add agent button and no additional group header above the canvas, on local and connected devices.
Each group owns its Agent area tree, tab order and selection; selecting a group restores that tree, while Files keeps the checkout's own View tree and per-tab bookmarks.
The selector offers Create group, Rename group and Ungroup, and the tab menu can create a group around a tab, move it to another group or remove it from its group.
A move puts the whole tab at the end of the destination's active area and selects it; its panes, processes, conversations and bookmarks stay with it.
An emptied non-root area collapses, but an empty group's root stays.
Group names are trimmed, contain 1 to 80 Unicode characters with no line breaks or control characters, and must be distinct by exact name among the checkout's own groups; groups stay in creation order.
Desk files the sessions it starts in a reserved group, made as `Desk` in the checkout the first time Desk starts one there and found by its role, never by its name (`GroupRole` in `hide-core/src/agent_groups.rs`): the operator's own group may also be named `Desk` without clashing, and renaming the reserved one keeps it Desk's.
It is drawn with Desk's mark (◆, `GroupMark`) wherever a group is named, the sidebar's group line, the tab bar's selector and its list and a tab's move-to-group list, where the operator's own groups draw the briefcase.
It renames and ungroups like any group; once ungrouped, Desk's next session there makes it again.
It counts toward the 32, and with 32 groups already Desk's session stays where it started and the refusal goes to the diagnostic log.
A saved group named `◆ Desk` from before reserved groups is read as Desk's reserved group and renamed `Desk` when the checkout has none, and a second saved group of the same role becomes the operator's own.
Ungroup moves the group's tabs in order to the end of the ungrouped active area and closes no session.
Undo restores the last ungrouping while its session-local receipt remains valid, until the next group mutation or the checkout's saved state is unloaded; Undo is shown only while it can act and does not survive restart.

New tab opens one terminal immediately in the chosen area's bar, in the selected group, without an instruction field or provider picker.
Beside an Agent area's New tab a `▾` opens a menu of what a new tab can be: `터미널` with the new tab chord, which is New tab itself, and `에이전트 시작…` with ⌘N, which opens the [Start panel](start-usage.md#start-panel); a View area has no such menu.
The button, keyboard shortcut and checkout menu use this same behavior on this machine and connected devices.
Previously saved drafts remain available to finish or close.
An empty group creates its first draft when a start is requested.
Empty groups and grouped or ungrouped drafts show the instruction field, the shared provider/model picker and Start, with `Start with terminal` always visible under that start flow as a text button with a terminal icon, quieter than Start.
Terminal start needs neither an instruction nor an agent selection.
The first start fills that draft's position with the live tab.
A tab whose pane is alive always shows that pane, whatever its start's receipt says, so a question the agent stops on (a folder-trust screen, a login) is answered in its terminal.
A start of a live tab that is still being confirmed, whose first prompt Hide could not confirm, or whose agent failed is reported by the start notice, with Retry and Show terminal, and by the tab's status, never by a start form over the terminal; the start form appears only where there is no pane, in a draft or an empty group.
The start notice is drawn from the start's saved receipt too, so after a restart, or once another start took the core's task slot, an unconfirmed or failed live-tab start still says so and offers Check start status and Show terminal; the check recovers the original intent in the same pane, and its answer returns as the start notice, with Retry for a failed agent; while the check runs it cannot be pressed again, and a check that fails or is refused keeps the notice, says why, and offers the same intent's check again.
Dismissing that notice ends it for the page's lifetime.
New tab remains the tab bar's creation entry point.
Starting in an enlarged pane returns that tab to its split layout and keeps its existing terminals running.
While a start is being confirmed its temporary terminal occupies the existing reservation and does not appear as another tab.
The internal creation label is never shown as a pane or tab name and is not copied into a reopened terminal.
The picker uses the same supported kinds, model validation and remembered defaults as the [Start panel](start-usage.md#start-panel), with no effort choice.
Pending starts keep the submitted inputs, prevent another submission, and show their progress or actionable failure where the start was requested.
An uncertain result offers Check status for the original intent, never a fresh start merely because an answer was lost; a definite failure can retry that intent.
A failed status check shows its reason immediately and offers another check of the same intent while the original effect remains uncertain.
If a definitely failed start's tab has since moved, the form keeps its inputs and submits a new intent at the tab's current location.
Unsent input follows the same draft or live tab through moves, ungrouping and Undo.
The text survives navigation and failure for this page's lifetime, as the start panel's text does, but is not saved across an app restart.
After restart the saved intent can still be checked without recovering or resending its prompt: a start with no pane from its form, a start that made a live tab from the start notice.
If the original terminal's identity cannot be proven, the check keeps the result uncertain and never starts a replacement process.
A disconnected device disables the start controls and sends no start; Enter during IME composition does not submit.

Tabs have no numbered shortcut or hold keycap; ⌃⇥ steps through the recent tabs (see Keyboard shortcuts per system).

At most 64 normal Agent tabs are placed across all the checkout's groups together, counting drafts, live tabs and pending admissions; each group has up to six areas and three split levels.
New tab, Reopen that needs a tab, and protected replacement close count pending admissions and refuse before any external effect when full; the existing notice asks the operator to close a tab.
After an ambiguous creation reply, Hide checks the request marker once without resending the mutation.
An unconfirmed creation retains its request-specific place and reports that uncertainty in the same notice; elapsed time alone never frees the place.
External tabs beyond the cap remain in the engine's topology, with their waiting count in that same notice, and enter the active area in authoritative order when a slot opens.
A waiting tab cannot take Hide's keyboard or active-tab selection.
This boundary is an Observer-approved, user-vetoable implementation assumption from the Agent groups contract.

Agent Views draws the selected group's area tree, separate from the documents' View tree.
Each area keeps its own tab bar and New tab button, and draws its active draft or live pane canvas; dividers separate areas.
Keyboard ownership is shown by depth across Agent Views and the lane: only the pane or View area holding the keyboard stays unveiled, with no user-accent selected-tab underline; the keyboard pane among other panes also marks its head with a lighter ground ([views.md](views.md)).
Arriving at a pane from elsewhere (a sidebar project or 태스크 row, Ctrl+Tab and the other recent cycles, a list, a link, ⌘K) draws a primary ring around it once, at once and fading out over `--motion-pane-arrive` (1.5 s), when it holds the keyboard among other panes; a press inside the canvas, a split, a new agent's pane, a pane alone or zoomed, focus mode and a reduced-motion setting draw none, and the operator's next key or press before the keys land drops it (`arrivedPane` in `web/src/navigation.ts`, `useArrivalRing`, `PaneArriveRing` in `web/src/components/focus-veil.tsx`; operator decision 2026-12-20).
Clicking a tab or pane activates its area and sends the keyboard to that pane.
All shown tabs of the selected group stay attached and awake, while only its active area's live tab receives read and sleep-visit updates.
Hidden groups add no shown-tab attachments, polling or PTY restart; the existing recent-tab attachment policy still applies.
Pane headers, child chips, relationship controls and pane splits remain inside each canvas; find belongs to the focused pane.
⌘F on a full-screen Claude Code or Codex pane opens that agent's own search over its whole conversation in the pane, with the agent's own keys and count (Claude Code: type, Enter, `n`/`N`; Codex: type, Enter, Ctrl+P), and no find bar appears; any other pane, and an agent drawing inline, gets the find bar.
The find bar, on a terminal and on a conversation alike, is drawn inside the pane it searches at the pane's width, never across the area: under the head over the terminal, whose grid gives the bar its rows, and under the turn row over the conversation (`FindBar` in `web/src/Overlays.tsx`, drawn by `PaneView` for the pane that holds the keyboard, a device's pane and a zoomed one included); in a narrow pane its field shrinks and the count and buttons stay whole.
While it is open it belongs to the keyboard's pane: a click on another pane draws it there, empty, without taking that pane's keys.

An Agent area's tabs share its bar the way a browser's tabs do (`web/src/TabBar.tsx`), shrinking in three continuous stages so the bar is used to its end and the selected tab keeps its title longest.
While an equal share still holds the title minimum, each tab asks for the preferred width and all shrink alike with their titles.
Below that the selected tab keeps the title minimum with its title and close control, and the other tabs split the rest alike down to the icon identity width.
An unselected tab narrower than the title minimum draws its marks and a truncated title with narrow padding and no close control, and below the icon identity plus one control it draws its marks alone, centred.
Once every other tab is a mark, the selected tab gives up width from the title minimum, keeping its close control and a truncated title while it holds the icon identity plus two controls, and below that it becomes its marks with its close control; less than one control's width can then stay empty at the bar's end.
The strip scrolls only when even that selected mark and the other marks overflow.
The same width and tab count always draw the same strip whichever way the window was resized, a resize never paints an overflowing frame, and opening, closing or selecting a tab shares the bar again at once.
A tab being renamed keeps the preferred width at every density, and each tab's tooltip and accessible name still give its agent, full title, state and agent pane count.
Two or more agent panes in the same tab add a neutral pane icon and count beside the title; shell panes and an agent's internal subagents ([Subagents](agent-rows.md#subagents)) do not count.
One agent pane shows no count beside the title.
The count folds away while renaming, at compact and mark density, or when the title slot holds less than two small controls, leaving the title and close or shortcut control their room.
The full count remains in the tooltip and accessible name at every density.
Agent and View areas share the drag, divider and narrow-window controls described below.
A drag keeps its original tab in place and changes no terminal size until a valid drop.
Dropping on a tab bar reorders or moves the tab; dropping on a content edge highlights the new half with Split left/right/up/down and creates another area on release.
Moving the last tab out collapses its area, as does closing it or its disappearance from the engine.
Closing a tab, or its only pane, takes the tab out of its area the moment the close is approved, without waiting for the engine: the area shows the tab it showed before it, or collapses when the tab was its last, and when the closed tab held the keyboard the keyboard goes to what is now shown in its place (the area's next tab, or the neighbouring area's), never to the next tab in the engine's order.
When that close leaves the checkout in front with no tab at all, the operator is done there: in the same frame the screen goes back to the most recent checkout of this machine they were in before it that still holds a tab and is not being removed, as choosing it from the sidebar would, and a reload opens there.
With no such checkout, the screen stays and the area shows its empty state; a tab off the strip (a delegated child's) still keeps the checkout, and a close Hide makes on its own (an agent's sleep) never moves the screen.
Nor does a wake Hide makes on its own: a letter that wakes a sleeping agent, or a finished mission that puts its workers to sleep, leaves the tab on screen, the keyboard focus and the open windows as they are, and an agent whose sleep closed its pane opens its new tab behind the one on screen.
A close the engine refuses, or one that fails before it is sent, puts the tab back where it stood, and the operator and the keyboard with it, to that checkout too, when nothing has moved since; a close whose result is unknown shows the tab again until the status check settles it.
A pane closing inside a tab that keeps other panes leaves the canvas the moment the close is approved, and its neighbours take its space as the engine will lay them out; its sidebar row stays until the engine confirms the close, and a close the engine refuses or cannot answer draws the pane back where it stood.
A split, a zoom or unzoom and a pane resize Hide asked for are drawn at once, a split as soon as the engine names the new pane, without waiting for the engine's layout; a new live tab replaces its draft in the same area when the engine answers its creation.
In the same frame a pane's rectangle changes, the terminal inside it takes the rows and columns that fit the new rectangle and its program redraws, without waiting for the engine: a pane's neighbour widens the moment the pane leaves, a zoomed pane fills the tab the moment it is zoomed, and a split pane's terminal shrinks to its half as soon as the engine names the new pane.
When the engine's layout differs from the drawn one, the engine's is drawn and each terminal in it takes that rectangle's grid, one more reflow; when it is the same, nothing moves again.
While a shell drag runs (`holdShellDrag`, such as a column's edge moving the sidebar or a list column live), a pane's box follows its rectangle but its grid waits: the pane is marked and nothing is fitted or sent, and once the drag mark goes each marked pane still shown takes the grid its box holds, one `terminal_viewport` and one `terminal_resize` per drag, so its program reflows once (`hostResized` in `web/src/terminals.ts`; operator decision 2026-12-12, mission-148, thread #105).
Changes to one tab's panes are made one at a time in the order asked, with up to eight waiting; a ninth waiting change is not made, and one the engine refuses drops the changes waiting behind it and draws the layout the engine confirmed.
Changes in different tabs never wait for each other.
A sole empty area shows the group's start surface.
Agent tabs cannot enter the lane, and a sole tab cannot split its own area.
Invalid size, area or depth limits show the forbidden cursor without an overlay; Escape, outside release and a vanished target leave the layout unchanged.
Each area scrolls its selected tab into view; when Agent Views are too narrow, an area switcher shows one area without changing the saved tree.

New tab, Split right/left/up/down, available directional Move commands, Rename…, Copy name and Close tab… form each tab menu.
A disabled split explains its reason, and opening the menu changes no selection.
Next and previous Agent area focus and Agent area grow and shrink are chordless commands of the shortcut registry (Settings › Shortcuts › Area commands, and the desktop Pane menu); they have no key until the operator binds one, and one that cannot run now does nothing.
Directional terminal focus stays within the keyboard owner's drawn tab and Agent area, on local and remote devices.
It selects the pane sharing the requested edge, preferring the greatest shared edge, then the closest perpendicular centre, then layout order.
At the outside edge, in a single-pane or zoomed tab, or while a sheet, menu, find bar or dialog holds the keyboard, it does nothing.
It never switches tabs or projects, and the destination receives the next terminal input through the existing pane-focus command.
The four commands are listed in the shortcut sheet, Settings and the desktop Pane menu; each can be rebound or reset.
An area's New tab adds at its end.
The new tab chord, ⌘T in the desktop app and ⌥T in a browser, opens where the keyboard is: with a View area focused it is that area's New tab, with an Agent pane focused it adds an agent tab at the end of the area showing that pane, and anywhere else (the sidebar, the Overview, the lane's tools, the Agent controls) it adds one to the Agent active area.
Agent Views and the documents keep separate active areas, so the chord follows the recorded keyboard owner, never whichever active area changed last.
Externally created ordinary tabs append to the ungrouped active area without changing the selected group or shown tab; the engine's own reorder never changes Hide's area order.
Delegated-only tabs remain absent from every bar and occupy the active canvas when chosen from the sidebar.
Choosing a normal tab or agent elsewhere, including the sidebar, search and recent history, selects its owning group and area before showing its tab and pane.

Group membership, drafts, trees, ratios and active selections return after restart.
Only authoritative topology removes missing live tabs; an unresolved catalog or connection does not erase saved groups or drafts.
Reopen closed tab uses the former group, area and position when they survive, otherwise the ungrouped fallback.
An older build may discard Agent layout state; returning starts with all current tabs in one area and keeps the View layout.
A Workspace of an SSH device the core dials has the same named-group and draft controls but keeps its existing single-area restriction within each group.
A machine that dials in to the core, which only a core moved before 1.2.0 left, keeps its Agent areas as this machine does: its engine shows the tab of the area in use, and the panes of every area's tab are live.

Closing a primary checkout's last tab or last pane closes it like any other tab, even while a linked worktree remains, and its linked worktrees stay open.

A tab the operator named is a place they keep, like a channel: its name outlives the agents in it.
A tab is named when the operator gave it its name through Rename, which Hide records for that tab; clearing the name in Rename makes it unnamed again.
A Rename on a tab whose focused pane runs an agent that has reported its session names that session instead ([Workspace](workspace.md)) and leaves the tab unnamed, so closing that pane with ⌘W no longer leaves a shell in the tab; before the agent reports a session (a new tab named before its first prompt, or an agent Hide reads no session of), the tab takes the name itself, as any tab does.
A name `hide agent spawn` gave, or one given before Hide recorded Rename, still shows on the tab and its sidebar line, but the tab behaves as unnamed until the operator renames it.
Closing a named tab's only pane while that pane holds an agent (its close button, ⌘W or ⇧⌘W on it, its pane menu, or a subtree close aimed at it) first splits a shell at the tab's checkout into the same tab, then closes the agent pane.
The tab stays in its place and holds the keyboard while the shell is made, and the keyboard moves to the shell once it is there; Reopen closed tab brings the agent back beside the shell.
The failure rules above hold: if the shell cannot be made, nothing closes; if the close is refused, the shell stays, and Retry close closes beside that same shell, making another only when the operator closed it meanwhile; a shell the engine made whose answer was lost, or that arrived after the close timed out, counts as that same shell.
Closing that shell while it is the tab's only pane, or Close tab… at any time, closes the tab and its name as before.
An unnamed tab, a delegated child's tab, a pane whose terminal the engine could not restore and a sleep's own close behave as any other close.
Reopen closed tab and a wake give a tab back the name it had, named again only when the operator had named it, so a tab never named comes back unnamed rather than named after the agent it showed.
An agent that quits on its own leaves its shell in the pane, as the engine starts agents inside the pane's shell, so its named tab stays without Hide doing anything.
A provider whose sleep closes its pane (Pi and omp; [ARCHITECTURE.md](../ARCHITECTURE.md#agent-sleep)) still takes a named tab whose only pane it is while it sleeps, and its wake opens a new tab under the same name.

## Focus mode

Its name on screen is `집중 모드` (`Focus mode`), which replaced `짝 보기` (`Pair view`) with the same ◧ mark and ⌘. (PRD lane-desk-pair-view D-55); the code and the PRD keep the name pair view (`pair_view`, `web/src/pairView.ts`).
Focus mode shows one pane beside its Agent tab's desk, the body between the sidebar and the rail split under the band that takes the tab row's place at a divider, half and half until the operator drags it (PRD lane-desk-pair-view D-08, D-16, D-47, B17).
In focus mode neither the left pane (local or connected-device) nor any of its View areas wears the `--pane-veil` focus veil, whichever side holds the keyboard; every other split outside focus mode keeps the depth veil rule (operator 2026-12-19; `PairPaneCanvas` in `web/src/PaneGrid.tsx`, `ViewTree` in `web/src/ViewAreas.tsx`).
On the usual screen the desk stands beside every pane of the tab (D-50); focus mode keeps one pane beside it and moves the others out of sight.
A View's chip under a row in a list (`LookChip`) and a `To look at` notification are a way in from anywhere: one `pair_view` that brings the pane's Workspace and device forward with it puts that agent's pane on the left and that View in front of its desk, and gives the View the keyboard rather than the pane (operator decision 2026-11-23).
Three ways in from the Workspace: ◧ beside the desk's `✕` on the usual screen, the pane head's mark so one mark means one thing (D-50), which puts the tab in front beside the pane of the agent it belongs to, or beside the focused pane when the tab is the operator's own (D-21); ◧ on a pane's head, in its menu or the terminal's menu; and ⌘. (Ctrl+Shift+. on Windows and Linux), which puts the focused pane beside the desk (B18, D-24).
With the keyboard on a desk tab, ⌘. enters focus mode as that tab's pin does: the tab stays in front beside the pane it belongs to, the agent that opened it or the pane whose terminal link opened it, a file outside the checkout included, and beside the focused pane only when it belongs to nobody (D-21, D-54).
A tab of the operator's own entered this way, by ⌘. or the desk's ◧, counts as one they opened during the mode: it stands the desk beside a focused pane with nothing of its own, and stays on the strip when another tab is chosen (D-60).
Entering, entering again after leaving, and coming back to a pane from another put in front of the desk the pane's View the operator last had in front, else the newest it opened, so the desk shows what the operator was looking at as ⌘E's fold does (operator decision 2026-12-19, replacing D-49's unseen first; a View not looked at keeps its `볼 것` mark on the strip); a record card of its session the operator opened on a desk counts as something it opened, and so does what the operator opened from the pane's terminal links, a shell's included (D-49, D-54).
Entering, and every move of the mode to another pane, also brings every other View that pane owns (the one owner rule below, which its `뷰 N개` list reads) onto the same desk behind the tab in front, from no desk or another tab's desk, each one not looked at with its `볼 것` mark, so the strip beside the pane lists what its `뷰 N개` list does (operator decision 2026-11-24).
They come newest first and only into the room the desk has: none of the desk's Views is taken off for them, the rest stay in the list, and a run's summary card stays on its run's desk.
Focus mode opens no card of its own: a pane with nothing of these, a shell or an agent that opened nothing, enters it from ⌘. and its menus all the same and is drawn alone, at the body's full width with no desk, with the band, the pressed ◧ and the sidebar mark as usual (D-53, D-56).
⌘E in focus mode folds the desk and stands it again, the mode staying on, the pane drawn alone while it is folded; ⌘E with nothing on the desk the strip shows stands nothing and only the log says so (D-57).
The desk beside the pane is on screen whatever the lane's own open state, so a press in a page's body there, from the first press after ⌘. or ⌘E, makes that page the keyboard's as on the usual screen, and ⌘W and the other View chords act on it (`deskOnScreen`, the web's form of the core's `pair_desk_drawn`).
The fold lasts only while that pane stays on the left: moving to another pane, leaving the mode or a restart brings the desk back standing, and so does a View opened or chosen onto it (D-57).
Pane zoom stays its own command (D-65, replacing D-57's merge of zoom into focus mode): ⇧⌘↩ (Alt+Shift+Enter on Windows and Linux) on a pane, and the menus' Zoom item, fill that tab's terminal area with the pane, tab by tab, whatever the desk does; only ⌘. turns focus mode on and off, and the menus keep Focus mode as its own item.
When the agent of a pane drawn alone opens a View, it comes onto the desk in front and the desk stands beside the pane as it does for any pane in focus mode (D-53).
A file the operator opens onto that tab's desk while the pane is drawn alone, from the Explorer, ⌘P or ⌘K, or by `hide file open` in that pane, stands the desk beside it with the file in front, and the pane stays on the left since the operator opened it (D-21); the desk's last View closing then leaves the pane alone again with the mode on.
The left half draws the pane's own terminal, moved from its tab's canvas, never a copy; the tab's other panes are out of sight with their terminals alive, fed and at their size, and the tab's pane layout and the engine's zoom are not touched while the mode is on (D-16, D-26).
The left terminal's grid changes once on entering and once on leaving, and once each time ⌘E folds or stands the desk beside it (B29, D-57); the other panes are out of sight already, so ⇧⌘↩ on the pane does nothing while focus mode is on and the menus' Zoom item is off with why (B29, D-65).
The desk takes the right side; a tool opened meanwhile stands beside the desk at its width, the desk keeping the rest (B15), and Expand, the desk's button beside its `✕` or ⇧⌘↩ with the keyboard on the desk, fills the body with the desk and returns to the pane and desk, focus mode staying on and the left terminal keeping its width under it so neither step resizes it; leaving focus mode while the desk is expanded leaves the lane closed and unexpanded (B29, D-59).
The divider between the left terminal and the desk is the lane's divider part: dragging it moves a guide and lands once on release, so the left terminal's grid changes once per drag; the split is one ratio for the mode, kept while focus mode is off and after a restart, each side kept above its own minimum; a body too narrow for both minimums splits at the ratio alone (D-47).

Focus mode is unmistakable in three places at once (D-17, B22, D-61): the tab row's place holds a band in the focus mode accent's tint, `◧ 집중 모드`, the name the left pane's head shows, and `원래 화면으로 ⌘.`, which leaves; the left pane's ◧ is drawn pressed in the accent, its hint and accessible name `원래 화면으로 ⌘.`; and the same mark stands on the paired agent's sidebar row.
The band is as tall as the tab row, so the body is as tall as outside the mode and entering moves no terminal row; while the mode is on the tab row, its group selector and its + are hidden under the band and out of the pointer's and the keyboard's reach, and the operator moves to another pane or tab with ⌃⇥ and the sidebar, the band's name following the pane the mode moves to.
The band holds nothing else: no to-do, question or note chips (D-62); the desk draws no pin, which is a way in only (D-42), and an expanded desk covers the band as it covers the tab row.
The desk keeps its `✕` at the right end of its tab row, the same part, icon, hint and place as on the usual screen, after the `⋯` and Expand (the ◧ beside it is not drawn); in focus mode it is ⌘E's fold, the same `pair_view_desk` event and not a lane close, so the pane takes the full width with the mode still on (`closeDocuments` in `actions.ts`, D-57, D-63).
The left and right always have one owner (D-09): bringing another agent's desk tab in front takes that agent's pane to the left, a tab the operator opened leaves the left pane (B24, D-21), and choosing another pane of the tab from the sidebar, on this machine or a device, takes it to the left with its own View on the right, or, when it has nothing to show, draws it alone with the mode still on, so the pane chosen is on screen (B25, D-45, D-53).
Entering by ◧ (the pane's or the desk's), ⌘., and choosing another pane from the sidebar, gives the left pane the keyboard, so the keys, ⇧⌘W and the text scale reach the pane on screen; a desk tab the operator brings in front moves the left pane and leaves the keyboard on the desk, where the operator pressed, and leaving keeps the keyboard on the pane the mode showed last.
The desk's tab strip shows only the left pane's tabs, what its agent opened and what its terminal's links opened, by the one owner rule below, and what the operator opens while focus mode is on (an Explorer, ⌘P or ⌘K open), which stands in front (D-60, narrowing D-41).
The desk keeps the list of the session in use at its left, as on the usual screen ([The right lane](workspace.md#the-right-lane)): the left pane's, which moves with focus mode as ⌃⇥ or a sidebar row takes the mode to another pane (operator decision 2026-12-11).
With the keyboard on the desk, ⌃⇥ and the tab beside (⇧⌘] and ⇧⌘[) walk only these tabs, so neither reaches another pane's file (`stripDisplays` in `web/src/pairView.ts`).
Every other tab folds into one `다른 것 N ▾` (`Others N`) menu at the strip's end: another agent's, in the same Agent tab or another, listed under its agent, and what the operator opened before the mode, listed under `내가 연 것` (`Opened by you`); choosing one brings it in front, an agent of the same Agent tab taking the left with it (D-41).
The rule holds the same after a close and after the mode moves to another pane or tab: a closed front tab is followed by the newest tab the strip shows, never by a folded one; the core names the folded tabs (`folded` on the focus mode), and the web only reads them.
Which pane a desk tab belongs to is the core's one rule (`owner_pane` on each display): an agent's View its opener's pane now, a card its owner's (a record's or a plan's session, a mission's Conductor, the agent that made a pull request), as the card's path line shows it, a session's tab the pane it was opened beside, and a View opened from a pane's terminal links that pane, by its terminal; the last open names it, so an agent's View a shell's link opens again is the shell's (D-54).
The sidebar stays visible and live; a hidden pane that waits on the operator reaches Needs You, and focus mode draws nothing more for it (B23).
The band's `원래 화면으로`, the pressed ◧ or ⌘. from anywhere leaves focus mode for the tab's terminals alone: every pane of the tab comes back at its place and size, a tab zoomed before the mode is unzoomed, and the lane is closed, desk and tool column alike, so leaving looks the same whatever the screen was before (operator decision 2026-11-24, replacing B26's screen before and D-51).
Focus mode is one mode for the window, not a tab's (D-45, replacing D-15): while it is on, going to another agent's pane by ⌃⇥, the sidebar or a tab switch keeps it, that pane on the left and its agent's View in front of its own tab's desk; a pane with nothing to show, such as a shell, is drawn alone at the full width (D-53, replacing D-45 and D-49's tab layout); turning it off turns it off everywhere, and nothing turns it on again when the operator comes back to a tab.
The mode is saved, so a restart finds it on, drawn on the pane the operator is on.
Only ⌘. (Ctrl+Shift+. on Windows and Linux), the pressed ◧, the band's `원래 화면으로` and the left pane closing end it (D-46); a View closing or leaving the desk never does (D-64, replacing D-46's end on the left agent's last View): the desk stands only while it holds a tab the strip shows, so once the left pane's tabs and what the operator opened during the mode are gone it folds and the pane is drawn alone over the body with the mode on, the folded tabs staying folded and never coming in front (D-53, D-60); ⌘E folds and stands the desk with the mode on (D-57), Escape in the desk only moves the keyboard, and the desk draws neither its `✕` nor its pin.
The sidebar and the rail stay as they are in focus mode, and the rail's desk button is ⌘E there: it folds the desk beside the pane and stands it again, the mode staying on (D-63, replacing D-46's keyboard-only desk button); it is off, like ⌘E, while the desk holds no tab the strip shows, and while folded its badge and hint count the left pane's Views, the pane head's `뷰 N개`. The desk's `✕` is the way to fold it with the pointer, and the rail's desk button or ⌘E stands it again.
It is drawn pressed while the desk stands, and while it is folded it is drawn unpressed, its hint and accessible description giving the number of the left pane's Views, none for a pane with nothing to show; choosing a View from the pane's `뷰 N개` stands a folded desk with that View in front.
Leaving focus mode folds every desk it drew and closes the lane, a tool opened meanwhile with it; each desk keeps its Views and the View focus mode put in front, so ⌘E or the rail's desk button stands it again as it was last seen (operator decision 2026-11-24, replacing D-51 and D-44).
The keyboard stays on the pane focus mode showed last, the one the operator was looking at, whichever pane held it when the mode came on, and a tab zoomed before the mode is unzoomed by one zoom on that pane, so the tab is drawn with every pane at once (operator decision 2026-12-01, replacing B26's return of the keyboard).
Moving to another agent while focus mode is on folds the desk left behind the same way; the lane stays open while the mode stays in the same Workspace, so a tool opened meanwhile stays beside the next desk, and a Workspace the mode leaves has its lane closed.
The left pane closing, its agent ending or the pane leaving the tab ends focus mode with no notice, and the tab's remaining panes come back (D-22, B28).
Web owner: `web/src/PairLayer.tsx` (the band and the left half), `web/src/PaneView.tsx` (the pressed ◧), `web/src/pairView.ts` (what ◧ offers, and when focus mode is drawn), `web/src/DeskPairControls.tsx` (the desk's ◧ and the folded tabs), `web/src/PaneGrid.tsx` (`PairPaneCanvas`, and the paired tab's canvas giving its panes up); core owner: `hide-core/src/runtime/pair_view.rs`.
Regression owners are `web/e2e/pair-view.spec.ts` and the focus mode tests of `hide-core/src/runtime/tests/desk_views.rs`.

## Narrow windows

Whether the two columns stand side by side depends on the Workspace body's width, not the window's, so hiding the sidebar with ⌘B can bring them side by side again: the viewing column narrows first and the tool column after, and when both cannot stand side by side they stack, the one the rail last brought forward drawn and the other behind it (PRD lane-two-columns B19).
The lane opens at any width: in a body narrower than the lane it takes the whole body, giving up the viewing column's width down to its minimum first and the tool column's after, and a body narrower than one column's minimum is still the lane's whole width, never the sidebar's.
When the View areas cannot all have their minimum, only the active area shows, with an area switcher to the others.
Widening the window brings back what the Workspace stores, the lane's columns, widths and the area sizes, because none of these narrow arrangements is stored, and another Workspace's lane never changes while one is narrow.

## The pane floor

A terminal pane is never drawn, sized or split under the pane floor, 18 columns, the narrowest pane in which every agent Hide reads the input box of reads both empty and holding text ([delivery.md](../delivery.md#reading-the-composer)); a pane narrower than that holds a letter that cannot see whether the operator is typing.
The number is the core's (`hide_agent_adapter::composer::PANE_FLOOR_COLUMNS`), and so is every judgment by it (`hide-core/src/runtime/pane_floor.rs`): the web shell only draws what the snapshot's `pane_floor` says.

- A pane holds the columns the web shell's fit gives it: its share of the tab's width, less the inset its terminal stands from either side (`--spacing-sm`), in whole cells of its own text scale.
  The window reports what the core cannot know with each grid (`terminal_resize`'s `floor`: the tab's canvas width, the inset, the pane's cell and the tab's cell at no scale, with the pane's text scale, Terminal text size and Terminal font they were measured at), from the screen whose grid the pane runs at (`hided/src/pane_sizes.rs`); the shares come from the core's own layout, a device's tab from the rectangles its device reports.
  A report measured at another text scale or terminal font than the core has now judges nothing, so a split asked right after the text was made larger waits for the window to measure it again, even when a report of the old size arrives after the change.
- A split right that would leave any pane of the tab under the floor is refused: the terminal menu keeps Split right and the pane menu Fork agent to the side listed, disabled, with `나누면 너무 좁아져 에이전트 입력칸을 읽을 수 없어요` (`Too narrow to split: an agent's input box would not fit beside it`) under it, and the core refuses the event itself, so the Split right chord, a fork to the side and every other path that names the pane are refused with the same sentence (`pane.too_narrow`).
  A split is judged when it is asked, on the tab as the operations already in its line will leave it, and again when its turn comes, on the tab as the engine confirmed it, so a second split asked while the first is in flight is judged on the tab the first left; a device pane's split is judged once at the request, since its device's tab takes one change at a time.
  A zoomed tab is judged with its zoom undone, as the engine splits it.
- A window draws a tab while it is among the tabs on screen (`ui_attached`, the front checkout's tab) and the window has sent a grid for one of its panes since it attached.
  The front checkout's tab is not always drawn: a project opened from the command line becomes the front checkout while the window still shows Home, and the core does not see which screen the window shows; until the window sends that tab a grid, the tab is judged like one no window draws.
- A tab a window draws but has not measured at the terminal font it has now (drawn where it cannot be measured, as a pair view draws it, or measured before the font changed), or whose pane with a text scale of its own has reported no cell at that scale, refuses a split right with `칸이 아직 그려지지 않았어요. 잠시 뒤 다시 해 주세요` (`The panes are not drawn yet; try again in a moment`, `pane.unmeasured`); it lasts until the window fits the panes again.
- `hide pane open --beside` from such a pane opens nothing (`pane_too_narrow`, `pane_unmeasured`), and `hide agent spawn --beside` creates nothing (`beside_too_narrow`, `beside_unmeasured`), with the next action to run it again without `--beside`, which opens the agent in a new tab ([delivery.md](../delivery.md#agent-registration-and-spawning)).
- A divider dragged or a resize asked sideways stops where a pane would go under the floor rather than being refused; a pane the window already drew under the floor keeps the columns it has, and every other pane still keeps the floor.
- Split down and a resize up or down are the height's and are never judged: a pane under the floor still splits down.
- Agent Views keeps every pane of its front tabs at the floor beside a standing desk, by each tab's least width the core publishes (`pane_floor.min_width_px`, one pane's floor while the tab is zoomed), and the desk floats over the panes when it cannot ([The right lane](workspace.md#the-right-lane)).

Two cases are left ([INSTALL.md](../INSTALL.md#what-each-system-supports)): a window the operator narrows after the panes were made narrows them with it, under the floor if the window does, and a tab no window draws, a core with no window attached, a tab off screen and a tab the window has not drawn since it attached included, is judged by nothing, since nothing there is drawn under the floor until a window draws it; its next split after that is judged by the window's measure.

## Library masters

PRD right-lane B25 drew the lane, rail and pin parts of its approved v3 boards in `Component / Workspace columns`, and the lane states in `Screen / Workspace`; those boards are maintained outside the repository, so PRD lane-two-columns (D-12) draws its two-column states in the gallery's `RightLaneScene` instead: closed, over the agents, the Explorer beside the documents and alone, expanded, PRs, Memory, Changes and the narrow stacked lane, and the Project tool with its week empty, partly filled and filled (`project-empty`, `project-partial`, `project`; PRD project-panel-results B21).
Delivery reviews actual captures in both themes through the public [design workflow](../DESIGN_WORKFLOW.md).
The production gallery and View components provide the public visual reference; original boards are maintained separately.
Their sheets draw every state as refs: the View tab sheet draws preview, pinned, hover, active-in-the-active-area, active-in-another-area, dirty, unavailable, diff, a long title, and the floating drag copy; the placement sheet draws a reorder, a move into another area, a right and a down split, and an ineligible target; the tab menu sheet draws a preview's menu and a pinned view's menu with a disabled Split and its reason; the area states sheet draws each view's opening, waiting, and unavailable states.
The browser display's toolbar and its loading, load failed, and plain browser tab states are on `Component / Browser file diff toolbars`.
