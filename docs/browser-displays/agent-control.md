# Scoped browser control, agent page commands and comment mode

- Code: `hided/src/browser_control.rs`, `hided/src/page_stills.rs`, `hided/src/browser_page/`, `hided/src/server.rs`, `hided/assets/browser/comment.js`, `hide-agent-hooks/src/workspace_context.rs`, `desktop/src/main/browserCdp.ts`, `web/src/ViewComments.tsx`
- Index: [BROWSER_DISPLAYS.md](../BROWSER_DISPLAYS.md)

## Scoped browser control

`hide browser connect [--display <id>]` uses the caller's existing Workspace credential and prints a JSON result with `cdp_http_url` and `browser_ws_url`.
It accepts no Workspace override and requires a connected desktop renderer.
An explicit display must be a browser in that credential's checkout; an omitted display uses that checkout's active View area for new targets.
An explicit display whose page the desktop app unloaded, a web page or a file page the caller drives, loads again first, hidden, and the connection waits up to five seconds for that load, then drives the page as it is; a page command (`hide browser snapshot` and the rest) connects the same way.
Discovery does not reveal the Workspace, activate the app, or start a daemon.

The desktop registers one private numeric-loopback gateway address and random control token with hided through daemon-authenticated `/browser-control`.
The registration is tied to the app PID and process birth, has a four-host cap, and is removed on release or discarded when a later request finds the app gone.
An ambiguous multi-window registration refuses discovery instead of choosing another window.
At most eight discovery and browser action requests are in flight, and discovery has an eight-second deadline with a 16 KiB response cap, no proxy and no redirects.
The CLI receives only the public capability URLs; it never receives the desktop registration token or the shell's daemon token.
The same gateway also answers the host calls other parts of the desktop host register by path (`DesktopHost.setHostCall`, `HostCall` in `desktop/src/main/browserCdp.ts`), checked with the control token after every route of its own, so a call never shadows one; each call sets its own body cap and socket wait, and the gateway knows nothing of what it does.
hided posts one through `BrowserControl::host_call` to this machine's window only, under the same eight requests in flight, with the caller's deadline and answer cap; `hide app` is the one call today (`/app-act`, [ask-window.md, Acting inside another app](../ui-behavior/ask-window.md#acting-inside-another-app-hide-app)).

CDP target creation uses authenticated `/browser-control/action` and the existing Workspace prepare/read/commit contract.
The core inserts a distinct browser display into the capability's named area even when another area is active or the same address is already open.
An unknown area refuses before placement.
CDP exposes HTTP(S) and blank pages to every caller the Workspace credential admits; filesystem paths and other schemes return `browser_address_unsupported` for attachment or creation.
A `file:` page is driven only by an agent or a shell in one of the operator's panes, which reads the same files through its own shell already (operator decision 2026-11-28): a checkout's HTML file shown in its Workspace, and an outside page it opened itself ([Outside pages](file-boundary.md#outside-pages)).
hided reads that caller from the capability it already checks (`Capability::drives_file_pages`: bound to a pane, which a bot's credential never is), decides the page once (`connection_scope` in `hided/src/browser_control.rs`) and asks the gateway's `/connect` for that one display with `purpose: "file"`.
A bot in any mode, Desk and a shell bound only to the checkout are refused `file_page_pane_only`, an outside page the operator clicked or another agent opened `outside_page_not_opened`, an outside file that is not HTML `display_unsupported`, and a caller on a connected device, or a page only a linked node's window shows, `file_page_elsewhere`, since such a page loads through a route rather than from this machine's files ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
The gateway lists a local file page only to a capability with a purpose (`seesPage` in `desktop/src/main/browserCdp.ts`): a checkout's file page to Comment's and the file capability, an outside page to the file capability alone, and neither to an agent's web capability, its area listing or an external client.
A file capability keeps the agent's command boundary below and refuses, beside it, `Page.navigate`, the `Fetch` domain and request interception, an isolated world with universal access, and closing or selecting its tab (`Page.close`, `Page.bringToFront`, `Target.closeTarget`, `Target.activateTarget`; `hide view close` and `hide view select` do that), so the page moves only as it moves for the operator (a web link opens beside it, a file link follows the file rules) and no client answers or redirects one of its loads.
A checkout's page a file capability has leased stays in its checkout for the rest of its generation (`cdpFileHeld` in `desktop/src/main/browser.ts`): a script, a link the agent writes, a redirect, a history move or `window.open` that would take it to a file outside the checkout is refused (`browser.navigation_refused` or `browser.window_open_refused` with `reason: checkout_boundary`, and the page's request guard, `localPageRequest`, for a load that event does not see), so the agent reads no file through the page that the page's own rules keep from it.
The gateway lists a checkout's page only while it shows a file of its checkout (`BrowserViews.cdpPages`), so a page a link took elsewhere before any agent drove it is driven by none, and a lease on a page that leaves ends at its next command.
The operator's own page, which no agent has driven, still follows a file link anywhere, as it did before ([The file boundary](file-boundary.md#the-file-boundary)).
The page's own rules hold while it is driven, because the host applies them to every request and navigation of the page's session, whoever started it ([The file boundary](file-boundary.md#the-file-boundary)): no script, the page's own or one an agent evaluates, reads a `file:` address, and the network rules stay as written.
Every HTTP(S) or blank native page generation blocks `file:` requests before its first load, independently of debugger attachment, and retains that restriction until the generation ends.
The native guard cancels file main-frame and child-frame navigation, redirects, resources and popup requests, including addresses assembled by `Runtime.evaluate`; it never attempts to recognize JavaScript source text.
Manual local-file displays retain the file policy below and are never CDP targets of an agent's web capability or an external client; only Comment mode's own lease and a pane's file capability reach one.
An explicit manual navigation to a validated local file replaces the restricted WebContents with the existing separate file partition instead of relaxing an in-flight generation.
Downloads and filesystem writes are disabled once a generation has held a debugger lease, including after disconnect.
Chromium still opens an unnamed intermediate file in the download folder, and may write a download's first bytes into it, before `will-download` refuses it; the cancellation deletes that file on Chromium's download thread, so no download is left behind.
Each native generation logs its first file request, navigation and popup refusal separately, and its first controlled-download refusal once; repeated attempts remain canceled without more diagnostic output.
Close and select bind the authenticated area into the core action and recheck the display's area and browser kind under the commit lock after retry lookup.
A page moved after the query is refused without changing its selection or closing it; shell renderers and terminal displays cannot be selected or closed by this route.
The app has one retry identity per launch registration, so retransmitting a completed close returns its receipt after the page is gone.
The core also publishes positive area scopes separately from its browser inventory, including empty areas of connected catalog checkouts.
Each scope has an incarnation that remains stable during ordinary layout changes and changes after authority is revoked and granted again.
The shell forwards these scopes through the existing native sync; a missing scope grants no CDP authority.
Capabilities pin that incarnation, so a coalesced snapshot that hides the intermediate revocation cannot revive an old connection URL.
The core records loss of authority when a session or checkout catalog is updated, before another worker update or snapshot read can hide it.
Unregistering a checkout, disconnecting its device or removing its area permanently revokes existing capabilities, so registering it again requires a fresh connection URL.
Closing an area's final page retains its area scope and allows a fresh target there without reviving an expired checkout capability.

The gateway creates a new private control token and random capability path for each app launch; restarting the app or replacing its daemon connection invalidates every old URL and debugger session.
It binds only numeric loopback, checks Host and Origin, and serves discovery only under the issued capability path.
It does not enable Electron's process-wide debugging port, and its target provider contains only the BrowserViews inventory, never the shell renderer or another area's pages.
The tab's attachment mark follows an actual debugger lease; disconnect detaches the client while preserving the display, and closing the display ends its sessions.
Browser-wide cookie, cache, permission, download, context and shutdown commands are refused; page-origin cookie reads are scoped to the current page.
Flattened descendant iframe sessions and one level of legacy session envelopes are supported; deeper legacy envelopes are refused before a mutation.
Limits are fixed in the host: 64 capabilities, 32 sockets, eight clients, 16 HTTP requests, 32 pending commands per client, 64 sessions per client, 4 MiB messages, 8 MiB buffered output and 600 commands per minute per client.
A command has a ten-second deadline; each client keeps at most 128 mutation receipts, accepts a replay for at most nine minutes, and retries an ambiguous core action at most three times with its original request identity.

### Client invocations

Use the complete `browser_ws_url` from `hide browser connect` as `browser_ws_url` below.
It is a capability: preserve its path, keep it out of shared logs, and request a fresh URL after its authority ends.
The supported profiles are agent-browser 0.38.2, chrome-devtools-mcp 1.10.1, Playwright 1.63.0 and the Browser Use 0.13.10 low-level session API.
Each client connects to an existing HTTP(S) or blank display; an area capability also permits a new display in that same area.

```sh
agent-browser --cdp "$browser_ws_url" open http://127.0.0.1:3000
agent-browser --cdp "$browser_ws_url" snapshot -i
```

```sh
chrome-devtools-mcp --wsEndpoint "$browser_ws_url" --no-usage-statistics --no-performance-crux
```

MCP's literal `--browser-url` mode resolves discovery at `/json/version` and loses the capability prefix; use its official `--wsEndpoint` option.
Anonymous root discovery remains unavailable.

```js
import { chromium } from "playwright";

const browser = await chromium.connectOverCDP(browser_ws_url, { noDefaults: true });
try {
  const context = browser.contexts()[0];
  const page = context.pages()[0];
  console.log(await page.title());
} finally {
  await browser.close(); // Disconnects this external client; preserves the display.
}
```

Playwright uses the existing context with `noDefaults: true`; creating another context or applying its default global download configuration is unsupported.
`Target.attachToBrowserTarget` supplies an opaque protocol parent for Playwright's independent page sessions, with only scoped discovery, version, and explicit child attach/detach commands.
It never attaches a native browser debugger or creates a context; virtual parents count toward the same 64-session limit and release their admitted children when detached.
Once the core confirms a selected-display or direct-page close, the gateway revokes that authority and drains the successful reply before the normal WebSocket close handshake, even when native retirement arrives later.
Page, tab and iframe target metadata carries one opaque context identifier per launch so clients can associate those targets with the existing context; it does not grant native context authority.
The gateway attests each leased debugger's native main frame before forwarding client commands and translates protocol frame references to that display's public page target ID.
Iframe target IDs retain their native frame identity only after attachment from that owned debugger; their session IDs remain opaque, and parent-frame references use the public page identity.
This translation applies to protocol frame metadata and commands, never to values returned by page evaluation.

```sh
BU_CDP_URL="$browser_ws_url" python - <<'PY'
import asyncio
import os
from browser_use import BrowserSession

async def main():
    session = BrowserSession(
        cdp_url=os.environ["BU_CDP_URL"], is_local=False, keep_alive=True,
        use_cloud=False, enable_default_extensions=False, accept_downloads=False,
        permissions=[], captcha_solver=False, auto_download_pdfs=False,
    )
    try:
        await session.connect()
        print(await session.get_tabs())
        page = await session.get_current_page()
        if page is None:
            raise RuntimeError("No eligible browser display is attached")
        print(await page.evaluate("() => document.title"))
    finally:
        await session.stop()

asyncio.run(main())
PY
```

This Browser Use example explicitly passes `BU_CDP_URL` to the Python API and uses `connect`, page queries and `stop`.
Default `Agent` or `start` watchdogs request browser-wide download behavior and are unsupported; this profile does not establish Browser Use CLI support.
Unrestricted browser-context administration is unsupported for every client, and a native file display for every client but a pane's file capability ([Scoped browser control](#scoped-browser-control)).

## Agent page commands

`hide browser snapshot|click|fill|type|press|hover|drag|scroll|wait|screenshot|eval|console|network <display> ...` read and drive one browser display of the caller's checkout, by its View id.
They are offered wherever `browser.open` is, to a pane on the core's machine and to a pane on a connected device alike, whose commands reach the window through the core ([A screen whose core runs on another machine](file-boundary.md#a-screen-whose-core-runs-on-another-machine)): `hide checkout show` lists each as `browser.<command>` (`BROWSER_PAGE_CAPABILITIES` in `hide-core/src/workspace_control.rs`, kept equal to `hided/src/browser_page/mod.rs`'s `VERBS` by a test), and hided removes them while no desktop window is attached, and every other `browser.` capability too while nothing can show this machine's pages ([A machine with no window of its own](other-computer.md#a-page-in-another-computers-screen)), the same for the agent hooks' Workspace probe (`WorkspaceInfo`) as for the command (`Seen::scope` in `hided/src/server.rs`).
`hide browser help` prints the agent guide for them, the commands, the ref format, checking with `--diff` and `changed`, and each failure reason with its recovery; `hide guide`, which the `hide` agent skill points at, sends browser work to it, and the session guidance names the commands and points at it (`hide-agent-hooks/src/workspace_context.rs`).
A snapshot of a device's web page names the address the core keeps for the display (`http://localhost:8765/...` or its LAN address) on its address line; the device proxy preserves that address, and console and network lines print the addresses the page used.
A snapshot is text and exits zero (`--json` prints that text as `{"ok":true,"value":"…"}`, as it does for `console` and `network`); an action prints one JSON line, `{"ok":true,"value":{…}}`, with what it did, `changed` and `next`, and `eval` its page value as `value.value`; every failure prints `{"ok":false,"error":{"code","message","display"}}` and exits non-zero.

Each command is one connection and one debugger lease: the CLI asks hided for a relay to the display ([ARCHITECTURE.md](../ARCHITECTURE.md#hided-and-the-websocket-boundary)), attaches to its page, does its work and disconnects, which releases the lease and turns the tab's attachment mark off.
A display another debugger holds, an external client, another `hide browser` command or the operator's Comment mode ([Comment mode](#comment-mode)), fails `display_busy` at once; nothing queues.
A display that is not HTTP(S), blank or a file page fails `display_unsupported`, a file page the caller does not drive fails with its reason ([Scoped browser control](#scoped-browser-control): `file_page_pane_only`, `outside_page_not_opened`, `file_page_elsewhere`), a missing one `display_missing`, and one that closes during the command `display_closed`.
Nothing outlives the command in hided or on disk, except the file `screenshot` writes: refs are `data-ct-ref` attributes of the page's elements, so they survive a re-snapshot of the same document and start again at `@1` after a navigation, and the `--diff` baselines and the no-change streak live in a non-enumerable property of each frame's document.
Every CDP step has an eight-second deadline, below the gateway's ten-second command deadline, which would otherwise end the whole lease, and a whole command ends with `page_unresponsive` after two minutes.

Cross-origin frames are auto-attached, up to 24 per page, and each frame's document carries a tag of four random characters; a snapshot shows it as `# OOPIF <tag> origin=<origin>` with refs `@<tag>:N`, and its field values and link targets reduced to their origin.
A frame has its own renderer, so one that answers nothing within a step (its `Page.enable`, a read of its document or its own frame lookup) does not fail the command: the snapshot notes it as `# OOPIF unresponsive origin=<origin> - no answer in time; ...` right after the top document, with the origin its `location.origin` would have, reads the rest of the page, and gives it no tag, refs or baseline of its own.
Only an unanswered call counts as silence: a closed connection, including the relay's idle close, still fails the command.
The note is part of the top document's `--diff` baseline, so a diff names a frame once, when it goes silent or answers again; the lines a frame showed before it went silent cannot be read back and are not reported as removed.
Silence is what one read observed, not a state of the frame: every frame stays known, and a read of the page (every snapshot, the capture before an action and each one after it, every poll of a `wait`) asks again a frame that gave no answer before.
That covers a frame that missed its `Page.enable`, its tag, its look for its own frames or an earlier read.
The budget is for silence, not for a frame's history: a frame is given up in a command after `MISS_LIMIT` (two) unanswered rounds in a row, the round that found it silent and one more in case it was only slow.
It is counted per kind of request: its `Page.enable`, tag and reads together, and its look for its own frames apart.
Only an answer of the same kind starts a count again, so a frame that answers reads but never the look for its own frames is given up for that look after two, and one whose reads hang is given up for reads even if its look answers.
A given-up frame is noted and not asked again for the rest of that command, so a frame that never answers costs at most two steps (its rounds run together with the other frames', one step each) and not one on every read.
A read that would have asked it gets the silence it already showed (`Page::eval` and `Page::eval_all` answer a frame the command has given up on without sending), so the frame stays unread and named, never counted as a change or as absent.
The next command starts with a clean budget.
A look for a frame's own frames that went unanswered waits for the next read of the page; it is not asked again in the same call.
Each such round sends its calls together: `Page.enable` for the frames not yet enabled, then their tags, then the reads and the tag checks that follow them and the baseline swaps.
It reads the answers under one deadline, so the frames a page holds cost one step between them per round.
Looking inside several frames for their own frames is one such round too, not one frame after another.
The gateway handles each command as it arrives, not in sequence, and each frame has its own renderer, so a frame's answer is due one step after the round's calls were sent.
The gateway holds at most 32 commands per client, and it keeps one that nobody answers until its ten-second deadline, when it answers with an error.
`Cdp` therefore keeps every command it sent until a message of the gateway's ends it, an answer or its deadline error, and never from the time alone, since a relay in between delays the gateway's clock by an amount no client can know.
The calls of a batch of frame reads go in rounds that bring the commands held to at most 28, the top document's first and always.
A session whose last command has not been answered is asked again only while no more than 16 are held, so a renderer that is not answering cannot take the room a session not yet asked needs.
A call that does not fit is not sent, and every other call goes on: a frame that answers is read beside the frames that do not.
A call that was never sent (`CdpError::NotSent`, also when no time is left) reads as unread this round but is not a miss, since the frame was not asked; a later round asks it.
The top document's calls, a single call and an input event among them, are never held back by what frames hold, so a drag's release is always sent.
The gateway's pending cap, unlike its 600-commands-a-minute limit, is therefore never passed because of frames that are silent.
Nothing is sent when no time is left.
A frame that goes silent while its baseline is swapped leaves the snapshot for a note, so a diff shows the note and not every line of the frame as new.
A silent frame is never evidence of absence: a ref whose frame tag no readable frame carries, while a frame that gave no document may be the one, is neither stale nor gone, but fails an action with `page_unresponsive` and leaves `wait` to its next poll, so `wait --gone @tag:N` never succeeds on a frame that has only not answered yet.
That failure's `next_action` says to take a fresh snapshot: a ref from an earlier snapshot is the likelier cause, and the remedy is the same whether or not the silent frame was ever the ref's.
`wait` asks the top document and every frame together at each poll, inside the budget above, and a wait that times out says that frames were not read and names their origins.
A wait's first poll is a whole read, each call under a step, so a short timeout still finds what is already there.
Every read of a later poll waits no longer than the wait has left (and no longer than a step), so `wait` reports `timeout` at its deadline, not a step after it.
A poll interval counts only the sessions actually asked, not the frames the command has given up on.
A read cut short by the deadline is a wait that ran out of time, not `page_unresponsive`.
When it was the top document's read that was cut short, the `timeout` says the last poll ended before the page answered, so the text is not known to be absent.
An action's change check that could not read a frame says so, with the frame's origin, instead of reporting that nothing changed, and adds no stall to the streak.
The change check compares like with like: a frame that one of the two reads (before the action, after it) could not read is left out of both texts, so a frame that answered in one read and not the other is never a content change, and it is named: with no other change the answer says the frame did not answer and adds no stall, and with a change it ends with an `# unread:` line naming the frames that could not be compared.
A frame whose own frames could not be looked for (its look for child frames got no answer) is as unread as one that gave no document: a ref that no readable frame carries may be a child of it, so it is not stale or gone either.
That frame has been read, so it keeps its section and its refs and is compared normally.
The frames inside it are the unread ones: a snapshot notes them as `# OOPIF unlisted origin=<origin>` after the top document, a change check leaves them out of both texts and names the frame, and a `wait` that times out says the frames inside it were not listed.
The note is not the unresponsive note of a frame that gave no document, and the frame is not called silent.
The frame that holds the keyboard focus is found by asking every frame together. When none reports the focus and a frame did not answer, `type` and `press` fail with `page_unresponsive` and send nothing, since the focus may be in the frame that did not answer; the top document is the answer only when every frame answered and none holds the focus.
An action on such a ref goes to that frame's own session in its own coordinates, so a ref from a frame that navigated fails `ref_stale` instead of touching another element.
Same-origin frames and open shadow roots are read and acted on through the top document.
`changed` compares a snapshot of every frame taken before the action with one after it, read again after 0.7 and 1.2 seconds when nothing changed yet; clickable detection is capped in document order so a scroll alone never reads as a change.

Input and screenshots go only to a display on screen, so the operator sees what an action does, or to a page on no desk, which no screen shows and so no action can be drawn over (PRD lane-desk-pair-view B32): every page on no desk takes them, whichever of them its never-drawn area selects (`takes_input` in `hided/src/server.rs`).
The phone's picture of a page, and a mission node's kept picture of its page (`hided/src/page_stills.rs`, taken the first moment the window reports the page loaded and shown, [missions.md](../ui-behavior/missions.md#the-mission-screen), Node pictures), and a page's picture in the Overview's 모아보기, taken by the same worker at the same moment ([dashboard.md](../ui-behavior/dashboard.md#a-tile)), are reads and do not ask it (`hided/src/mobile/page_shot.rs`): the host takes it with Electron's `capturePage` (`BrowserViews.still`), which gives a page behind another tab its own picture, where the debugger's capture times out; a page Chromium never drew gives an empty image, which the phone answers with `not_drawn`.
The debugger's capture (`Page.captureScreenshot`) of a page loaded off screen that no slot has shown yet does not answer, so `hide browser screenshot` of it fails `display_hidden` after the step's deadline, and its next action, to ask the operator to show it, is the remedy; its input and every reading command work.
Electron's own `capturePage` is what the phone's still uses: measured on Electron 44.4.5 (2026-11-23, an isolated candidate on a Mac whose screen was locked), it returned the page's own picture in about 10 ms for a page in front and one behind another tab, where the debugger's capture timed out, and an empty 0 x 0 image for a page laid out off screen and never shown; that page gave a picture only in runs where a debugger capture had been tried on it first, so a never-shown page is treated as having none.
An earlier run on an unlocked Mac's screen (live-checks c3) had the debugger's capture answer for a page just sent behind another tab.
Why the debugger's capture stops is not proven; Chromium producing no new frame for a page that is not on an unlocked screen fits both runs, so the phone does not depend on it.
The action overlay an agent's input draws on such a page clears itself once the page is shown, since a page no screen shows runs no animation frame.
A display on a desk that is not its area's selected View fails them at once with `display_hidden`, whose next step is to ask the operator to show it, since an agent that is not in the operator's pane cannot bring it forward on the checkout on screen; hided reads that from the core's view list when it opens the relay.
That is hided's own rule, not Chromium's: a View the host hides still answers.
A selected View of a Workspace that is not in front is not refused: the host hides it, yet the page still reports its document visible and Chromium answers input and screenshots within the step, so no input times out there and none waits to be delivered when the Workspace returns, and the operator does not see the action drawn.
The page's own visibility is not the test either: a selected View in a window another app covers reads `hidden` and still takes input and screenshots.
An input the page does not answer within the step, because a script holds it, fails `page_unresponsive` and is not undone: the event was sent and takes effect when the script yields, so the failure's `next_action` says it may already have happened and to look with `snapshot --diff` before repeating it, as it does when the relay ends the connection before the answer.
A call that times out and then finds the connection closed or a dialog open reports that cause, not silence.
A press that held the page this way ran its handler to the end, and no release or click arrives later, since the command sends none after the failure and its session ending delivers none.
A drag whose move or drop the page does not answer sends no release either, for the same reason: a release a held page would take when its script yields lands long after the command reported its failure, and it does not switch drag interception off, which ends with the session.
Reading commands work on a hidden display.
No command calls `Page.bringToFront`, moves the operator's mouse, changes the View in front or takes keyboard focus.
A JavaScript dialog is never answered for the operator: an action that opens one reports its type and message, and while it is open the next command's `Page.enable` on the top document's session gets no answer within the step deadline and fails `dialog_open`; Electron shows the dialog as a sheet on the window, where the operator answers it.
A step that gets no answer after the command received a dialog event from any frame also fails `dialog_open`.
A dialog that a cross-origin frame opened before the command started cannot be told from a frame whose script never yields, since Chromium sends no event again to a new client, so that frame is noted as unresponsive and the rest of the page is read.
Such a dialog does not hold the top document: a click on a top-document button was answered and ran its handler while a frame's `confirm` was open, which is why the frame is noted and not the whole page refused.
`console` relies on Chromium replaying the messages the current document logged to a session that enables `Runtime`, and shows the newest 50; `network` reads the document's resource timing, the newest 100 rows, and has no request or response headers or bodies.
`wait --timeout` is at most 60 seconds and `--verify` at most 10.
There is no file upload and no download: `DOM.setFileInputFiles` stays refused by the gateway and downloads stay disabled for a page that has held a debugger lease.
`Input.dispatchDragEvent` with a `data.files` list that is not empty is refused for the same reason, since dropping files hands the page local files as an upload does; a drag that carries no files passes.
A native HTML5 drag whose intercepted data names files fails `drag_carries_files` before any replay, so the gateway's refusal is never the first the agent hears of it; its `next_action` says not to retry, since a pointer drag would start the native drag where the gateway sees neither it nor its files.

Each action draws on the operator's view of the page: an arrow cursor in the accent color glides to the target, a click ripples, a drag leaves a line, filled fields flash, a pressed key is named beside its field and a scroll shows an arrow.
It is one `<hide-agent-overlay>` element, a direct child of the document element with a closed shadow root, `aria-hidden` and `pointer-events: none`, so it never enters a snapshot and lets the operator's clicks through; it removes itself two seconds after the last action.
Drawing it has a one-second deadline and never fails a command; reading commands draw nothing.

The page-side code is chromux's (MIT, `modakbul-gongbang/chromux` `93f770f`), kept as embedded assets that carry its notice: `snapshot.js`, `dom.js` (deep query, target checks, fill and the wait probes), `render.js` (`--diff`, `--grep`, `changed`, evaluated in an isolated world) and `overlay.js`.

## Comment mode

A page is a native view the shell cannot draw over, so the pointing half of the operator's Comment mode on a page ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#view-openers-and-comments), PRD view-opener-feedback D-07) is drawn by hided inside the page (`hided/src/browser_page/comment.rs`).
The window's `browser_comment` event turns it on: hided takes the display's debugger lease, as a `hide browser` command does, and draws `hided/assets/browser/comment.js` in an isolated world, `hide-comment`, with the page's comments for its current address as numbered pins.
The overlay only points: it outlines the element under the pointer, takes a click or a drag, and reports the place through a binding that exists only in that world, acting only on trusted input, so the page's own scripts can neither see the binding nor pick a place.
hided takes the place's screenshot at once, with the overlay hidden for that frame, keeps it as the session's one pick, and sends the window a `browser_comment` frame with `pick` (its id, the anchor, and where it shows as fractions of the page's viewport); a pin pressed sends `open` with the comment's id instead.
The window writes the note in its own layer over the page's slot (`PageNoteLayer` in `web/src/ViewComments.tsx`), which freezes the page to its still as any overlay does ([Overlays](page-behavior.md#overlays)) and takes the keyboard from it, so the page's scripts can neither read nor change the note (D-17).
Add sends `browser_comment` with `add` {pick, note}; hided takes the pick it holds, once, and hands the add with its screenshot to the window's feedback queue, which stages the screenshot and gives the core the same `view_comment` event the shell sends, in order with that window's other comments and Sends.
A pick another pick replaced, or one whose session ended, adds nothing and is logged (`pick.gone`); a page that navigates, to a new document or within the same one (a route, a fragment, back or forward), drops the pick it held and sends `dropped`, which closes the note, and a window whose socket closes clears every page's Comment state; an edit or a delete from the card a pin opens is the shell's own `view_comment` event.
While a pick's screenshot is taken the overlay is drawn clear but still takes every press, and the operator's pointer and mouse events on it never bubble to the page's own listeners; a page's capture-phase listener still sees where a press landed, as it sees any input, and nothing it does there reaches a comment.
A comment's screenshot is the page clipped to the element or area (scaled down past a pixel cap), staged in this machine's `view-feedback` folder; only its name reaches the core, and a Send carries the bytes to the recipient's machine ([delivery.md](../delivery.md#the-operators-view-feedback)).
Turning it on gives the page the keyboard, so Esc reaches the overlay without a click in the page first.
The window shows Comment on only when hided's `browser_comment` frame says on, which it sends once the overlay is in the page; until then the turn-on is `starting`, a press on the button takes it back, and leaving the View turns it off as it would a running one.
While it is on, the window sends the pins again as an `update`, which redraws a running session and never starts one, so pins that cross the page's own Esc cannot turn Comment back on.
A session is the View's in its checkout, keyed by device, checkout path and display id, because display ids repeat across checkouts; every `browser_comment` frame names the `workspace` and the `display_id`.
A session belongs to the window that turned it on and ends when Comment or Esc turns it off, when the page navigates away from a document it can draw on, when the lease ends, and when the window goes; ending never waits behind the pins the session still has to draw, so a lost message cannot leave the page held.
hided answers each end with a `browser_comment` frame whose `reason` is null for the operator's own end.
At most four sessions run at once (`comment_limit`), a display another debugger holds cannot start one (`display_busy`), and while a session holds the lease an agent's `hide browser` command on that page fails `display_busy`, the known cost of drawing inside the page.
A screen whose daemon relays a linked node's pages cannot reach their gateway, so Comment there answers `comment_unavailable_here` ([INSTALL.md](../INSTALL.md#what-each-system-supports)).

A local HTML page, a `file:` display inside a checkout, takes Comment as a web page does, through a lease that exists for Comment alone.
hided asks the gateway's `/connect` with `purpose: "comment"` for one display (`BrowserControl::comment_capability`); no other caller names a purpose, a pane's scope is built without one (`scope_of`), a linked node's daemon refuses a scope that carries one (`scope_valid`), and the capability goes to the comment session and nowhere else, never into a result for a pane or a `hide browser` path.
For that purpose the gateway lists the display's page even when it is a `file:` page of the file partition (`Browser.cdpPages` marks it `local`), as it does for a pane's file capability ([Scoped browser control](#scoped-browser-control)); for an agent's web capability no such page exists: its `/connect` on it keeps the 409 `Display has no eligible HTTP(S) browser target`, and its area listing, `Target.getTargets` and attach never name it.
A comment capability carries only the methods the session sends, `Target.getTargets`, `Target.attachToTarget`, `Page.enable`, `Page.getFrameTree`, `Page.createIsolatedWorld`, `Runtime.enable`, `Runtime.addBinding`, `Runtime.evaluate` (only in a world the same lease made with `Page.createIsolatedWorld`) and `Page.captureScreenshot`, each with only the parameters the session sends (no `grantUniveralAccess`, `userGesture` or `includeCommandLineAPI`), and passes only the events it reads, `Runtime.bindingCalled`, `Page.frameNavigated`, `Page.navigatedWithinDocument` and `Inspector.detached`.
Navigation, `Fetch`, `Network`, `Input`, `DOM`, new or child targets, `Page.close`, downloads and every other command are refused for it before they reach the page, and it has no discovery listing.
The lease ends as any does: when the page stops being a `file:` page (or a web page, for a web display) it is revoked, so a document that replaced the page ends the session, and the session answers its reason.
The same capability is what the session asks for on a web page, so Comment holds a web page to the same list.
A session that cannot start, or ends on its own, answers a reason the window turns into a hint on the Comment button: `browser_control_unavailable` (the desktop window's gateway did not answer or no longer authorizes the area), `display_missing` and `display_closed` (the page closed or was replaced), `page_unresponsive` and `dialog_open`, beside `display_busy`, `comment_limit` and `comment_unavailable_here`; another reason shows as `Comment stopped · <reason>`.
