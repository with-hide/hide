# Ownership, opening a page and Workspace servers

- Code: `hide-core/src/view_layout.rs`, `hide-core/src/runtime/view_areas.rs`, `hided/src/browser_control.rs`, `hided/src/browser_routes.rs`, `hided/src/cli.rs`, `desktop/src/main/browser.ts`
- Index: [BROWSER_DISPLAYS.md](../BROWSER_DISPLAYS.md)

## Who owns what

| Owner | Holds | Code |
| --- | --- | --- |
| The core | Browser View layout, requested address and load stamp, and the native page's reported loading state | `hide-core/src/view_layout.rs`, `hide-core/src/runtime/view_areas.rs`, `hide-core/src/runtime/workspace_control.rs` |
| hided | The local `file:` event boundary, checkout-scoped Browser commands and gateway discovery, and native routes into connected devices over their node links and, on a node whose core runs on another machine, into the core's machine and the node's own window's gateway | `hided/src/server.rs`, `hided/src/workspace_cli.rs`, `hided/src/browser_control.rs`, `hided/src/browser_relay.rs`, `hided/src/browser_routes.rs`, `hided/src/page_forward.rs`, `hided/src/node_pages.rs`, `hided/src/node_browser.rs`, `hided/src/browser_assets.rs` |
| The web shell | Where each page sits, since only it has the geometry, the toolbar, the overlay freeze, and the notice in a plain browser tab | `web/src/BrowserDisplay.tsx`, `web/src/browserViews.ts`, `web/src/host.ts` |
| The desktop app | The pages: one `WebContentsView` per display it was asked to show, their navigation, route requests, and their lifetime, including when a hidden one is unloaded; kept apart by who placed them, this window's shell or one paired machine's screen in it, each its own source | `desktop/src/main/browser.ts`, `desktop/src/main/browserSync.ts`, `desktop/src/main/host.ts`, `desktop/src/preload/index.ts`, `desktop/src/preload/remote.ts`, `desktop/src/main/remoteScreens.ts`, `desktop/src/main/remoteEgress.ts` |
| hided, between two paired machines | A screen page's way out through the machine whose screen it is: the guest's listener and the host's forward proxy on the `page` stream, and where a screen's page loads from | `hided/src/screen_net.rs`, `hided/src/remote_screen.rs` |

