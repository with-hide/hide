# The page, its keyboard, popups, size, overlays and states

- Code: `desktop/src/main/browserSync.ts`, `desktop/src/main/pageIdentity.ts`, `desktop/src/main/pageKeys.ts`, `web/src/browserViews.ts`, `web/src/browserDevice.ts`, `web/src/shellDrag.ts`, `web/src/tooltipSide.ts`, `web/src/loopbackHost.ts`, `desktop/src/main/externalLink.ts`
- Index: [BROWSER_DISPLAYS.md](../BROWSER_DISPLAYS.md)

## The page and its limits

This computer's web pages share one persistent session across Workspaces for logins, cookies, origin storage and zoom.
A connected device's web pages, including loopback and LAN pages, use its existing persistent session per device, and HTML file previews keep a separate session per Workspace; a paired machine's screen keeps one per machine and key for its own web pages and separate in-memory sessions for its files and each device's web pages ([A page in another computer's screen](other-computer.md#a-page-in-another-computers-screen)); none uses the shell's session.
This keeps localhost cookies of this Mac, each device, and remote HTML previews apart even when their host names are equal.
Pages run in a sandboxed renderer with context isolation, no Node and no preload, so nothing in a page reaches the `hideHost` bridge or the daemon's token.
A page, its popups and workers included, says Electron's own user agent without its `Electron/<version>` token, keeping `hide/<version>` and `Chrome/<version>` (`desktop/src/main/pageIdentity.ts`, the app's default user agent set in `index.ts`).
Google sends a browser whose user agent carries that token down its embedded-browser sign-in, which ends at its unsupported-browser page, and turns away one that claims to be plain Chrome at the email step, so a page neither names Electron nor pretends to be Chrome; it sends no client hints, as Electron sends none (electron/electron#34762).
Hide's own pages, the shell's window and another computer's screen, name Electron's whole user agent on their sessions.
Existing Workspace-specific web sessions are not copied into the shared session, so an upgrade may require one new login per site.
A page gets no permission but writing the clipboard, because a prompt it would raise has nowhere to show; a download follows Chromium's default and is logged as `browser.download`.
A page may navigate to `http`, `https`, `file` and `about:blank`; a local file page hands an `http` or `https` address to a display beside it instead ([Opening a page](ownership-and-opening.md#opening-a-page)).
A link to another app's scheme (`slack:`, `zoommtg:`) from a page on screen leaves only after the operator agrees, the way Chrome asks first: whether it arrives as a navigation, a server redirect, a frame or a new window, a sheet on the window names the app macOS would open it with, the asking origin and the link, and Open hands the link to that app.
Cancel is the default button, so a stray Return from a question the operator did not expect opens nothing, and after a Cancel the same page or popup asks nothing more until it navigates again.
A frame's link reaches Chromium's external protocol handler rather than a navigation event, so the session's `openExternal` permission request asks the same question, and Chromium's own opener never runs.
A `mailto:` link from a page on screen goes to the default mail app without asking.
Refused and logged with their scheme only: a scheme no app claims; a scheme Chromium answers itself (`data:`, `blob:`, `javascript:`, every `chrome` one and the like); a scheme macOS hands to a file share, a shell, a script or a remote session (`smb:`, `afp:`, `ftp:`, `ssh:`, `telnet:`, `vnc:`, `news:`, `applescript:`, `shortcuts:`, every `x-apple` one and the like), so one click on an unexpected question never mounts a share or runs anything (`appScheme` in `browserSync.ts`); a link from a hidden page or an HTML file preview; and a link that arrives while a question is open.
The link never reaches the log, since an app link often carries a sign-in code.

The shell tells the host, in one sync, every browser display of the Workspace in front, the rectangle its slot occupies now, and the core's retained Browser View inventory across all Workspaces and their checkout lists, each web page with its address and load stamp.
A display the inventory no longer names is closed, which ends its renderer process even when its Workspace is in the background, on a desk or on none.
A retained display absent from the current front placements, including a page behind the front, is hidden and keeps its page, so moving a page between areas, desks or Workspaces never reloads it.
A retained web page that no slot shows and has no page yet is loaded hidden when the core asks for a load (`BrowserViews.offScreen`; PRD lane-desk-pair-view B32, D-37).
The core gives each load a stamp later than every earlier one (`next_browser_load`), so the host keeps one number, the newest stamp of the core's inventory the shell has sent, and a page whose stamp is newer than it is one the core asked to load after the shell saw the inventory.
A shell's first sync goes before its snapshot, with an empty list, so the sync names its list the core's inventory only once it has the snapshot (`inventoried`); the first such sync sets the number and loads nothing, and a shell that loads again, or moves to another daemon, sets it again.
It lays out at the lane's width for a page, 900 points or the window's when narrower, at the window's height (`offScreenBounds`), so an agent's snapshot and clicks meet the layout the desk would give it, and when it comes onto a desk the same page takes the slot and its own size, with no load.
Chromium gives a page it has never shown a 0 x 0 viewport, where a click lands outside the page, so a page no slot has shown since its contents were made is laid out at those bounds by device emulation (`offScreenEmulation`, a desktop screen at scale 1), applied when each of its documents commits, since emulating a page with no document yet stalls the main process, at a device size too; its slot ends it, and a page hidden after a slot showed it keeps the size it had.
So a relaunch, a reload or a device's checkout that leaves the inventory and comes back with the stamps it had loads none of its pages at once, which load when shown or driven; a page already live that the core asks to load again loads again where it is, by the same step a slot's page takes (`BrowserViews.refresh`, which also makes the page again when its address needs another partition), and a page the cap or the idle check unloaded is not loaded again until the core asks or an agent drives it.
Each such load is logged as `browser.loaded_off_screen {id, live}`, with no address.
At most 12 pages live at once (`MAX_LIVE_VIEWS`), the pages no slot shows among them; past that, the page shown or loaded least recently among the hidden ones is unloaded, whatever holds it ([Unloading hidden pages](#unloading-hidden-pages)), and a page just loaded off screen counts as just shown.
A page that closes itself (`window.close()`, which Chromium allows a page that opened with one history entry) ends its own contents and leaves its view with none, so the host closes it as it closes any page and puts a fresh, unloaded page on the same slot (`BrowserViews.closedItself`).
The display stays, reported failed with `The page closed itself` and the toolbar's reload, which loads its address again; the host never loads it again on its own, since a page that closes itself as it loads would loop.
Each such close is logged as `browser.page_closed_itself {id, contents}`.
A page left in the host's list with no contents would fail every later sync before the pages after it were placed, leaving them blank.
The host checks every field of a sync before it places anything and drops a message that fails whole; only the shell the daemon serves may send one.
Native page reports carry the display's current load stamp, so a late report from a previous reload cannot mark the new request loaded.

### Unloading hidden pages

A page's renderer holds its memory for as long as it lives, so the desktop app closes a hidden page nobody needs and loads it again when it is wanted (PRD browser-tab-idle-unload).
A page is unloaded when it has been hidden and idle for 12 hours (`IDLE_UNLOAD_MS`), or when it is the least recently shown hidden page past the 12-page cap.
Hidden means not drawn in the Hide window: a page in the front Workspace's slot is seen even while the window is minimized or covered, and a page behind a still for an overlay is seen too.
Idle means nothing that would break if it closed: it plays no media, heard or not, has no download in progress, holds no CDP session (an agent's or Comment's), and has no popup open.
The 12 hours count from the last time the page was seen or held, so a page whose playback, download, session or popup ends gets 12 more hours from then; the cap ignores what holds a page.
One check runs each minute while the window is open (`IDLE_CHECK_MS`), reading at most the 12 live pages, and stops with the window; nothing else runs for it.

An unloaded page closes like an evicted one: its renderer ends, its tab and title stay in the View list looking as they did, and the host reports it `gone`, which the core reports as `unloaded` for that load.
Shown again, it loads its address in place behind the ordinary loading state; its session, so a sign-in, stays, while its scroll position and anything typed into it are gone, and a load that fails shows the ordinary failure with the toolbar's reload.
An agent's connection to an unloaded page (`/connect` naming its display) loads it again hidden, without moving the operator's View, area, tab or keyboard (`BrowserViews.cdpRevive`): the host keeps the address, load stamp and size of each unloaded web page and checkout file page whose display the core still retains, follows the address and stamp the front Workspace's sync gives it, and drops them with the display or once the page has loaded.
A second connection while that load runs waits for the same load, and a capability revoked during the wait is not granted (`503`).
A page loaded again this way counts as just seen, so the next check does not close it again.
When that load fails, the connection is refused with `Display page failed to load`, the View reports `failed`, and the next connection loads it again; so does a load that fails after the five-second wait.
A display in a background Workspace whose load the core moved while its page was unloaded keeps the stamp the host last saw, so loading it for an agent fails its route until the operator shows the display once.
A checkout's file page is loaded again only for a file capability, never for Comment, which drives a page on screen; an outside page leaves no record when it unloads, and loads again for the agent that opened it by the grant hided reads from the core's display and passes beside the file purpose, while its file is awake in this window; an asleep one wakes only when the operator shows it ([Outside pages](file-boundary.md#outside-pages)).
That load is stamped with its time, as the core stamps an open, so an outside page shown after it stands as the agent left it instead of loading a second time, and a later open loads the file again.
A web page opened before the app started, which no slot has shown since, is loaded the same way for an agent's connection, at the bounds an off-screen load uses; until then it stays `pending`.
Each unload is logged as `browser.unloaded {id, reason: idle | cap}` and each load for an agent as `browser.reloaded_for_agent {id}`; neither names the address.

## Keyboard ownership and cycling

Only a visible native page can report keyboard focus to the shell; the shell resolves its complete Workspace identity and current View area.
When the lane closes or its documents fold, the shell retires their keyboard owner with that drawing and returns it to the focused pane, even if a native focus report arrived after the preceding menu command and the terminal was already its active DOM element.
Input moved to another live column or a popup is left in place.
An app-menu command pressed in a page hands the keyboard to the shell first, because the surface it opens needs it; Zoom pane, which in a page expands the lane and back, and the four terminal direction commands, which leave a page alone, keep the keyboard in the page, and the shell keeps the page as the keyboard's owner (`pageKeepsKeyboard`).
The host also reports desktop window activation separately from page focus, so an embedded page taking input does not make the app appear inactive.
An inactive window retains its selection and logical keyboard destination while hiding canvas input emphasis.
The page's `before-input-event` matches the shell's effective Electron shortcut registry for focused-area, global panel and project cycle commands before the page or menu sees them.
One host slot holds the initiating page, actual release modifier and cycle identifier, including input received after the overlay hides that page.
The first native cycle chord gives keyboard response to the shell in the same focused window, even when the overlay leaves the initiating page visible.
Held repeats, release and Escape received by the shell follow the same host IPC route as the first chord, so a quick release cannot arrive before cycle initialization or also run through the DOM listener.
After hiding that held page, the host reasserts shell keyboard response, because hiding a WebContentsView removes its native keyboard response; any page hidden while it holds the keyboard in the focused window does the same, so a note, a dialog or a palette drawn over the page's still takes the keys.
The shell retains the initiating page's logical ownership until release commits or Escape restores its input destination.
When a first start is rejected or has zero or one eligible item, or a release commits nothing because the cycle came back to its origin, or the hold ends because its area shrank to one tab or the daemon went away, it restores the initiating visible page; a release that commits instead follows the chosen page.
The trusted bridge carries only cycle keydown/keyup and cancellation; the shell keeps the frozen scope and preview and owns the single commit.
The shell also reports the matching identifier when release arrived in its renderer, so a late completion cannot erase a newer hold.
Release or Escape received by another native page still ends the frozen initiating cycle.
Window blur, page renderer failure and destruction of the held page cancel the host slot, and a hidden or unfocused page cannot begin a cycle.
After a blur cancels a hold, the host owes the initiating page the keyboard and pays it once the window is back and that page is shown, as Escape does.
The window is back at its own `focus` event, not when it reads as key: on macOS that event is the window becoming main again, and Electron restores the focus it stored on `blur` (the shell, which the hold had given the keyboard) just before it, so a page paid while the window is key but not yet back loses the keyboard to that restore.
The shell's sync that uncovers the page can land after the window returns, so the debt waits for the page instead of expiring at the first focus event.
Another page taking the keyboard, a new hold, leaving the page's Workspace, or the page closing ends the debt.
A page's navigation never takes the keyboard: Chromium focuses a page's view as each new document commits, so a page that loads itself again (a dashboard's meta refresh) or that an agent navigates would take the keys the operator is typing into a terminal.
While a document navigation is in flight (from its start to `did-stop-loading`), a page's focus that arrives when the shell or another page holds the keyboard is a grab: the host gives the keyboard back to that holder on the next turn, and the shell is not told the page took it (`BrowserViews.undoGrab`).
The holder is read when the focus arrives, not when the navigation began, because the operator can move the keyboard to the terminal during the load and the commit's focus would otherwise take it back; a page that still holds the keyboard when its own commit focuses it keeps it.
A press in the page while it loads (`input-event`), or the host focusing the page on purpose, keeps the keyboard in the page; a window in the background is left alone, since macOS restores the focus it stored on blur when the window returns, and the navigation's claim ends when the page stops loading.
The host logs the window's blur, focus and visibility (macOS reports it hidden while nothing of it is drawn, and the shell then sends no sync), each page's focus, blur and shown state with its display id and whether it is the owed page, the shell's focus beside `browser.window_return`, and each keyboard a navigation took and gave back (`browser.navigation_focus_returned`), so a failed return shows whether the keyboard was never paid or was taken after it, and by what.
None of these carries an address or page content, and each fires at the rate the operator focuses, covers or switches a window or page, or at most once per document a page loads.
After the core confirms a selected display, the existing keyboard-follow request focuses its document or diff, or schedules one trusted native-page focus command after visible-slot sync.
A page the operator opens (a terminal link's URL or HTML file, Open in Browser, Open server, or a row's, a card's or ⌘K's link) follows the same way: its `browser_open` names itself (`request_id`, `follow:` and a fresh id), and the keyboard goes to the display the core's receipt in `status.browser_opens` names once it is the active area's view; a refused open (`browser.open_refused`) ends the wait.
A View area's New tab sends no name, since its address field takes the keyboard as it mounts, and neither does a page's own new tab, which leaves the keyboard with the page that asked.
The host focuses only a visible page in its already-focused candidate window; it never brings a window forward for this command.
Cycle menu items are immediate command clicks without accelerators, so one physical key cannot also dispatch a menu selection.
Keyboard ownership follows the depth rule outside [Focus mode](../ui-behavior/areas.md#focus-mode): because the native Chromium view is composited over its DOM slot, when another pane or View area holds the keyboard the View area wears `--pane-veil` across its DOM chrome (the page toolbar above the slot) while the live native page itself stays unfiltered, uncaptured, and square at its bottom corners (no page blur or recurring capture for focus styling); the veiled toolbar and unveiled active pane mark keyboard ownership, and when the native page holds the keyboard its toolbar stays unveiled while terminal panes and other View areas wear `--pane-veil`. In Focus mode, neither the paired pane nor its View areas wear a veil, whichever holds the keyboard.

## Page keys

While a page holds the keyboard, the keys every browser answers in its page do the same there: ⌘R reloads it, ⌘[ and ⌘] go back and forward, and ⌘L takes its address field with the address selected.
On Windows and Linux they are Chrome's keys there: Ctrl+R or F5, Alt+← and Alt+→, and Ctrl+L or Alt+D (`pressedPageKey` in `desktop/src/main/pageKeys.ts`).
The host answers them in the page's `before-input-event`, before the page or the app menu sees the key, by what the toolbar's button does (`BrowserViews.act`), so a failed or routed page's reload asks its core again as the button's does.
⌘L names the page in an `address` event to the shell that placed it, this window's or another computer's screen, whose address field takes it as a press would and then asks for the keyboard with the `address` command; the host moves the keyboard only from the page that still holds it, and a shell with no field for the page, or one older than the event, leaves the page the keyboard.
Only a first press counts, and only with exactly those modifiers, so a held key reloads once and ⇧⌘R stays the PR list's.
A chord the operator bound to a command stays that command's, and a key pressed while the shell holds the keyboard is the shell's, so a terminal keeps Ctrl+R and Ctrl+L on Windows and Linux.
An outside HTML file's page, which has no address field, keeps ⌘L; a popup has none of them, and in a plain browser tab Chrome answers its own keys.

## Popups

A sized popup a page on screen opens (`window.open` with window features: Chromium's `new-window` disposition with features, `isPopup` in `browserSync.ts`) is a real window above hide that keeps its opener, so a sign-in popup can post its result to the page and close itself; a display would have no opener, and the page would wait forever.
A shift-click on a link is `new-window` too but has no features, so it is a tab like `target=_blank`.
A local file page's sized popup to a web address is a display beside it instead, since its window would load the web page in the file partition.
The host builds the window from its own options, and of its geometry and chrome takes only the size the page asked for, held between 320 x 240 and the work area and centred over hide's window (`popupBounds`); no window feature makes it frameless, always on top, unclosable, modal or off screen.
Electron gives it the opener's web preferences with Node off and the sandbox and isolation forced, so a feature can at most change the popup's own page (turn its script off, say), never what it can reach.
It takes the keyboard only when the page that opened it held the keyboard; otherwise it is ordered in without activating the app, so a page cannot pull focus from what the operator is typing.
It shares its page's session and request rules, holds no bridge, follows the same navigation rules as its page, and its own popups belong to the same page.
Electron closes it with its opener, so it ends when its page's display closes, is evicted, or the window closes.
At most 4 are open at once (`MAX_POPUPS`); a hidden page asking for one, or any page asking for a fifth, is refused and logged.
A page of another computer's screen has its own popup rules ([A page in another computer's screen](other-computer.md#a-page-in-another-computers-screen)).
While a popup holds the keyboard, Close (⌘W) and Close pane close the popup and the text-size commands zoom it; no other app command reaches the shell behind it.

## Zoom

While a page holds the keyboard, the text-size commands zoom the page instead of sizing text, the way ⌘= / ⌘- / ⌘0 do in Chrome.
The desktop app routes them by command, not by key, so a rebound text-size chord zooms the page too: an app-menu command for Larger, Smaller or Reset text that arrives while a page holds the keyboard steps that page through Chrome's zoom levels (25% to 500%) or back to 100%, and the page keeps the keyboard (`BrowserViews.zoomFocused`).
Chrome's second zoom-in chord, ⌘+ (⌘⇧= on a US keyboard), reaches no menu item, so the host zooms the focused page on that key before the page or the menu sees it, unless the operator bound that chord to a command.
With the shell holding the keyboard the same commands size the focused terminal or document text as before, or zoom the image or PDF in front in the same steps ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#file-document-toolbar-and-markdown)).
Chromium keeps one zoom level per host within a page's session partition, so web pages of the same host in different Workspaces zoom together.
The shell's own zoom, which places every page on its slot, is a separate session and never moves with a page's zoom.

Each page reports its zoom factor with its state (`BrowserPageState.zoom`): after every committed navigation, which takes the new host's zoom, and after every zoom the host makes.
No Chromium event says that a zoom moved another page of the same host, so after any zoom, a text-size command, ⌘+, the toolbar's popover or a popup's, the host reads the zoom of every page of that session partition again and reports those whose zoom moved (`BrowserViews.zoomMoved`); that is at most `MAX_LIVE_VIEWS` reads, only on a zoom.
The shell draws the zoom as a badge inside the address field's right end while it is not 100%, and its popover sends `zoom_in`, `zoom_out` and `zoom_reset` (`BrowserCommand`), which step that page the way the text-size commands do without moving the keyboard ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#browser-displays)).
The popover is a shell layer over the page, so the page stands behind its still while it is open; each zoom it reports asks the host for a fresh capture, which the host takes of a page it hides for an overlay of the front Workspace, so every step shows (`zoomMoved` in `web/src/browserViews.ts`).
A popup has no badge; the text-size commands still zoom it.

## Device size

A display can lay its page out at a device's width instead of its slot's: Fit, mobile 390, tablet 768 or desktop 1280 CSS pixels (PRD browser-width-zoom D-10..D-12, `web/src/browserDevice.ts`).
The choice is the display's own and page-local, kept by host key in `ui.ts` (`browserDevices`) for as long as the core keeps the display; it is never sent to the core or saved, so a reload of the shell or a restart returns every page to Fit.
The shell draws a frame for the page in its area, at the device's width centered at the top when that is narrower than the area, and at the area's width when it is wider; the frame is the slot it registers, so the placement, the still and the page share one rectangle.
The placement carries `device: { width, mobile }` beside that rectangle (`BrowserPlacement.device`), and the host lays the page out with `webContents.enableDeviceEmulation` (`deviceEmulation` in `browserSync.ts`): a viewport of the device's width at the scale that fits it into the rectangle, as tall as the rectangle at that scale, with a mobile screen for mobile and tablet so the page's meta viewport applies, and a desktop screen for desktop; the user agent is not changed.
Chromium lays a desktop screen out at the page's zoom and a mobile one at the device's own width, so the desktop viewport is the device's width times the zoom, and `window.innerWidth` is the device's width at any zoom.
A new document starts without the emulation, so the host applies it again after every committed navigation, and again whenever the page's bounds or zoom change; Fit turns it off.
While a page has a device size, its zoom does not move: the text-size commands and ⌘+ on it are taken and do nothing, neither the page nor the shell's text, and the shell hides its zoom badge.
An agent that drives the page's viewport through CDP `Emulation` overrides it until the display's size, bounds or document next change.
Pages of a connected device and of a node's window are placed by the same sync, so a device size applies to them the same way.

The idle still is taken and drawn at the page's frame, so a page at a device size freezes and comes back at the same centered or scaled rectangle.

A trackpad pinch magnifies the page up to 3x without reflowing it, as in Chrome.
Electron turns pinch off by default, and the limit lives in the page's renderer, so the host sets it again on every committed navigation, including one that moves the page to a new renderer.

## Overlays

A native view is drawn above the page's HTML, so the shell cannot draw over it.
When the palette, a menu, a dialog, a popover, or a focused-area, Global Recent Panels or Recent Projects list meets a page's rectangle, the shell hides the page in the same sync that first sees the overlay, so no frame shows the page over it, and draws the page's idle still in its place (below); with no still of the page's address and slot size yet, the place stays blank until one arrives.
In that same flush, ahead of the sync that hides the page, the shell asks the host for a fresh capture; the host answers only for a page it still shows (`browser.capture_refused` otherwise), and IPC from one renderer is handled in order, so the capture is taken of the page as it is now and replaces the still and the cached one when it arrives.
A capture that fails or comes back empty leaves the place blank or the older still, draws no message, and is logged (`browser.capture_failed`, `browser.capture_empty`).
The page comes back live when the overlay is gone, and its still goes a frame later, so nothing flashes between the two.
A shell drag (a tab, a divider, a lane divider, a column edge such as the sidebar's or a list column's, a tree item) marks the document root with `data-view-drag` or `data-agent-drag` while it runs (`web/src/shellDrag.ts`), and every page of the front Workspace freezes the same way until the mark is gone, so the drag's guide or preview draws over the pages and its drop never reaches one; a still whose slot changes size under the drag, as a column's edge moves the area beside it live, keeps the page's proportions from its top-left corner rather than stretching, and the live page comes back at the slot's new size on release.
A new shell drag sets that mark rather than adding its guide to the overlay selector; a drag inside a page never touches the shell and is the page's own.
Radix layers and the Recent cycle mount as children of the body, while inline layers such as the Start panel (`role="dialog"`) and page note overlay (`data-slot="view-note-overlay"`) mount inside `#root`; `watchShellLayers` watches `document.body` (`childList` and `subtree`) while a page slot or paired computer's screen is mounted and schedules a sync only when a body child or an element matching `OVERLAY_SELECTOR` is added or removed.
While a layer that can move with its anchor (a popover, a menu) is drawn over a page the sync follows it every frame.
Pages sit only on the desks of the right lane's viewing column, and the lane is drawn over Agent Views, never under another part of the shell (PRD right-lane D-02; lane-desk-pair-view B35), so a page needs no still for the lane; a lane closed, the desk folded, or the desk behind a stacked tool column hides its slots before they go inert, which hides their pages without closing them (PRD lane-two-columns B3).
Only the desk of the Agent tab on screen is drawn: a page on another tab's desk or on no desk has no slot here, and its `browser_views` row names where it is (`tray`, null for no desk; lane-desk-pair-view D-37).

The idle still is one capture per shown page of the front Workspace, kept with the page's address and its slot's size; a still of another address or size is never drawn.
It is taken once a page has been quiet for half a second (`STILL_QUIET_MS`) after its load finished, its address changed, its slot changed size, or it came into view, and only while the page is shown, uncovered, loaded and not failed; nothing else asks, so an idle page is not captured again, and there is no timer per frame or per tick.
At most one capture is in flight per page, the stills are dropped with their display, when their page leaves the screen, and when the front Workspace changes, so the cache never holds more stills than pages on screen.
Each capture is one `capturePage` and PNG encode in the main process.

The window's corner notices ([Notices](../ui-behavior/workspace.md#notices)) do not freeze a page they can stand beside, since one stays for ten seconds or until it is answered: the sync that places the pages moves the notices left of every page that would cover them, by the corner's own margin (`noticeShift` in `web/src/browserViews.ts`), and back when the page goes.
A page that leaves them no room in the window, such as one over the whole of it, gives way to them as to a dialog until they are gone.

Tooltips never freeze a page, since they open and close too often.
A tooltip measures itself as it mounts, before Radix places it, and opens on the first side that fits the window and meets no shown page, trying its own side, the opposite one, then the two across (`web/src/tooltipSide.ts`), the shell's rectangles of the pages the last sync showed being the ones it avoids (`visiblePageRects`).
When every side that fits meets a page it keeps its own side and is drawn under the page; with no page shown, as in a plain browser tab, it keeps its own side.

## States

The toolbar holds Back, Forward, Reload (Stop while the page loads), the address, shown without a web scheme until it is focused, so a narrow area still shows the host, with the zoom badge at its right end while the page is not at 100%, the device size button, Comment and Open in default browser.
Open in default browser (issue 2293) hands the address the page shows now to the operating system's default browser by the one way the shell's window opens a link outside Hide: the shell opens it as a new window (`openLink`), and the desktop host refuses that window and passes a web or `mailto:` address to Electron's `shell.openExternal`, the same on macOS, Windows and Linux (`externalLink` in `desktop/src/main/externalLink.ts`, `Host.openExternal`), logging `link.external` with the scheme and host only, never the address.
The shell offers it only for an `http` or `https` address (`defaultBrowserAddress` in `web/src/browserViews.ts`), so a `file:` page, an outside page and a blank one show no button, and the host refuses any other scheme on its own as `link.refused`.
A connected device's page keeps the device's own address.
Open in default browser is offered only for its public web addresses (`isLocalNetworkHost`), as in another computer's screen, because the showing computer's browser would reach its own network for a local address ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
A local-network link the operator clicks in a device pane, ⌘-clicked (Ctrl-clicked off macOS) too, opens as a page in the Workspace in front (`openLink`), through the device's node, including LAN and local names ([#3086](https://github.com/with-hide/hide/issues/3086)).
In Desk's room and with no Workspace in front it opens nothing, since a page of Desk's desk opened from a link is this machine's (its machine comes from a session's own View alone).
A public modified link keeps opening the showing computer's default browser.
In a plain browser tab the page's existing Open in browser is the same way out.
In another computer's screen it is offered only for a public address ([A page in another computer's screen](other-computer.md#a-page-in-another-computers-screen)).
A page that cannot load says so in its slot with the address and Chromium's reason, and Reload loads its address again.
A page whose renderer stopped says the same with the reason.
In a plain browser tab a browser display shows its address on the toolbar row and reads `Pages open in the Hide desktop app.` below it, and a web address gets Open in browser, which opens it in a new tab.
A load the core asks for (a display's `load` stamp) writes three lines to the desktop log, nothing on screen: `browser.load_routed` when hided answered its route, `browser.load_committed` when its document committed and `browser.load_stopped` when its own load call settled, with `outcome` `loaded`, `failed` (with Chromium's `code`) or `aborted`.
Each carries the display `id`, the page's native `contents` id, since a display id repeats across checkouts and a load stamp is not global, the `load` stamp and `ms` since the host was asked, and never the checkout's path, so a load that never ends names the stage it stopped at.
The lines belong to that one load: a commit or stop that arrives while it still waits for its route is the earlier load's, a newer load or a failed route ends it, and a navigation the page makes itself writes none.
