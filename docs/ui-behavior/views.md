# Views: areas, tabs, opening and comments

- Code: `web/src/ViewAreas.tsx`, `web/src/stripClose.ts`, `web/src/SessionPaneCard.tsx`, `web/src/sessionCard.ts`, `hide-core/src/runtime/session_cards.rs`, `hide-core/src/workspace_views.rs`, `hide-core/src/view_layout.rs`, `web/src/ViewComments.tsx`, `web/src/viewFeedback.ts`, `web/src/editor/comments.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## View areas

The lane's documents, in its viewing column, hold one or more View areas, each with its own tab bar above its own view, split left/right or up/down as often as the limits allow.
A split divides one area in two along one axis, and either half can split again along either axis, so every arrangement of side-by-side and stacked areas is a tree of halves.
Each layout keeps its own active area for opening and layout actions.
The recorded keyboard owner is marked by depth across Agent and View areas, never by a user-accent selected-tab underline, a 2px accent border or an accent-tinted header.
Every area's tab bar sits on `--pane-canvas` with its selected tab in the foreground title and secondary fill, without an accent underline.
The keyboard Agent pane and keyboard View area stay unveiled on `--background`; the keyboard Agent pane's head has a foreground title and visible head controls, and while other panes share the screen (not alone, not zoomed, not in focus mode) its head steps up to `--card` with a soft `--primary` line along its top (`--size-tab-indicator` at `--opacity-secondary`, `marked` on `PaneHeadBar`), so the pane is found without reading brightness alone (operator 2026-12-19).
Every other Agent pane and View area wears one translucent veil (`--pane-veil`, `pointer-events: none`, under the resize grab; `FocusVeil` in `web/src/components/focus-veil.tsx`) while a pane or View area holds the keyboard, so its background reads one step lifted and its text dimmed, and an unfocused terminal draws a hollow box cursor (`cursorInactiveStyle: "outline"`), alike in single, split, zoomed, connected-device panes and View areas. In [Focus mode](areas.md#focus-mode), neither the paired pane nor its View areas wear a veil, whichever holds the keyboard (operator 2026-12-19).
On a native browser page in the desktop app, the OS-composited Chromium view sits over the View area's slot, so the DOM `--pane-veil` covers the View area's page toolbar and chrome above the slot while the live page itself stays unfiltered, uncaptured, and square at its bottom corners (see [page-behavior.md](../browser-displays/page-behavior.md#page-focus-and-recent-cycling)); the veiled toolbar and unveiled active pane mark where the keyboard is, and when the native page holds the keyboard its toolbar stays unveiled while terminal panes and other View areas wear `--pane-veil`.
The veil fades briefly over `--motion-pane-veil` as focus moves, and reduced motion turns the transition off.
A pane command pressed without pointing at a pane (zoom, split, close, text size, find, the plan chip, ⌘.) acts on the pane the keyboard is on, the unveiled one with a foreground header title, even before the core's answer to the click that put it there arrives; with the keyboard on no pane of the tab on screen it acts on the core's focused pane (`keyboardPane` in `web/src/actions.ts`).
Panes within a tab, split Agent areas, and split View areas within a layout are drawn as `--radius-lg` cards over `--pane-canvas`, separated by `--size-pane-gap` (6px) gaps from each other and from the outer edges of their column, with no 1px `--border` hairlines between adjacent panes; connected-device panes and their retained layout while disconnected use the same card gap and corner radius, and the lane divider separates the viewing column from Agent Views.
The resize grab and guide stay centred in the gap between adjacent panes or View areas, above the focus veil.
Single and zoomed panes draw as one card inside the outer `--size-pane-gap` inset; unzoom restores the split cards.
All four brightness levels (`--pane-canvas`, `--background`, `--sidebar`, `--card`) and `--pane-veil` come from `design/tokens.json` across Neutral and Hide, light and dark.
Menus, search, tools and an inactive app show no canvas input emphasis (no pane or View area wears the veil, so terminal text stays at full contrast beside another app or while a menu is open); returning input to a pane or View area restores the veil on the other surfaces without changing selection or geometry.
A View's address and path controls retain that View as the target of Close and New tab while suppressing its canvas emphasis.
The content stays readable and unfiltered; focus moves only the translucent veil on inactive areas, with no content blur, capture loop or geometry change.
The same rule applies at every lane width, in the narrow single-area presentation and in both themes.
A View area's tabs use the same continuous shrinking strip as Agent tabs, with the same preferred, title-minimum and icon-identity widths.
The selected view reads its whole name, a lone tab too, wider than the preferred width when the name needs it but never past `--size-tab-selected-max` (240px, the preferred width plus a third), a longer name cut with an ellipsis there and a short one taking only its name, and the other views share what is left: they first give up their close controls, then their titles, each naming itself whole in its tooltip; the selected view gives up width only when the others are down to their marks (PRD lane-desk-pair-view D-30).
At marks density a file keeps its existing file-type mark, a diff its comparison mark and a page its globe; the full identity remains in the tooltip and accessible name.
A saving spinner or unsaved-draft dot stays visible over a file's mark at that density, and the tooltip names saving, unsaved and tab-only draft state.
Only when even the minimum marks and selected close control outrun the area's width does its own strip scroll, with the selected view kept in sight on selection and resize.
Clicking a tab or a view, or moving focus to another area with a focus-area command, makes that area active.
The divider between two areas turns accent-colored on hover and keyboard focus, drags with a guide line, and lands once on release, so a drag never resizes a document or a terminal on every pointer move.
A focused divider moves with the arrow keys along its axis, one step and one change per press.
No area gets narrower or shorter than its minimum, a divider stops where either neighbour would, and each side of a split keeps between 15 and 85 percent of it.
An area whose last view leaves disappears, and its neighbour takes the space.
When the last view closes, the viewing column closes; the lane stays while it has a tool column and closes otherwise (PRD lane-two-columns B12; see The right lane).

## Views per Agent tab

Each Agent tab has its own desk: the Views it holds as tabs of its View areas, its split, each area's front and its active area (PRD lane-desk-pair-view D-06).
The lane's viewing column draws the desk of the tab on screen; another tab shows its own desk, the viewing column closed while that desk is empty, and coming back shows the first desk as it was (B9).
Moving the keyboard between the panes of one tab changes nothing on its desk: its tabs, the one in front, and whether it shows (B8).
A View is on one desk at most: opened again on another tab's desk, it moves there and leaves the first (D-20, B10).
A View on no desk is held for the panes that opened it: their Views lists (`뷰 N개`) show it, a page there still loads and takes `hide browser` commands, and the operator puts it on the desk in front from that list, or focus mode puts it on the desk beside its pane ([Focus mode](areas.md#focus-mode)) (D-19, D-37, B3, B32).
Each View remembers the sessions that opened it and whether the operator did (PRD session-files D-10, D-26); a session is its terminal or its native session, so a session found again in another pane keeps its Views (D-27).
The operator's Views are those opened from the Explorer, ⌘K, the file tree, a new tab's address field or an address typed into a page, and by a caller Hide could not bind to a pane (D-29).

From the pane the operator watches, the selected pane of the Workspace on screen, an agent's file, diff or browser open or select lands on its tab's desk; in front when the lane is open, the keyboard staying in the terminal; behind and marked To look at when the lane is closed, which stays closed (B2), and when no screen is attached to see it, a Hide Bot desk's too ([A machine with no window of its own](../browser-displays/other-computer.md#a-page-in-another-computers-screen)).
From any other agent's pane, of the same tab or another, or from a Workspace not on screen, nothing on the screen moves: the View goes on no desk, in that pane's Views list, marked To look at (B1; conductor decision 5).
A plain shell's pane, which has no agent to list its View, and a shell bound only to the checkout, which no pane vouches for, open behind on the desk in front and never bring it forward (conductor decision 2026-11-19).
The desktop window's browser gateway, creating a page for a CDP client, brings its page to the front of the desk in front, where it loads.
A GUI action, such as a click on a terminal link, acts for the operator as before.
A file read remains bound to the original tab and native session: a closed, moved or replaced caller is refused rather than falling back to the operator's tab, and a read that completes after the operator left the caller's tab lands on no desk.

A desk holds at most 32 Views in its six View areas and depth three (D-23).
An open that would add a 33rd takes off the View looked at longest ago, never the one in front of any area, nor a document with unsaved work (D-34, B12); an agent's View goes to its pane's list, and the operator's closes, the way closing its last View closes a file (Reopen Closed brings it back).
Only when nothing can come off is the open refused, with the View notice, and existing content stays as it was.
Closing a desk tab with its `✕` closes the View, an agent's as the operator's: it leaves its pane's Views list too, so focus mode never brings it back (operator decision 2026-12-05, replacing D-07 and B11's move into the list); closing the last one closes the viewing column.
An agent's `hide view close` closes its View wherever it is, and leaves the viewing column as it was (PRD right-lane B12).

A session's Views close when Hide closes its pane, its tab or its subtree, or archives it (`세션 보관`), and only then; a View another session also opened, and the operator's, stay (D-14, D-27).
Before such a close, a View of a document with unsaved work that only that session's Views show asks once for the whole close: `Save and close` saves each and then closes, `Close without saving` drops the text, and `Cancel` closes nothing; a document whose text this page does not hold stays open as the operator's View on the desk in front, as does one a close that did not ask finds unsaved.
A pane that closes outside Hide, such as a shell's `exit`, closes no Views.
An Agent tab the engine no longer lists takes its desk: its agents' Views go to their panes' lists, and the operator's go to the desk in front, or wait for the first tab shown when none is left, so no page, card or document leaves with the tab (conductor decision 2026-11-19).
An unanswered connected-device session or unresolved catalog preserves saved state, and a tab's pending opens leave with it.

Closing the lane preserves every desk, its documents, unsaved text and save state.
Closing the selected input View chooses its area's most recently visited surviving View, then the right neighbour and then the left when none was visited, and the keyboard follows the confirmed result.
Closing a background View, including the selected View of another area, leaves input where it was.
A View context menu borrows the current input without selecting its target, and its automatic focus return does not cancel a pending close follow.
An emptied area collapses and input follows its surviving neighbour.
The last View returns input to the existing tree if it is on, else closes the lane and returns to the existing Agent pane; with no pane there is no invented input target.
A last document reference waits for save protection; failure or conflict leaves it open, and a newer input destination wins over a delayed close completion.

Matching checkout and path documents use one shared buffer, and the same address opened from two tabs is one page.
Dirty-document close guards count every reference.
A page an agent opens loads even where no desk on screen shows it, on no desk or on the desk of a tab or Workspace not in front, and coming onto a desk it is the same page, scroll and typing kept (B32); `--wait` proves only a real load.

Every desk and the Views on no desk are saved with the Workspace and survive restart (B27).
A first start after the update moves an older file once (D-18, B34, B35): the checkout's open documents go to the desk of the Agent tab last seen, each pane's 보기 slot cards to the desk of that pane's tab in the order they stacked, a pinned lane opens over the agents, and documents, comments and unsaved drafts stay; the file is then saved only in the new form.
Local and connected-device callers follow the same rules; the phone keeps its existing flow.
Web owner: the shell draws the snapshot projection of the desk on screen and asks the unsaved question in `web/src/Overlays.tsx` (`ConfirmViewsClose`) from the projection's `session_drafts`.
Core owner: `hide-core/src/runtime/{view_sessions,view_callers,view_areas,workspace_control,workspace_view}.rs` and `hide-core/src/workspace_views.rs`.
Regression owners are `runtime/tests/desk_views.rs`, `runtime/tests/unseen_views.rs`, `runtime/view_sessions.rs`, `web/e2e/right-lane.spec.ts` and `desktop/e2e/browser.spec.ts`.

## A session as a View

A session pressed inside another session or its mission opens as a tab of that session's desk, and the session it was pressed in stays where it is (operator decision 2026-12-15, replacing the 2026-12-11 rule that a child's line goes to the child's pane).
The places are a child's line, under its mission or 작업, in the list beside the desk; a row of a pane head's children chip and a step's agent in its plan chip; a session named in a pane's conversation; and every `터미널` of a mission's map or a plan's steps open as a card on the desk.
The sidebar, ⌘K, the mission screen and a pane band's Open still go to the session's own tab.
The tab wears the session's state and its agent's mark before its name, and its body is the session's pane as its own tab draws it (`PaneView`, through `web/src/SessionPaneCard.tsx`): the same head, turn row, terminal and conversation (⌘J), sleep and reconnect, with ↗ (`원래 화면에서 보기`), which goes to its own tab, in place of ✕, the grip, ◧ and the zoom, which arrange that tab.
A session has one terminal, so it is moved here while the tab is in front and fits this width, and takes its own tab's size back there.
Opening it gives its terminal the keyboard, and typing there chooses no pane: the pane it was opened beside keeps its place, its sidebar row and the list beside the desk, and ⌘J, ⌘F and the text size act on the session in the tab while ⌘W closes the tab alone, the session running on.
Escape there is the session's, never the lane's.
What is pressed inside it, a session, a mission, a pull request or its record, opens on the same desk.
A session already drawn in an Agent tab on screen is gone to instead of opened; one whose tab comes on screen after it was opened says so in the desk's tab, with a button that goes there.
In focus mode the other panes of the tab are out of sight, so one of them opens as a tab too.
The tab belongs to the pane it was opened beside (`owner_pane`), so focus mode keeps that pane at the left with the tab on its strip; that pane's `뷰 N` does not count it.
The tab follows its session (`hide-core/src/runtime/session_cards.rs`): woken in another pane it shows that one, asleep with no pane it offers `에이전트 깨우기`, on a machine that is away it waits, and once its pane is gone the tab becomes its record.
A connected device's session opens the same way.
The tab is not kept across a restart of Hide, and it goes with its desk when that Agent tab closes rather than moving to the desk in front; the session itself runs on, one press away.

## Opening, preview, and Open to the side

A single click on an Explorer file or a History row opens it in the active area's preview view (italic title), and the next single click replaces that preview in place, so browsing leaves one tab per area rather than a trail.
Each area has at most one preview, and a click never touches another area or a pinned view.
A double-click on the row or the tab, Keep open, or the first edit pins the preview where it is, including a double-click that lands while the file's first read is still running; because the first edit pins, a document that is dirty, saving, or whose save failed is never a preview in any area that shows it.
Opening a file that is already shown moves to its view instead of adding a tab, choosing the one used last when several views show it.
The keyboard goes with every open from the Explorer (a click, a double-click or Enter), a History row, ⌘P, Open to the side or a terminal link into the view that shows it once the core places it, so ⌘W, ⌘S and typing act on that file rather than on the pane that printed the link; a page the operator opens (a terminal link's URL or HTML file, the Explorer's Open in Browser, Open server, or a row's, a card's or ⌘K's link) takes it the same way once the core names the display it opened, so ⌘W closes that page, while a View area's New tab gives it to its address field and a page's own new tab leaves it with that page; a card the operator opens (a pull request, a session's record or plan, a mission, or a card the Project tool opens, from a row, a chip, a mark, 내 차례, ⌘K, the Overview's `레인에서 보기` or another card) takes it once the snapshot that includes the open shows the card in front of the drawn desk, on whichever Agent tab or checkout the core brought forward for the card's owner, after the owner's pane the core focused with it, and a card that frame does not show in front of the drawn desk (a connected device's tab) leaves the keyboard where it was, so the close chord (⌘W, Ctrl+Shift+W on Windows and Linux) closes the card rather than asking to close the agent the core focused with it, and Escape answers as in any desk View, the same in pair view, while a pane head's title keeps the keys in its terminal and a Hide AI branch's card leaves them where they were (`sendCardOpen` in `web/src/actions.ts`); a folder a link reveals opens nothing to type in, so the keyboard stays in the pane; the tree's arrow keys only move its selection, so the keyboard stays in the tree until something opens.
Opening a file while the lane is closed or on another tool opens it on Files first.
Diffs are placed by the same rules.

Open to the side (from the Explorer's file menu, a History row's menu, or ⌘↵ on a ⌘P result) is the only way to show one file twice.
It puts a pinned second view in the area beside the active one, trying right, then left, then below, then above, or in a new area on the right when there is only one area; when that area already shows the file, its view is focused instead, and with no view open at all it opens in the empty area.
From the only area, Open to the side is a split, so it is offered only where Split right would be, and otherwise stays listed, disabled, with its reason.

While Desk is the screen, ⌘P and ⌘K are the same palettes with their picks opening where Desk shows things (PRD desk-2-ui D-23, D-24; `web/src/deskPalette.ts`):
with a session at the room's left ⌘P lists that session's checkout, and with none it lists every project's files at once (hided's `file_index_all`, at most 80), each result led by a muted `project ›`, the project Desk's conversation named last first and then `Other projects`.
↵ opens the file as the italic preview tab in front of Desk's own desk, as the app's ⌘P does, and ⌘↵ (Ctrl+Enter off macOS) opens it to the side, splitting the front area to its right on Desk's desk and on no Workspace's (PRD desk-own-desk B38, B39); the desk stands at the room's left in a session's place, beside the thread or 개요, and ⌘P never opens or closes the Explorer column.
Its footer says when the list was cut at 80 matches and how many projects could not be listed.
Desk uses the [shared ⌘K palette](navigation.md#what-a-query-finds).
↵ on a session opens it at the room's left and ⌘↵ (Ctrl+Enter off macOS) goes to its tab.
A pull request or a mission opens as a card tab in front of Desk's desk and opens no session.
Both views show one document: an edit in either appears in the other at once, and each keeps its own scroll position, cursor, and selection.
Closing one of them leaves the document, its text, and its unsaved state in the other; closing the last one goes through the same save and conflict protection every document close has.
Dragging a tab moves its view and never copies it.

## Dragging a view

A dragged View tab lifts a floating copy that follows the pointer, while the tab keeps its place and nothing on screen resizes.
Over a tab bar, an insertion line marks where the tab will land: in its own bar the drop reorders, and in another area's bar it moves the view there with no split and no copy; when that area already shows the same document, the moved view lands at the line and that area's view of the document gives way, so no area holds one document twice.
Over the left, right, top, or bottom edge of an area's content, the half of that area the drop would create is highlighted with a short label such as `Split right`, and the drop creates that area and moves the view into it.
Only one destination is highlighted at a time, and moving to another edge or bar replaces it.
Where the view cannot go - it is the only view of the area whose edge it is over, the area cannot be halved at its minimum size, the Workspace is at its area or depth limit, or the target is not a View area - no overlay appears and the pointer shows the forbidden cursor.
Escape, a release outside a valid target or outside the window, and a target that disappeared or became ineligible before the release all keep the original order and layout; only a valid drop changes the layout, once.
Nothing is resized, reattached, or saved while a drag is in progress, and the drag itself is never stored.
A drag never moves a view to another Workspace, never turns an Agent tab into a view, and never splits a terminal.

## The View tab menu

A right-click on a View tab, or the menu key while the tab has focus, opens its menu with these items in order: New tab, Keep open, Split, Move, Copy path, Select in File Tree, the OS file manager's reveal, Close view, Close all views.
Split and Move open submenus ordered Right, Left, Up, Down; Move appears only when at least one neighbouring area exists.
Keep open appears only on a preview view.
Select in File Tree shows the Explorer with the file's row unfolded and selected and opens nothing; the reveal follows [the reveal rule](files.md#explorer-file-management), and a page has neither.
Both are disabled with the reason while the file is unavailable or cannot be read yet.
A Move item appears only toward an area that exists in that direction, and moves the view into it without a split.
A Split direction the Workspace cannot make stays listed, disabled, with its reason under it; when every direction has the same refusal, the Split trigger shows that reason once and stays disabled.
The labels say where the view goes, never "Move to Group".
Close view closes the view and never the file on disk; the menu has no file deletion and never closes a pane or a tab.
Close all views closes every tab the pressed strip draws, whatever each shows, as its own close would, in one event (`close_many`, `close_view_displays` in `hide-core/src/runtime/view_areas.rs`; with-hide/hide#3988): an agent's leaves its pane's list too, and the views of another area, and those focus mode folded out of the strip, stay.
A document with unsaved changes, one typed into a moment ago included, stays open as it is, neither saved nor asked about, as does a run's summary card; closed on its own, such a document follows [a document's close](files.md#file-document-toolbar-and-markdown): its close carries the save, and a save that fails or meets a conflict leaves it open.
When nothing in the strip can close, the item is disabled with the reason (`web/src/stripClose.ts`, which the press reads too).
Opening the menu moves no focus and changes nothing, and Escape closes it.
Next and previous View area focus and View area grow and shrink are chordless registry commands like the Agent area ones, and ⌘↵ on a ⌘P result opens that file to the side, so splits, moves, closes and resizes can all be done from the keyboard once the operator binds the area commands.

## View states

A view whose file is being read shows `Opening…`.
A restored view whose device or root is not ready says what it waits for (such as `Waiting for <device> to connect`) and reads its file by itself once that is ready.
A view whose file cannot be read shows why, with Close view and Retry, and its tab title reads as struck through; either action acts on that view alone and leaves the active area where it was.
Each state belongs to its view alone, so one missing file never blanks another view or area.
A file a view shows that changes on disk, written by an agent, an editor or a command, shows its new contents in every view of the Workspace in front within a moment, on this machine and on a connected device, the way a page reloads when an agent opens it again.
An image, a PDF or a video keeps its last picture until the new one arrives, so it does not blink.
A text or Markdown document follows the file only while it holds nothing of the operator's: a draft, a save under way or a conflict keeps what the operator has, and the next save meets the change as a conflict with Reload and Keep editing; a draft typed while the new contents are read is kept too.
A file removed while it shows keeps the last contents in its view and puts nothing on the screen.
At most 32 shown files are watched at once, the first in the order the areas lie; a file past them shows the contents read when it opened, as before.
After a restart the app reopens the last Workspace as it was left: its areas and their sizes, each area's tabs in order with its preview, pinned views, and active view, the active area, the lane's tool, tree and its widths, and each Agent tab's desk, the desk standing beside the agents; unsaved text returns from the browser's drafts, and the engine's current tabs and panes are used as they are.
A first run, or a last Workspace that no longer exists, starts on the Overview.
The engine connecting before the initial path catalog and saved View arrive does not mean the last Workspace is gone; the existing starting screen waits for that saved choice to settle.
The unanswered-connection fallback does not settle a connected session's pending saved Workspace; a settled connection failure still opens the Overview.
A layout file that cannot be read is kept aside and the app starts on the Overview, where the operator picks a Workspace and continues with a new layout.
A Workspace stored by an earlier build, with the one-tool lane, with the File Views and Tools columns, or with the side panel or layout before them, restarts once with its lane closed at the default widths and its views, tabs and areas as they were (PRD lane-two-columns B23, D-10).

## Browser displays

A View area's new tab offers only what can become a display, never a tool or a pane.
The View strip’s +, its New tab menu item, and the new tab chord while the area holds the keyboard open a distinct browser display in that area with no address and the address field focused.
Its body shows Open with File (⌘P), opening the file palette, and Diff only while the checkout has changes, opening a palette of changed files.
Picking either replaces that empty tab in place; entering a URL navigates the same tab, and closing an untouched tab creates no recovery entry.
The new-tab page offers no tools or panes; ⌘P remains the file palette everywhere.

A web page is a view like a file: it opens in the active area, has a tab, splits, moves, and closes like one, and comes back after a restart at the address it last showed.
A page with an address carries a globe mark and the page's title, else its host, else a local file's name; its tooltip and accessible name carry `Page`, the title, and the full address.
It opens from `hide browser open` in a connected pane or a shell inside a registered checkout, from clicking or pressing Enter on an HTML file in the Explorer or its Open in Browser menu item, from a page that opens a tab (beside that page, which stays in view: in the area next to it, else in a new area to its right), and from the address field.
A sign-in popup a page opens is a small window of its own above hide, so the sign-in can report back to the page and close; ⌘W closes it.
A link that would open another app (Slack, Zoom) asks first with the app's name, and opens in that app only on Open.
On a connected SSH device, the native page uses that device's localhost or consented checkout resources; a route failure appears in the page's existing failure state.
Opening an address the Workspace already shows moves to that view and loads it again instead of adding a second one.
The view's own toolbar holds Back, Forward, Reload (Stop while the page loads), the address, which shows a web address without its scheme until it is focused, the device size button, Comment and Open in default browser; focusing the address selects the whole address, Return loads what was typed, and Escape puts the page's address back.
Open in default browser (issue 2293) opens the address the page shows now in the operating system's default browser, the way out for a sign-in that cannot finish in Hide (SSO, a passkey), and leaves the page as it was; it shows only for a web address, never on a local file's page, and not on a connected device's `localhost` page, which the default browser would read as this machine's.
A page zoomed off 100% shows its zoom as a small badge at the address field's right end, and nothing at 100% (PRD browser-width-zoom B6-B9); the badge opens − · zoom · + · `Reset` (`100%로`), which stays open while the operator steps through Chrome's steps from 25% to 500%, disables − at 25% and + at 500%, leaves the keyboard in the shell, and goes with the badge once the page is back at 100%, as it does on ⌘0.
Pages of one host share their zoom, so every other page of that host shows the same badge, in any area or Workspace.
The device size button lays the page out at a phone's (390), a tablet's (768) or a desktop's (1280) width instead of its area's (B10-B15): Fit, the default, is its icon alone, and a chosen size shows its width, with the scale the page is drawn at when the area is narrower (`1280 · 39%`).
A narrower size draws the page at its own width centered at the top of the area, the sides left empty; a wider one fits the area's width, scaled down; the page's own viewport is the chosen width at any zoom, a phone or tablet size lays out as one does (its meta viewport applies), and the browser identity stays the same.
While a size is chosen the zoom badge is hidden and ⌘= ⌘- ⌘0 on the page zoom nothing, neither the page nor a terminal's text; Fit brings the page's zoom and its badge back.
The size is the display's own: it stays through a tab change, a move to another area and the page's own navigation, and a reload of the window or a restart returns it to Fit.
A sign-in popup, an image or a PDF, and a page in a plain browser tab have no zoom badge or device size button.
A page that cannot load says so in its place with the address and the reason, and Reload tries again; nothing else on screen changes.
While the palette, a menu or a dialog covers a page, the page is shown as a still picture of itself from its first frame, so the overlay draws over it and the page is never seen on top; a page with no picture yet is blank for a moment until one arrives, and an older picture turns to the page as it is now within a few frames; the page comes back live when the overlay closes.
A tooltip never turns a page into a picture; a tooltip, such as a tab's or a page toolbar button's, opens on the side of its trigger where the whole of it shows clear of every page, and keeps its usual side when no side is clear.
While the shell drags something (a tab, a divider, a lane divider, a column edge, a tree item), every page is shown as its still, so the guide or preview draws over it and a drop lands in the shell rather than the page; the pages come back live at release, and a drag inside a page is the page's own.
In a plain browser tab the view keeps its address on the toolbar row, level with a document header beside it, and below it reads `Pages open in the Hide desktop app.`; a web address offers Open in browser, and nothing else is drawn in its place.
[BROWSER_DISPLAYS.md](../BROWSER_DISPLAYS.md) owns which addresses a page may hold, the `file:` boundary, and the page's lifetime.

## View openers and comments

Each area's selected View shows its actual opener's 14px provider mark at the right of the address or path toolbar, while tabs retain their type mark and title without repeated opener logos: a page, a file, a diff, an image or a PDF opened by `hide file open`, `hide diff open` or `hide browser open` from the agent's pane, or by the operator clicking a path or an address in that agent's terminal (PRD view-opener-feedback D-02, D-04, D-24).
A View the operator opened from the Explorer, ⌘K, the file tree or a new tab's address field, and one a caller Hide could not bind to a pane opened, wears no mark; so does one opened from a link in a pane no agent runs in, which no agent opened, though it is that pane's (PRD lane-desk-pair-view D-54).
The mark follows the agent that last opened the View; a link inside the page and an agent's `hide browser` command keep it, and an address the operator types takes it off.
Two sessions that open the same View both keep it in their strips, and the mark is the one that opened it last (PRD session-files D-26).
Its hint, above the toolbar mark, says the agent's name, `Opened this · <product>` and `Click to go to its pane`, and the mark's accessible name says the same; the tab's tooltip also identifies its opener, including on background tabs.
Opening, waiting and unavailable Views retain a path toolbar with the same opener, and a missing or unknown opener creates no invented identity.
Pressing it brings the agent's pane forward with the keyboard, leaving the View selected; an agent whose pane closed is found again by its session in another pane, and one found nowhere draws its mark dimmed with `(closed)` in the hint and goes nowhere.
A pane whose agent opened Views that are open, or from whose terminal's links the operator opened them, a shell's included (PRD lane-desk-pair-view D-54), shows `N views` after its PR mark, a list of each View on one line: its kind mark, name, where it is (a file's folder under the pane's checkout, a page's address), its unsent comment count and when it was last opened (dim, in the row's right-hand columns, each right-aligned in one column down the list before the 볼 것 mark, the time in the short form the sidebar's ages use: `now`, `3m`, `2h`, `61d`; the same stamp the order follows, the newest of two tabs for a row of two, and none for a View stored before opens were stamped), its full path or address shown on a rest over the row, counted once however many tabs show it, newest open first, an agent's open again of an older View bringing it back to the top; this list is what the agent keeps, whether or not a View is on a desk, and a row puts that View on the desk of the Agent tab in front, in front of it, opening the lane when it is closed, the chip's count unchanged (PRD lane-desk-pair-view B3, D-04).
Two tabs are the same View when they show the same file, the same diff, a page at the same address or the same outside file, which has no path and is told apart by its grant (`Shown` in `hide-core/src/view_layout.rs`, which Desk's outputs compare too); a page that names no address yet is the same as no other tab.
A View the operator has not looked at since the agent opened it ends its row with the `볼 것` mark, the operator's turn, whose hover says `아직 안 봄` (PRD unseen-agent-views B10); a row stands for every tab of its View, so it keeps the mark while any of them is unseen and its press then brings that unseen tab forward.
While any of them is unseen, the icon of `N views` carries a warning dot, so the list need not be opened to know one waits; it is a dot and not a second turn mark, because the agent's own mark already shows the turn mark.
The row is the one every list of Views draws (`ViewRow` with its values, `ViewLine`, in `web/src/components/desk/output-shelf.tsx`; letter-60070): this list, the `뷰 N` chip of the session at Desk's left ([desk.md](desk.md)), and the `볼 것` line of the tray over a conversation's box ([session-thread/thread.md](session-thread/thread.md#session-thread)); each screen hands it its own Views as those values (`openedLines` here), and a column no row of a list fills is not drawn.
That mark, in the pane header's first row, is a button of its own beside the record button (`LookButton` in `web/src/components/status-mark.tsx`): pressing it does what pressing the agent's row does, bringing the pane and its newest View to look at forward onto the desk of the pane's Agent tab, the operator's own press opening the lane, so no surface draws a 볼 것 mark that does nothing (D-40, B4); the desk stands beside the tab's panes, every one still in sight, and focus mode is entered only by ◧ (lane-desk-pair-view D-52).

Comments: a page's toolbar Comment button turns Comment mode on, with `Click an element or drag an area · Esc` over the page, an outline on the element under the pointer, and the page's clicks taken as comment targets until Comment or Esc turns it off.
The button shows on only once the page is held for Comment; until then the page still takes its own clicks, and a second press takes the turn-on back.
A local HTML page (a `file:` page inside a checkout) takes Comment exactly as a web page does: the outline, a click on an element, a drag over an area, the pins and the note.
Comment that cannot start, or that ends on its own, says why in the button's hint, in words the operator can act on (reopen the page, reconnect the window, answer the dialog in the page), and the button shows its warning colour until the next press; the operator's own turn-off says nothing.
A file or a diff takes a comment from the `+` on the line under the pointer or the cursor (beside the line number, or beside the text in Markdown Live, which numbers no lines; on the line's first row, however many rows the line wraps to or tall a Markdown Live heading makes it), a drag down the gutter or the line numbers for a range, or ⇧⌘. (Ctrl+Shift+. on Windows and Linux) on selected text; a range of removed diff rows is on the old side, any other on the new.
An image or a PDF takes one from an area dragged while its toolbar's Comment is on, which is disabled, with the reason in its hint, while the file cannot be read; a PDF comment names its page, and an area stays on the same content at any zoom.
A picked area, rows or element stays marked for as long as its note is open (an area keeps the outline a saved region comment has, on a page over its still), and Cancel or Esc takes the mark with the note.
A note opens under its last line (beside an area), with `⌘↩ to add`, Add and Cancel; Esc cancels, an empty note cannot be added, and a View with 50 comments shows `50 / 50` and why in the note's place.
On a page the note opens beside the picked element or area over the page's still, and a pin opens its comment there; a press beside either closes it, and the page takes the keyboard again.
A comment shows under its line, or as a numbered pin and outline while Comment is on, with its number in its recipient's letter, edit and delete; a line comment's card is as wide as the visible text and stays beside the gutters when the lines scroll sideways.
A deleted comment leaves `Comment deleted · Undo` on the View's line for a moment, and Undo brings it back at the same place and number; there is no confirmation.
A comment whose lines changed moves with them, or says `Changed` and quotes what it was when no line with its text is left; a changed image or PDF marks its area comments `Changed`.

A tab with unsent comments carries their count, orange while some came back undelivered, and one line under the View, never over the page, says `N comments · M views` with `Send N → <logo> <agent> ▾`; the line is not drawn while the View has none.
Send N sends every unsent comment for that agent, from every View, as one letter from the operator ([delivery.md](../delivery.md#the-operators-view-feedback)); ▾ offers `This view only`, the other agents in the checkout with their status marks (and logos only while the agent logo view mode shows them), and for a closed agent `Reopen and send`, which starts its session again in a new pane of the checkout and sends.
A View the operator opened opens its Send as `Send N comments to…`, a choice of agent.
After Send the comments leave the View and the line says `Sent N to <agent> · delivered when it rests` with Go to pane for a moment, or that it is delivered when its device is back; a Send that could not go keeps the comments and says why with Retry, which sends again to the same agent and the same Views that Send asked for (`This view only` stays one View), and a letter that expired brings its comments back marked `Not delivered` with Send again.

Web owners: `web/src/ViewComments.tsx`, `web/src/viewFeedback.ts`, `web/src/editor/comments.ts`, `web/src/editor/useLineComments.tsx`; core owner: `hide-core/src/runtime/view_feedback.rs`; test owners: `web/src/viewFeedback.test.ts`, `web/e2e/view-feedback.spec.ts`; original visual boards are maintained separately.