The core never loads a page and the desktop app never decides which displays exist.
The core's Browser View inventory is sent as an empty array when the last page closes, so the native host removes that page even when no other Browser View remains.
A display's `load` stamp is how the core asks for a load: the host loads the display's address again whenever the stamp is newer than the one it last applied, so opening an address the Workspace already shows focuses that display and loads it again rather than adding a second one.
The stamp is not saved; a relaunched page loads its address once when it is first shown or driven.
Each inventory row of a web page carries its address (`url`) and that stamp (`load`), so the desktop app can load a page that no slot on screen shows (PRD lane-desk-pair-view B32, D-37); an outside HTML file's row carries neither, since its path stays in the desktop app.
The retained inventory also carries the authoritative `area_id`, so native control never guesses a page's area from the front Workspace.
Only checkouts in the current connected catalog contribute to that inventory; a removed or disconnected checkout's saved layout grants no native page authority.
A page the Overview's 모아보기 opens whole with no View of it is in the inventory too, in an area named `held` of its project's checkout, or of `hide:dashboard` for a page of no project, on no desk and in no list an agent reads; opening it as a View moves that same display onto the desk ([dashboard.md](../ui-behavior/dashboard.md#a-page-open-whole)).

## A device's network

`BrowserRoutes` in `hided/src/browser_routes.rs` answers whose page it is, its load address and its proxy, for the owning window and a paired screen alike.
A device's HTTP or HTTPS page keeps its source address and uses that device's node proxy for every HTTP, HTTPS and WebSocket request, including a navigation, redirect and popup.
A service worker uses that same proxy; a worker request without a document cannot reach a literal local address, and a device session with no live device page refuses every request with the existing `remote_no_page` failure.
Names are resolved by that node once for each connection and the resulting numeric addresses are dialed there; the showing computer never resolves them or tries a direct connection.
A WSL distribution uses its Linux network namespace and resolver, including that distribution's NAT or mirrored networking, with no fallback to the Windows host's resolver or sockets.
The reach and caller rules are owned by with-hide/hide-private's `docs/device-connection-security.md`, section 8.1.

All web origins of one device share the existing device web session with its loopback pages: `persist:hide-browser-loopback-<device hash>` in the owning window, and the existing in-memory session per pair and device in a paired screen.
Keeping that session across origins preserves the device's sign-ins without sharing this computer's, another device's, or another pairing's storage.
Existing LAN and public-site sign-ins in the shared web session are not migrated: those device pages ask for sign-in again in the device session.
File pages retain their separate boundary and session.
The desktop consumes the route answer, sets its session proxy before loading, and refuses an incomplete answer; it does not classify the address to choose a network.
An old node is refused by the node protocol handshake and uses the existing device update flow; a paired screen of an older host uses the existing page failure asking to update Hide on that computer.

The registry shares one authenticated endpoint among a device's live web displays, at most eight distinct devices per daemon.
Before refusing a ninth with `browser_device_limit`, it removes ended displays and owners; it never evicts a live page.
An endpoint has no life without its displays and link, and each connection checks the credential's current owner and device again.
The existing `Places` and `pipe` policy counts 16 tunnels per route owner, shared across that owner's devices: the quietest tunnel idle for a minute gives its place first, otherwise up to 64 requests wait at most 30 seconds and receive `503 busy` when no place frees.
A different window process or guest seat has its own places; a closed tunnel frees its place immediately.
A same-load web navigation retains the route, while a new load or a move to a file or blank page ends it.
The existing reverse-core numeric loopback route remains separate: a node's window can reach its remote core's loopback but gains no new reach into the core's LAN; its fixed endpoint survives a same-load public-site visit and Back and ends with its display, load, owner or link.

## Opening a page

- `hide browser open <url-or-path> [--wait] [--request-id <id>]` from a shell the daemon can bind to a checkout: a pane of Hide's, or a local process whose working directory is inside a registered checkout (`docs/ARCHITECTURE.md`, hided and the WebSocket boundary).
  The CLI resolves a relative file on the calling machine, gives loopback hosts `http` and other hosts `https`, and submits one action scoped to the caller's checkout with no Workspace override.
  The core checks an HTML file against the registered checkout of its device whose root holds it, the caller's own or another one (`Runtime::display_source`), and reads it outside the core lock before placing its Browser View with the caller, as a terminal link to another checkout's file places it.
  The action result confirms View placement, while `hide view show <view-id>` returns `pending`, `loading`, `loaded`, `failed`, `unloaded`, `disconnected`, or `unsupported` for its native page.
  `unloaded` means the desktop app closed that load's page to give its memory back ([Unloading hidden pages](page-behavior.md#unloading-hidden-pages)); it loads again when shown or when an agent drives it.
  `disconnected` means nothing can draw a page that had loaded, and `unsupported` that nothing could draw a pending page: no desktop renderer is attached, no phone is paired and no paired computer that opens this machine is connected ([A machine with no window of its own](other-computer.md#a-page-in-another-computers-screen)).
  `--wait` ends with `page_unloaded` for an unloaded page, which a `hide browser` command on it loads again.
  Only an open from the pane the operator watches, the selected pane of the Workspace on screen, puts the page on its Agent tab's desk, in front when the lane is open (PRD lane-desk-pair-view B2) and a screen is attached to see it.
  Any other agent's pane, on that checkout or one not on screen, puts its page on no desk, in its pane's Views list, where it still loads and takes every `hide browser` command (B1, B32, D-37); a plain shell's pane and a shell bound only to the checkout add theirs behind on the desk in front; none moves a tab, checkout or keyboard, and the same address opened from two tabs is one page.
  The page opens as a tab of the active View area of the desk it lands on, or the page of the same address is found where it is; an agent never splits the View areas (PRD unseen-agent-views D-24), and an open with `--beside` opens nothing and is refused with the next action to run it again without `--beside`.
  A page an agent opens is unseen until the operator looks at it, and once the agent stopped its row waits in their Unread (읽을 것) as `볼 것`, never in Needs You ([status-model.md](../status-model.md#a-view-to-look-at), operator decision 2026-12-03); `hide browser snapshot`, `click` and the other commands on it leave that as it is, so an agent checks a page for itself with its own browser tool, not `hide browser open`.
  An ancestor that reads a delegated child's page with `snapshot`, `screenshot`, `eval`, `console` or `network` from its own pane turns the page's signal off on every ancestor.
  The desktop window's gateway, acting for a CDP client that creates a page, brings that page forward; it acts as `gateway:<key>:<path>`, one key per window, so the core tells it from a checkout shell (`gateway_caller_id`).
  A page that no slot on screen shows, on no desk, on another tab's desk or in a Workspace not in front, still loads when it is opened, hidden ([The page and its limits](page-behavior.md#the-page-and-its-limits)), so `--wait` ends `loaded` for it.
  An agent reads the checkout's Views (`hide view list`, `hide view show`, select, close, `--wait`) from any of its tabs, even when its tab is not the Workspace's active tab and the Workspace was never in front: every caller sees the same list, so such a page is listed as `pending` rather than missing.
  Each row names the sessions that opened it (`openers`, `here` on the caller's own) and whether the operator did, and `hide view list --session <id|here>` keeps the rows one session opened (PRD session-files D-31); the Files strip on screen shows only the keyboard session's and the operator's ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#file-views-per-checkout)).
  `--wait` polls that state for at most ten seconds and returns a failure if the page fails, disconnects, or remains pending; it does not reveal a hidden View.
  If a later status query fails, the refusal still carries the applied open request ID and View ID for reconciliation.
  The action receipt and page status carry the load stamp, so a concurrent reopen that supersedes the requested load returns `page_superseded` instead of the newer load's result.
  The CLI returns one JSON line, exits nonzero on refusal, and never starts Hide.
  Its successful result includes `cdp_http_url` and `browser_ws_url` when the native gateway can issue a capability for that display.
  If discovery fails after placement, the result retains its applied View receipt and carries `browser_control: {state: unavailable, reason, next_action}`; discovery does not undo or repeat the open.
  A desktop window refuses a page it has not made yet (`browser_control_unavailable`, about a tenth of a second after the open), so on that answer the open waits while the page reads `pending`, the state the core keeps until the window reports the page for that load, for at most three seconds (`PAGE_MADE_WITHIN` in `hided/src/cli.rs`), and asks once more; the window lists the page to its gateway in the same step that reports it (`update` in `desktop/src/main/browser.ts`), so the second ask finds it. An open whose window never answers takes up to those three seconds longer.
  `browser_control.next_action` is the step for `hide browser connect --display <id>`, never a second open, which would reload the page (`open_control` in `hided/src/cli.rs`): `hide browser snapshot <id>` and the other page commands when the window is on another machine (`browser_control_elsewhere`); a connect once the window is back when none is attached here (`browser_unsupported`) or it still does not answer after the wait (`browser_control_unavailable`); and hided's own reason and next step, unchanged, for every other refusal, among them a caller it refuses (`file_page_pane_only`, `outside_page_not_opened`, `file_page_elsewhere`).
- Click, double-click or press Enter on an HTML file (`.html`, `.htm` or `.xhtml`, case-insensitive) in the Explorer of a local or connected device checkout, or choose Open in Browser in its menu.
  Open source in the same menu shows the file's text in the tab its page had, or as an ordinary editor tab when it has none; Open to the side keeps its editor behavior. The View's switch turns the one tab between page and source ([files.md](../ui-behavior/files.md), An HTML file's one tab).
  The device host must have file access consent for a remote page to load.
- Click an HTML path (`.html`, `.htm` or `.xhtml`, case-insensitive) in a local desktop terminal, or choose Open in browser from that path's right-click menu.
  The shell sends the `reveal_path` or `file_open` any file of a checkout takes, and the core opens an HTML file as its page (`page_of_file`), with its checkout forward for a `reveal_path`; the existing local `file:` boundary checks the address.
  An HTML file of another checkout than the one in front opens in the front Workspace instead, with no reveal, so no checkout moves; the same boundary admits a file of any registered checkout.
  Open source in the same menu opens the file in the editor at the link's line instead, in the tab its page had.
  An HTML path outside every registered checkout, clicked in the desktop app's window on the core's machine, opens as an outside page instead (The file boundary, Outside pages); anywhere else it follows the desktop host's default-application boundary.
- Click a web address or an HTML file's chip in a conversation, an issue's body or a mission's report: it opens as a terminal's link does, as a display of the Workspace in front or, in a bot's room, of Hide Bot's desk, and ⌘-click (Ctrl off macOS) hands it to the default browser, the two swapped for a web address when Settings › General › Opening says `기본 브라우저` ([terminal.md](../ui-behavior/terminal.md), Terminal links).
- A page that opens a tab, a `target=_blank` link, a shift-click or `window.open` without window features, gets another browser display in the same Workspace, beside that page so the page that asked stays in view.
  The shell names the page (`beside_display`), and the core places the new display in the View area next to the page's area in Open to the side's order (right, left, down, up), else, the page's area being the only one, in a new area to its right; with the page gone it opens where any page would.
  An address the Workspace already shows is focused and loaded again there instead.
  A sized popup, `window.open` with window features the way a sign-in button opens one, is not a display; see Popups below.
- A local file page, a checkout's HTML file or an outside one, opens every `http` or `https` address it moves to as such a display beside it, whether it arrives as a link the page follows in place, a new tab or a sized popup, because the file partition holds no web page; its own `file:` links still move it in place under the file rules below.
- A checkout's file page on screen, this computer's or a device's, opens a link to any other file of its checkout than an HTML one (an image a report wraps in a link to itself, a PDF, a document) in the file view beside it, a click or a new tab alike, and the page stays where it is, so its tab, its View in a session's views and a relaunch keep the page (`linkedFile` in `desktop/src/main/browserSync.ts`).
  The host hands the shell the page's checkout root and the file's path, the shell sends one `file_open` with `beside` naming the page's Workspace, or a `desk_view_open` on Desk's desk, and the core places it in the area next to the active one; a link to another HTML file, to a folder or out of the checkout moves the page as before, and so does any link of a hidden page an agent drives, whose View would land where no one looks; an outside page's links stay in its tab ([Outside pages](file-boundary.md#outside-pages)).
  A loopback address is no exception: the page's own requests to this machine stay refused ([The file boundary](file-boundary.md#the-file-boundary)), while the display beside it is an ordinary web page.
  An address rewritten by the reverse-core loopback or file route is translated back to its source address before that request reaches the core; a device's web proxy preserves its source address.
- The address field in the display's toolbar loads what was typed into that display.

An empty address is a new-tab page rendered by the shell, with a focused address field and Open choices for File (⌘P) and Diff when the checkout has changes.
File and Diff use the existing palettes and replace the empty display, preserving its ID and position; a file read that fails leaves it intact, and one whose original tab was closed or navigated meanwhile cannot overwrite another tab.
Each + or View tab menu New tab action creates its own empty display in that area, without creating a native page.
Closing an untouched empty display adds nothing to Recent Closed or draft recovery.

A nonempty display holds only an `http`, `https` or `file` address with something after the `//`, or `about:blank`, within 8 KiB; anything else is refused with its reason and nothing changes.
A remote `file:` address is loaded through a checkout-scoped route, never as a file on this Mac.

## Running Workspace servers

The top row’s globe, `Open server`, right of the Overview icon, reuses the existing cwd-attributed pane listener projection.
The projection retains each bind address as well as its port, mapping wildcard listeners to loopback of the same address family.
The current device, checkout ID, path and endpoint are checked again when a choice is made; identical paths on a remote Project never authorize a local listener.
One endpoint uses the existing explicit Workspace `browser_open` route directly, and multiple endpoints use the shared popover picker.
Discovery identifies TCP listeners, so successful discovery does not prove an HTTP page loads; native verification must observe the actual Browser View loading the chosen IPv4/IPv6 URL and its connection-error recovery.
The action starts no server and adds no duplicate context footer.
