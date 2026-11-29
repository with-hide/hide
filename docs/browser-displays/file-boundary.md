# File pages and the file address boundary

- Code: `desktop/src/main/browser.ts`, `desktop/src/main/browserSync.ts`, `desktop/src/main/externalFiles.ts`, `desktop/scripts/fuses.mjs`, `hided/src/page_forward.rs`, `hided/src/node_pages.rs`, `hided/src/node_browser.rs`
- Index: [BROWSER_DISPLAYS.md](../BROWSER_DISPLAYS.md)

## The file boundary

A client names a local file through a `file:` URL, so hided checks it like any path a client sends, on `browser_open`, `browser_state` and the `view_layout` `navigate` action.
The shell, the daemon and the core spell a Windows drive path as `file:///C:/...`, preserving the drive as part of the path rather than a hostname; in Rust only `hide_platform::path`'s `to_file_url` and `from_file_url` write and read the URL, so the core checks the same `C:/...` path the daemon checked.
It decodes the path, refuses one that names another host or does not decode (`invalid_path`), runs it through the same checkout boundary the Explorer uses (`outside_checkout` for a file outside every registered checkout), and writes the checked path back as the one spelling the shell and the CLI also produce.
A refusal is a `path_refused` frame to that client and never reaches the core.
For a native `browser_state` report, a registered checkout's pinned physical root can be mapped back to its registered spelling before that same boundary checks the file.
This preserves a completed load's stamp when the checkout was registered through an alias, while a replaced root, a symlink escape or an unrelated file is still refused; it does not extend file-open authority.

A local HTML page is held to what a browser allows a local page, and no more.
It loads the display's own address, and its stylesheets, scripts, images, fonts, media and frames only from its own checkout, symbolic links resolved, so a link out of the checkout carries nothing out.
Its own checkout is the one whose root holds its file, even when another checkout's Workspace shows it, as an agent's open or a terminal link of another checkout's page does: the core names that root in the page's route (`BrowserRouteSource::checkout_path`, `Runtime::display_source_key`), hided hands it to the desktop app with the route (`root`), and the app confines the page's requests to it (`insideCheckout` in `desktop/src/main/browser.ts`); a connected device's route reads the page's files from the same checkout.
A script reads no file: a `fetch`, XHR, WebSocket or beacon of a `file:` address is refused, and because the app turns off Electron's `GrantFileProtocolExtraPrivileges` fuse (`desktop/scripts/fuses.mjs`, flipped at packaging before the bundle is signed and read back from the built app), a local page is an origin of its own, so no page of the checkout reads another's frame, nor the pixels of an image it drew.
It reaches no address of this machine or a private network: loopback, link-local, private and shared ranges, the names a resolver answers from the local network (`localhost`, `.local`, a name with no dot), and a public name that resolves to one of those, so Hide's daemon and the operator's dev servers stay out of reach.
Public internet addresses stay open for the page's resources, since a page of generated HTML often loads a font or a script from a CDN; what makes that safe is that no file of this machine can be read to send there.
A name is resolved once per page generation and the answer kept, so a name that changes its answer afterwards is not seen; the page's own address, a navigation or a popup it opens keep their rules above.
`localPageRequest` and `isLocalNetworkHost` in `desktop/src/main/browserSync.ts` decide, and `BrowserViews.localPageRequest` applies the decision to a request of every local file page, whoever opened it.
Each kind of refusal (a file, the network) is logged once per page generation as `browser.request_refused` with `reason: local_page_boundary` and the kind, and shows nothing on screen.
A page of a connected device's checkout is served through its own route, which refuses every request that is not that route's, and every navigation or new tab that leaves the route, logged as `browser.navigation_refused` or `browser.window_open_refused` with `reason: remote_file_boundary`.
Whether a page came through such a route is one test, `routed` in `desktop/src/main/browserSync.ts`: hided answers a route address only for a page of another machine and the page's own address for every page this Mac loads as it is, and every check in the host asks `routed` rather than reading the two addresses itself; `fileLink` beside it says where a file page's link goes.

### Outside pages

