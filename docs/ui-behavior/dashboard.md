# The Overview's 모아보기

- Code: `web/src/GatheredSurface.tsx`, `web/src/GatheredPage.tsx`, `web/src/AddPageDialog.tsx`, `web/src/gathered.ts`, `hide-core/src/dashboard.rs`, `hide-core/src/runtime/dashboard.rs`, `hide-core/src/dashboard_command.rs`, `hide-host/src/web_look.rs`, `hided/src/dashboard_cli.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## 모아보기

`모아보기` (`Screens`) is the Overview's second tab, right after Work: every local page of the chosen device's projects in one place, as pictures.
It follows the device switch and the project chip as the tabs beside it do.
In code and on the command line the list is the dashboard, because a screen is already another machine's view here.
The core owns the list, the pins, the names and which picture each page keeps; the window draws them and sends one event an intent (`dashboard_*`).

### What stands there

Three groups stand in this order, and an empty one is left out.

| Group | What is in it | Order |
| --- | --- | --- |
| `내가 고정한 화면` | Pages the operator, or an agent with `hide dashboard add`, pinned | As they were pinned |
| `지금 켜져 있는 웹` | Each web server that runs in a project's folder, named by the project, with its address | By port |
| `에이전트가 만든 HTML` | Each HTML file an agent opened, a file outside every project included | Opened last first; four show, and `N개 모두 보기` shows the rest |

A pinned page stands only among the pinned.
What opens can be added: nothing about how a page looks, what made it or what it contains is judged.
With nothing to show, the tab says `아직 모인 화면이 없어요` and what comes by itself.

- An agent's page is one tile per file, comes back to the front each time an agent opens it, and outlives its View and the session that opened it.
  The Views that agents had opened before this list existed are on it from the first start.
  A web address an agent opened is not a page it made and gives no tile.
- A web server is a listener of the existing port reading ([ADR 0014](../adr/0014-terminal-path.md)) that answers as a page.
  The machine's node asks each new listener inside a project folder once, with one `GET /` that reads the headers only and waits three seconds, over HTTPS when the listener does not speak HTTP.
  An HTML answer of any status, or a redirect, is a page; `400`, `405` and `426` are what a server says to a request that is not for it, and are none.
  A refusal, a timeout or a `5xx` without HTML settles nothing: the listener is asked again after 1, 2, 4, 8 and 16 further port readings and then left (`hide-core/src/ports.rs`).
  Nothing is asked again while the listener stays, and a listener outside every project is never asked.
- A device reached over SSH alone reads no ports, so it has no such group ([INSTALL.md](../INSTALL.md#what-each-system-supports)).

### A tile

A tile is the page's own picture at 16:9 with its name and where it is from: the file, the address, or for an agent's page when it was opened.
The picture is the one Hide took when a window last drew the page, by the one way pictures of pages are taken ([agent-control.md](../browser-displays/agent-control.md#agent-page-commands)); a tile is never live, and taking a picture never wakes, opens or unloads a page.
A page with no picture yet shows its name on a quiet ground.
The name is the one given it, else a server's project, else the page's title, else its file or address.
A shown address leaves out any sign-in, query and fragment, since they can carry a secret, and none of them is logged.

| State | What the tile shows |
| --- | --- |
| A server that listens | A green dot by its name |
| A pinned server that does not | Its picture dimmed, with `어제 23:10에 꺼졌어요` when Hide saw it stop and `꺼져 있어요` when it did not; it is itself again as soon as the server listens |
| A pinned file that is gone | `파일이 없어졌어요: <file>` with `다시 고르기`, which points the pin at another page and keeps its place and name, and `목록에서 빼기` |
| An agent's file that is gone, not pinned | No tile; it is back when the file is |

Whether files are there is asked of their machine once when the tab comes on screen and when the window comes back to it.
A browser's error page is never a tile's picture, since a page that failed is never pictured.

Pressing a tile opens the page whole.
Under the pointer, or with the keyboard in the tile, `전체로 열기`, `뷰로 열기` and a menu stand over the picture; the menu, which a right click opens too, also pins or unpins, renames and takes the page off the list.
A page of no project has no `뷰로 열기`, and one that only its pin keeps here has no `고정 풀기`, since taking it off the list is the same.
Taking a page off never deletes its file, stops its server or closes its View: an agent's page stays off until an agent opens it again, and a running server until it has stopped.

### A page open whole

A page opened whole lies over the tab with back, forward, reload, its name, its address and `모아보기로 돌아가기`; the tiles stay where they were beneath it.
Escape returns to the tiles, from the page itself too, and a second Escape closes the Overview.
It is the very View that shows the page, in whichever Workspace or bot's desk it stands, with its sign-in and its place in the page.
When no View shows it, the core holds one on no desk for it (`Held` in `hide-core/src/runtime/dashboard.rs`), in the project's own session and file boundary; `뷰로 열기` then puts that same View on the project's desk with nothing loaded again.
A held page is in no Views list and no agent reads it, at most 12 are held with the one opened longest ago closing first, and none outlives the daemon.
A page of no project, such as an internet address pinned by the operator, is held the same way under no project, so it opens with no project chosen and stays off every desk.
A link that asks for a new tab goes in the same page when it is an address of this machine or its network, and to the default browser otherwise; a file page's link to a file that is no page opens the page as a View in its project with that file beside it.
A plain browser tab draws no pages and says so there.

### Adding a page

`HTML이나 주소 붙이기` takes an `http` or `https` address, or an HTML file's path, typed or picked with the system's own file picker in the desktop app of that device, and an optional name.
The page is pinned, and adding the same page again gives one tile: the spellings of this machine's own address (`localhost`, `127.0.0.1`, `[::1]`) are one, as is an address with and without its last slash.
A file is checked as any page's file is ([The file boundary](../browser-displays/file-boundary.md#the-file-boundary)); one outside every project is kept by the desktop app's grant, so the core never holds its path, and it can be added only from that app's window.

`hide dashboard add <path-or-url> [--name <name>]`, `hide dashboard list` and `hide dashboard remove <id>` do the same from a pane, on the pane's device.
A page that needs fresh facts or buttons is an ordinary small web server that an agent writes and starts in the project; Hide gives a page no way into itself or this machine.

### What is kept

`~/.hide/state/dashboard.json` keeps the list ([state-folders.md](../install/state-folders.md)), apart from every older store, so an older build opens its own files unchanged.

| Cap | Number | What goes past it |
| --- | --- | --- |
| Pages remembered | 200 (`PAGES_KEPT`) | The unpinned one opened longest ago |
| Pins | 100 (`PINS_KEPT`) | A new pin is refused, saying so |
| Pictures | 100 (`STILLS_KEPT`) | The oldest unpinned page's, then the oldest |
| A name | 120 characters (`MAX_NAME_CHARS`) | Its end |

The list draws from the snapshot with nothing to wait for, and a closed Overview asks nothing.