An HTML file outside every registered checkout that the operator clicked in a terminal of the desktop app (PRD outside-path-in-hide), or that an agent on the core's machine opened with `hide browser open`, is an outside page, and its address never reaches the core; an agent's path passes through hided once, to the window's gateway, and is neither kept nor logged there ([ARCHITECTURE.md](../ARCHITECTURE.md), A clicked path is one event).
An agent's outside page is that agent's open like any other (`hide view list` names its opener with an empty target), and that agent alone drives it with `hide browser connect` and the page commands, through the file capability ([Scoped browser control](agent-control.md#scoped-browser-control)); on an outside page the operator clicked, or another agent opened, they answer `outside_page_not_opened`.
The core records an open's opener only for an agent whose sessions it reads (`hide_session::Agent::from_kind`: Antigravity, Claude Code, Codex, Grok, OMP, OpenCode and Pi), so a plain shell's open, or one by another agent, counts as the operator's, and its own page commands on it answer `outside_page_not_opened` too ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
The desktop host grants the clicked file and its folder to the window that clicked it (`desktop/src/main/externalFiles.ts`), and the core holds a display of kind `external` with the grant's 32-hex id, the file's name and `html`, never a path or an address; the browser sync names it by `grant` with an empty `url`, and the host loads the granted file itself, with no `/browser-route`.
Its page follows every rule of a local page above with the grant's folder, links resolved, as its checkout: its own files load from that folder and below, and nothing outside it.
A navigation to a `file:` address outside the folder, by a link or by `window.open`, is refused and logged as `browser.navigation_refused` (or `browser.window_open_refused`) with `reason: external_folder_boundary` and the grant, and a `window.open` of a file inside the folder loads in the same tab rather than opening another display.
Each HTML grant holds one of 32 in-memory partitions, `hide-browser-external-<slot>`, so an outside page shares storage with no other live outside page and no checkout page; its storage is cleared when the grant ends, and the slot is handed out again only after that clear succeeds.
The page reports its state to the shell marked `external`, and the shell sends no `browser_state` for it, so its `file:` address is never written anywhere hided reads.
It is a gateway target of no capability but the file capability of the agent that opened it, and Comment does not offer it.
The core keeps the grant on its display and never prints it (`hide view list` leaves it out); hided passes it to the gateway with that agent's file purpose, so the page loads hidden for the agent even when no desk shows it.
A page command's answer names the page's `file:` address to that agent, which gave the path itself; hided passes the answer through and neither keeps nor logs it.
The grant ends when no tab stands on it: every browser sync names the grants of the core's outside displays and of opens still on their way (`external_grants`), the host lets go of the rest and destroys their pages, and a sync before the reloaded window has the core's tabs names nothing so a reload lets go of nothing.
A grant no sync has named since it was handed out is kept for 10 s (`UNNAMED_GRANT_GRACE_MS`), because the shell learns of it only from the click's answer, and an open the core never answers stops being named after 10 s (`PENDING_GRANT_MS`), so a lost open frees its grant.
When a window attaches it tells the core which grants its host still holds (`external_grants`), so a tab whose grant went with a quit app closes.
What the fuse changes beyond these pages: any `file:` page the app itself loads (the status page) is an origin of its own and loads only its own script and style, which it does; the shell, the preload and the main process load over loopback or from the asar and are unchanged. The `file:` loader no longer reads inside the asar, so the status page ships unpacked beside it (`ARCHITECTURE.md`, The desktop host).
`desktop/e2e` runs on a copy of Electron flipped the same way (`fused-electron.ts`), so what its tests prove is what ships; an unpackaged run of the app (`pnpm --dir desktop dev`) is stock Electron, where the request rules hold and the fuse does not.
What Comment's world can read on a local page is what the page itself can read, and no more.
The comment session evaluates in an isolated world of the page's own document: the same origin, session and request rules as the page's scripts, the file partition's `webSecurity`, and the `onBeforeRequest` rules of `desktop/src/main/browser.ts`.
It holds no `Network`, `Fetch`, `Page.navigate` or `Page.setBypassCSP`, which are the commands that could widen a world, and `hided` evaluates only the shipped `comment.js` and fixed expressions; the gateway refuses an evaluation that does not name a world.
`desktop/e2e/view-comment-file.spec.ts` measures it on a local page: a `fetch`, an XHR, an `<img>` drawn to a canvas, an `<iframe>` document and a request to a loopback server, started from the page's world, from an isolated world made through the debugger, and from `executeJavaScript`, answer the same in all three.
Those answers are the local page rules above, so the comment world adds nothing to what the page can reach, and the lease adds nothing for an agent.

A device file keeps its remote path through the UI boundary.
The core confirms that the current View belongs to the connected device and checkout, and hided reads the HTML and its declared relative assets through that device's consented `hide-host` channel.
The channel pins the checkout root, refuses traversal and links outside that root, and caps each response at 16 MiB.
The route serves the opened HTML plus at most 128 declared relative stylesheets, images, scripts, and CSS image or font URLs.
It refuses undeclared checkout files, including same-directory secrets, and sends a restrictive content security policy that prevents a remote HTML preview from contacting another origin.
The native page receives a random loopback route for its own View and load stamp; the route URL does not replace the remote address stored in the core or shown in the toolbar.
Remote `localhost`, `localhost.`, IPv4 `127/8`, IPv6 loopback, and IPv4-mapped IPv6 loopback HTTP, HTTPS, and WebSocket traffic instead uses a dedicated forward to that device's loopback port through the device's node link, whichever link the device has (an SSH device, a node that dialed in, a WSL device): each connection to the forward is one link stream that the node connects to its own loopback (`hided/src/page_forward.rs`, `LinkEnd::Loopback`), and the node refuses any address that is not loopback.
The native route binds a local loopback IP and uses its actual local port.
For `localhost`, the forward reserves both IPv4 and IPv6 loopback at that port before publishing the route, and a stream the node cannot connect to the first address tries the other, so either resolver choice reaches the device.
HTTPS keeps the source hostname or numeric loopback IP in the browser URL for certificate checks.
If this Mac cannot bind a numeric source IP for an HTTPS forward, the route fails explicitly.
The wildcard spelling `0.0.0.0` uses `127.0.0.1` as its safe local destination and a certificate for the wildcard name may fail validation.
The remote source address remains in the Browser toolbar.
Absolute loopback subrequests from a forwarded page use that View's forward when their scheme and source port match; other loopback requests are refused instead of reaching this Mac.
If the route fails, the page shows the failure; it never tries the same port on this Mac.
Each native route is bounded, belongs to the desktop process that requested it, and closes when its View closes, its device's link ends, or that process exits.
A forward carries at most 16 connections at once and a link at most 32 page streams; a connection past either is closed, and the first refusal a forward meets is logged (`page_forward` `stream.refused`).
Closing a route aborts its connections, which closes each one's stream on the node, before releasing both local listeners.
A route whose link ended is not reused: the next resolve builds it again on the device's current link, and the reaper releases it within two seconds.
A device whose link is down answers `host_unavailable` without being woken.
Creating a route reserves its View and load briefly, then builds it outside the route registry lock.
Other Views can close while that build is pending, and a canceled or superseded reservation cannot publish a late forward; at most four route builds may be in flight even when Views are repeatedly opened and closed.

### A screen whose core runs on another machine

When this Mac's hided runs in the node role ([ARCHITECTURE.md](../ARCHITECTURE.md#a-core-on-another-machine)), the desktop host asks it for routes exactly as it asks a core's daemon, and the same route registry, caps, reservation and reaper answer (`hided/src/node_pages.rs`).
The View's source comes from the core: the node asks `POST /relay/browser-source` on the link's relay port with its live relay grant, and the core answers the View's current address and load or none.
A page of this Mac loads as it is, except a `file:` page, which loads only inside a checkout the core opened on this Mac over the live link, at the real path the boundary resolved, and is refused with `file_page_outside_checkout` anywhere else, as a core's own `file:` pages are judged.
A loopback page of the core's machine, such as one an agent there opened with `hide browser open http://localhost:5173`, goes through the same page forward as a device's page, with the same address rules: each connection is one stream of the node's connection to its core, which the core's end connects to its own loopback (`hide-peer/src/mux.rs`); a connection already carried ends with its own ends or the link, not with the route.
A `file:` page of the core's machine is refused with `file_page_unavailable`, and a page of any other device with `host_unavailable`: the node reaches neither, and it never loads the same address on this Mac instead.
While the link is down every route request answers `core_unavailable`, and the reaper closes each route whose View the core no longer names.
A Browser View opens on the core only while its screen can be seen: some window is attached to it, the node's windows counting through their relays, or a paired computer that opens the core's machine is connected ([A machine with no window of its own](other-computer.md#a-page-in-another-computers-screen)); with neither, `hide browser open` answers `renderer_unavailable`.

The node's desktop window registers its CDP gateway with the node's daemon through the same `/browser-control`, and the registration (its address and control token) never leaves this Mac (`hided/src/node_browser.rs`).
The node tells the core only which windows are here, as owner pids, over `POST /relay/browser-control` on its live relay grant, again whenever a window registers or leaves, when a window that exited without leaving is noticed (it looks every five seconds), and on each new link; an announce the core refuses is sent again after two seconds, doubling to a minute.
The core keeps the windows for as long as that link lasts; it cannot check an announced pid, which belongs to another machine, so it trusts the node's account for it as it trusts that account's screens, and a node that announces a window is chosen for the callers whose only window it is.
Authority stays with the core: it checks the caller's credential, decides the Workspace, area and display, and asks the node over the link for the gateway's capability in that scope (`browser_gateway`); a node that does not answer is `browser_window_unreachable`.
The core chooses the window on the caller's own machine first, then its own window, then the one node window there is; several of a kind refuse with `browser_control_ambiguous`, as several windows on one daemon do.
A caller on this Mac gets this Mac's own capability URLs from `hide browser connect` and `hide browser open`, and for a page command a one-shot relay URL on this Mac's daemon (`ws://127.0.0.1:<port>/browser-relay/<ticket>`, valid ten seconds) that its CLI dials after the claim; the daemon pumps that CDP to its gateway, so none of it crosses the link.
The relay listens on a loopback port of its own that serves nothing else, so a ticket is no key to the daemon's screen routes, and it holds at most four relays, counting tickets not yet dialed; one past that is refused with `browser_relay_limit` before the gateway is asked.
A caller on a device gets no capability URL from the core's own window either (`hide browser open` and `connect` answer `browser_control_elsewhere` at once, without asking the gateway), because those URLs are the core machine's loopback; its page commands reach the window through the core.
A caller on the core's machine, or on a device, whose only window is this Mac's gets no capability URL (`browser_control_elsewhere`, since those URLs are this Mac's loopback); its page commands are relayed by the core through a link stream to the same relay, at most four per link, and a stream past that cap is refused with `browser_relay_limit` and a `link_stream.cap_reached` diagnostic.
The gateway's own limits stay the ones that hold: its client cap answers a relay's upgrade with a refusal the caller reads as `browser_control_busy`.
A page action the gateway asks for (open, close, select) goes to this Mac's daemon, which passes it to the core's `POST /relay/browser-control/action`; the core runs it as that window, through the same prepare/read/commit contract as its own window's, and refuses a pid the node never announced (`browser_control_unavailable`).
A node's window shows every checkout the core knows, as the core's own window does, so it holds the same authority: its page actions may name any of them.
Revocation follows the link: when it ends, the node drops its unused tickets, ends every relay it runs with `browser_relay_gateway_lost` (close code 4011), as a relay through the link ends, and asks the gateway's `POST /revoke` to drop every capability it issued, three times before it logs `revoke.failed` (the desktop host's own lease, which revokes everything when its daemon changes or goes, is the backstop); the gateway stays available for the next link, whose core is told about the window again.
The next link's browser questions wait for that revocation, so a gateway that does not answer it delays them by up to about seven seconds, and they read `browser_control_unavailable` meanwhile; nothing is handed out that the revocation could miss.
The core hides an ended link's windows rather than forgetting them, so a page action retried across a reconnect is recognized as the same window's (at most 16 nodes; ended ones go first).
Each relay logs one `relay.ended` row with where its CDP ran (`core`, `link` or `node`) and the bytes it carried.

A page the operator loaded can still follow its own links.
A `file:` page that moves to a file outside the checkouts keeps showing it in its view, but its report is refused at the boundary, so the core keeps the last address it accepted and a relaunch opens that one.
