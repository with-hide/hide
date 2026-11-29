# Device rail, other machines and the phone companion

- Code: `web/src/components/device-rail.tsx`, `web/src/devices.ts`, `web/src/RemoteStage.tsx`, `web/src/screenMachine.ts`, `web/src/guestWork.ts`, `web/src/GuestWorkRows.tsx`, `web/src/settings/PhoneRows.tsx`, `web/src/settings/ExternalToolsTab.tsx`, `web/src/mobile/HostList.tsx`, `web/src/mobile/demoSocket.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Device rail

Web owner: `web/src/components/device-rail.tsx`, `web/src/devices.ts`, `web/src/computers.ts`, `web/src/RemoteStage.tsx`, the rail branch of `web/src/sidebar.tsx`.

This section supersedes PRD home-device-rail rows D-10, D-11, D-27, B3, B4 and B12 (quick device-rail-badges): the Inbox, the rail that came and went with the first remote device, the Needs You-only badge and the footer device button no longer exist.
Quick device-rail-slack then narrowed the rail to `--size-rail` (48), ran it the sidebar's full height, took the names off the tiles and left Working to the session rows.

This Mac is this document's name for the machine the core runs on; the screen names it as its system does, This Mac on macOS, This PC on Windows and This computer on Linux, in the interface language (`common.thisMac`, `common.thisPc`, `common.thisComputer`: `이 Mac`, `이 PC`, `이 컴퓨터` in Korean).
The core sends no word for it: its device row has no `label` but the one it kept from a move (below), only its system in `host.platform`, and every surface that names it, the sidebar title, the rail, Home, Settings, the Overview's device switch, the start panel, ⌘K and the phone's start sheet, words it from that system (`systemMachineKey` and `machineName` in `web/src/screenMachine.ts`), so one screen never shows it in two languages; on its screen that another computer shows, every one of them says the name that computer's window calls it by instead (`ownMachineName`), since This Mac there would name the viewer's machine.
The rail is always shown, even when This Mac is the only device: the sidebar's full-height left column, with the single sidebar list to its right and the device title above it in the window's top row, holding This Mac, each registered device in the core's order, and a `+` (`기기 추가`, a dashed tile) directly under the last device tile.
The stored sidebar width stays the content column's; the rail adds `--size-rail` to its left while it shows, and the drag edge sits on the content column.
Each tile is a 32 rounded square with no name under it: This Mac draws the laptop glyph and a device the monogram of its name, the first letter of each of its first two words, split at spaces, dots, dashes and underscores, and a one-word name where a small letter meets a capital (`Mac mini` → `Mm`, `build-box` → `Bb`, `MacBook` → `MB`, `mini` → `M`); the tile's hint, shown to its right, is the name followed by `연결 안 됨` or each count it marks in full (`mini · Needs You 12 · Done 1`), since the pill stops at `9+`.
The selected tile is ringed (a 2px ring 2px off the tile), and one tile is selected at a time.
A tile carries at most one mark, notched into its top-right corner by a ring of the rail's fill, and it is the most urgent state: the Needs You count in a `--warning` pill, `9+` from 10, or, with no Needs You, a `--success` dot with no number while the device has unseen Done.
Working has no mark on the rail, since it is no reason to switch device; the 태스크 list counts it.
A mark's digits are `--status-foreground`, white in Light and near-black in Dark.
The counts come from the device's published `agent_scope` values; the browser does not rederive them.
A device that is not connected dims its glyph and wears a `×` at the bottom-right, with no mark, since its last counts are not current; selected, its sidebar shows only its name, `연결 안 됨` and `다시 연결`, which retries the connection in place, and never the tree it last reported; while the center already offers `다시 연결` for that device (its Work, Projects and Backlog body, or its Workspace's surface or stale line), the sidebar leaves its own out, so the same action is drawn once.
A delayed or failed agent-state query alone leaves the connected device, its tree and terminals available; retained agent activity uses the existing Unknown state until a successful query confirms it, without a disconnected message or a new alert.
A paired machine's tile is that machine's own screen, so it counts what that machine told of its own Needs You and Done (`navigator.peer_work`) and nothing while it tells nothing; this computer's work that runs on a paired machine is counted on this computer's tile (PRD device-connect-iroh D-50).
Opening that work, from a mission card, a row of the 태스크 or 프로젝트 list, ⌘K, a notice, a child chip or Return, or anything else that opens a pane (`openAgent`), shows it in that machine's tile, ringed, on that machine's `<this computer>에서 시킨 일` page of the pane, where the operator reads it and types into it (D-55, operator decision 2026-11-28; [Another machine's work on this computer](#another-machines-work-on-this-computer)).
While that page shows the pane, it is looked at on this computer as the pane in front is: a turn that ends then is read, and no notification comes for it; once the page shows something else, or the window leaves that tile, its next turn is news again ([status-model.md](../status-model.md#hide-owns-the-read-axis-at-pane-level)).
Its Views, a split, a new tab, a resume and its session beside Desk stay in this computer's tile, with that machine's mark, and so does the pane itself where that machine's screen cannot show it now: a browser tab, an older desktop app, a machine not connected, paused, confirming or waiting for an update, a page that lists no such pane, or one that answers nothing within ten seconds because its build is older (`SHOW_ANSWER_MS`); then this computer's tile is the one ringed while the center shows it (`railFrontId`).
Any move of the screen meanwhile ends the wait for that answer, so a late answer moves nothing.
Selecting a device tile sends `focus_device`, and the sidebar becomes that device's single project and session list; no row of its own names the device, while Needs You also lists the other connected devices' rows, each with its device's chip ([Sidebar hierarchy](sidebar.md#sidebar-hierarchy), operator decision 2026-11-08).
In the desktop app ⌥⌘1-9 (Alt+Shift+1-9 on Windows and Linux) selects the computer tile at that number, top to bottom with This Mac first, paired machines included, whether or not the rail shows and whether or not another machine's screen holds the keyboard, and holding ⌥⌘ alone floats each tile's number at its top left (see Keycaps, tooltips, and icon buttons); a number with no tile does nothing.
⇧⌘ would have been the shorter chord, but macOS keeps ⇧⌘3, ⇧⌘4 and ⇧⌘5 for screenshots, so three tiles could never be reached; ⌘1-9 belongs to the tabs.
Every tile is a button reached with Tab and chosen with Enter or Space, named for assistive technology by the device, its connection and each count it marks (`mini, 연결 안 됨`, `This Mac, Needs You 2, Done 1`).
`기기 추가` opens Settings › Devices with the Add device dialog in front, as the hidden rail's `기기 추가…` and the Add a project dialog's host list do.
Removing the device in front moves the front to This Mac; that device's agents stay on it, and the rail stays.

Each bot (an external tool, Settings › 봇) connected in its own space has a tile after `+`, under a short line, one per bot in the order the bots connected, and only the bots of this window's core (PRD hide-external-control D-50, D-51; mission-87).
A 전체 bot has no tile: it works as the operator, so its work is in the operator's lists, and Settings › 봇 lists it (operator decision 2026-11-22).
A bot's tile is the size of a device's and draws the bot's owl on its tile colour, both chosen from its name (`botLook` in `web/src/bots.ts`: one of seven owls and one of seven `--bot-*` colours), so the same bot looks the same on the rail, in Settings, in a menu and on its agents' marks, and never reads as a machine.
Since every tile is a bot in its own space, the tile marks no mode; its hint is `<name> · 봇 · 봇 공간`, with `봇 차례 N` while something waits on the bot.
Its one mark is a grey pill (`--muted-foreground`) with the number of what waits on the bot's answer, `9+` from 10, and no Needs You, app badge or notice of the operator's counts it (B39, B41).
A bot with nothing waiting has no mark; its tile opens its cell as follows.
Selecting an own-space bot's tile shows the tool's Overview as the center's page, never as a layer over the Workspace, and its cell in the sidebar ([Work an external tool keeps](agent-rows.md#work-an-external-tool-keeps)), with This Mac in front under it, so the center no longer keeps This Mac's agent panes as if nothing had changed (PRD hide-external-control D-54, B47) and a tool that leaves Act, and its tile with it, leaves the window on This Mac (B44).
The selected tile, a device's or a tool's, follows what the center shows: landing on a pane of a tool's agent by any path selects the tool's tile, and landing on any other pane selects that pane's device.
A device's tile takes the center back to that device's Workspace; from a tool's cell, to the Workspace as the core holds it unless the pane it focuses is the tool's, else to that device's pane the keyboard was in last that no tool keeps, else to the device's Overview, so the press never lands back on the tool's work.
Which cell a window shows is the window's own: another window and the phone keep theirs.
⌥⌘1-9 numbers the computer tiles only.

**Another computer's screen** (PRD device-connect-iroh D-37, B17, B20, B21, B47, B52, B63).
The computer tiles are one group before `+`: This Mac, each device, and each other computer running its own Hide that this one is paired with and opens, drawn alike and numbered together; no tile wears a crown, and in a build that connects Hides the Settings › Devices row of This Mac wears none either, since every computer runs a core of its own (D-80).
A paired computer's tile shows that computer's own Hide screen: the rail stays, and the rest of the window, from the rail's edge, is that computer's screen as its own window draws it, with no rail of its own, the keys typed there going to it; This Mac's tile, or any device's, brings this window's own screen back.
How the two connect (direct, Tailscale, relay) is said in the device's Settings row and `hide device list`, and on the screen's place only while a relayed screen is slow to open, below.
A screen that cannot show says why, in the place it would stand and in its tile's hint, each in its own words: `연결 안 됨` with `다시 닿으면 자동으로 열려요`, `멈춤`, `상대가 멈춤`, `이 컴퓨터 업데이트 필요` or `그 컴퓨터 업데이트 필요`, `허가 없음`, and `확인하는 중` while the pairing settles; the tile is dimmed with its `×` meanwhile, and the screen opens on its own once it can, asking again every 5 s while its computer reads as reachable.
While a screen that can show has not shown yet, its place draws the loading ring the product draws elsewhere, and here it stands still under reduced motion, then the computer's name as the states above draw it, then `화면을 여는 중…`; the moment the screen shows, all of it goes (operator decision 2026-11-27).
When it has not shown after 5 s (`SLOW_OPENING_MS`, `web/src/RemoteStage.tsx`) and that computer's connection is on the relay, one more line says `relay로 이어져 조금 걸릴 수 있어요`; a direct, Tailscale or SSH connection never gets it, nor any connection before 5 s, and a screen that leaves opening and comes back, or another computer chosen while one opens, counts the 5 s again; the opening lines are a status region, so a screen reader reads the relay line when it appears.
Which computer must update is said the same once either side asked the other to update; the place only says it and offers nothing to press, because the corner notice on that computer's own window carries the press (`지금 업데이트` or `업데이트 요청`), and no strip over the screen speaks of updates (operator review 2026-11-22).
That computer's screen names it as this window does: its title is the name this computer knows it by rather than its own `이 Mac`, and while its own operator chose no interface language it speaks this window's (`hideRemote.onViewer`).
It draws with this window's View menu choices too, the agent logos of its rows and tabs and the request and progress line of its panes, over the ones its own window chose, and draws no View menu of its own, so the View menu at the rail's foot changes what this screen draws, at once; nothing is written to that computer's core, whose own window keeps its own choices, and holding ⌥ peeks at the logos there as here (`web/src/drawnDisplay.ts`; operator decision 2026-11-25).
While this window's rail is hidden, that computer's screen, opened by ⌥⌘1-9, a work row or the Start panel, has no View menu on it: the choices are changed by showing the rail again or from this computer's own screen, whose sidebar footer then carries the View menu, and the ⌥ peek still works there (operator decision 2026-11-25).
Either side on an older build keeps the screen on its own choices and its own View menu: a desktop app here that sends no choices, or a Hide there whose page does not read them.
While the other computer's screen drops for a moment, it shows its own `다시 연결하는 중` and sends no keys.
Its connection lives only while its tile shows: another tile closes it, and coming back opens it at once, drawn from where it was.
What is chosen on that screen is looked at only while it shows: a pane picked there is read while its tile shows, and once another tile, a closed window or a lost connection ends the screen, that pane's next finished turn there stays 읽을 것 and notifies as any unseen turn does, until the tile shows it again ([status-model.md](../status-model.md#hide-owns-the-read-axis-at-pane-level); operator report 2026-11-27).
That screen is the operator on that computer as its own window would be ([ADR 0063](../adr/0063-a-paired-view-is-the-operator.md)): a View an agent there opened, in front of the tile while the tile holds the keyboard, is seen and its `볼 것` goes, and so is the tab in front of that computer's Desk's desk; while the keyboard is elsewhere, in this window's own sidebar, in another tile or in another app, or once the tile is left, the next one stays to look at (operator report 2026-11-29).
The tile holds the keyboard while this window is in front and the operator's keys go to that tile, to its screen or to a page it placed there, the rule its clipboard follows; the window being in front is not enough.
A tile just shown, or whose page loaded again, holds none until the operator clicks or types in it, and a tile without the keyboard draws no keyboard emphasis, as a window in the background draws none.
The same holds the other way on this computer: while its window shows another computer's screen, a pane picked on this computer, or on a device of it, is not looked at, so its finished turn stays 읽을 것 and this computer's tile on the rail carries it, and showing this computer's own screen or the device's tile again reads it at once; a device's tile in front does the same for a pane picked on this computer, which is read once This Mac's tile comes back; a click on that turn's notice shows this computer's screen again with the pane, or, for this computer's work that runs on a paired machine, that machine's tile on its page of the pane ([Device rail](#device-rail)); a window that only goes behind other apps still looks at what it shows, and an agent's notification still waits while a Hide window holds the keyboard ([status-model.md](../status-model.md#hide-owns-the-read-axis-at-pane-level)).
Anything this window draws over the screen's place (a menu, Settings, a dialog) moves the screen aside until it closes, since the screen is a view of its own over the window.
On that screen the other computer offers nothing that lets a machine or a tool into it: no sharing, no allowing a pairing, no pausing or removing a computer, no approving an external tool and no pairing a phone, and a request for one is refused to that screen alone; removing a phone works.
A browser tab has no way to draw another computer's screen, so a paired computer's tile there opens its row in Settings › Devices.
A browser display on that screen, an agent's there or one the operator opens, shows inside the screen as this window's own pages do, drawn by this window and loaded from that computer: its `localhost`, its LAN and its names are that computer's, never this one's ([BROWSER_DISPLAYS.md](../BROWSER_DISPLAYS.md#a-page-in-another-computers-screen)).
An HTML file an agent there opens from its checkout, or from one of that computer's devices, shows there too, with the stylesheets, scripts and images it names; another file of the checkout beside it, such as `.env`, stays out of reach, and the page signs in to nothing of the screen's.
A screen keeps four pages live; a fifth display the operator looks at takes the place of the hidden page looked at longest ago, and only four on screen at once leave a fifth saying `Too many pages are open in this screen`.
Its sign-ins are kept on this computer for that pairing alone, across restarts and pauses, apart from this window's own pages and every other computer's, are cleared when the pairing ends, and are never those of an earlier pairing of the same computer; what the operator signs in to there is as open to that computer as a sign-in made on it, and a file the operator picks or drops into such a page goes where the page sends it, through that computer.
Its toolbar has no Comment and offers Open in default browser only for a public address, which opens right after the operator's own press; that computer's local address ⌘-clicked there (Ctrl-clicked off macOS) opens as a page in that screen instead, and a download is refused, with nothing on screen.
Its popups open inside the screen's tile and only after a press in the page, and no page there raises a sheet on this window.
When this computer's app is older than that screen's page, the display says `Update Hide on this computer to open pages here.` with no button; a failure of that computer's side says which computer to update (an older Hide there that cannot show its files says so too), that the computer is not connected or paused, or that the page lives on another of its devices' `localhost`.
The count marks of a paired computer's tile come from the counts its core sends over the connection, which the letters work adds; until then its tile carries none.

A right-click on the rail offers `기기 목록 숨기기`.
While the rail is hidden the top row's device name becomes a `This Mac ⌄` menu that lists the devices (a check on the one in front), then, after a line, the bots in their own space with their owls and their grey number, `기기 추가…` and `기기 목록 표시`; while a bot's cell is in front the top row names the bot, `nightly 봇`.
The View menu of the desktop app carries `Toggle device rail` (`toggle_device_rail`, no default chord, bindable in Settings › Shortcuts like the sidebar switch); a browser tab uses the `This Mac ⌄` menu.
The hidden state is the core's `ui_state.device_rail_visible`, kept beside `left_sidebar_visible`, so it survives a restart.

A device's Workspace in front wears the device color, `--device-remote`: a band at the start of the top row's Workspace path with the server glyph and the device's name, truncated, and a border of the same color around its panes; this machine's Workspace has neither.
Which machine is a device is the window's to say (`awayDevice` in `web/src/screenMachine.ts`): on a window of a machine whose core runs elsewhere, its own Workspaces wear neither and the core's machine's wear both.

A machine whose core runs on another machine (ARCHITECTURE.md, A core on another machine) is a device on that core's rail like any other, named by its host name.
Its `다시 연결` is answered that the machine reconnects by itself, and removing it ends its connection until it attaches again; neither adds a state or a line of its own.
The window's own machine is always the first tile and the one named This Mac (`이 Mac`), the laptop glyph (`web/src/screenMachine.ts`, `windowFirst`); on a window of a machine whose core runs elsewhere, the core's machine follows it, named by the name the operator registered it under before the core moved to it, which the core keeps (`machine_label`, ARCHITECTURE.md, A core on another machine), and by the name its machine gives itself when it has none.
No tile wears a crown: every computer runs a core of its own, so where the core is marks nothing on the rail (PRD device-connect-iroh D-80); the tile of the machine that runs the core keeps `core 실행 중` in its hint.
A Hide this machine is paired with and opens has a tile too, after the devices: lettered from its name like a device, with no mark, and dimmed with the `×` while the two are not connected or the opening is paused (`openedMachines` in `web/src/pairing.ts`, B3).
A machine that is already a device of this core has only its device tile, so no machine shows twice, and a machine that only opens this one has no tile.
Pressing a paired machine's tile opens Settings › Devices, where its row is.

This PC's WSL distribution is a device like any other, one tile per distribution lettered from its name (`WSL Ubuntu` → `WU`) (PRD wsl-device B5, D-12, D-20).
Every surface that names it says after its name where it is, the core's machine as this window names it, and never `원격`: the tile's hint and accessible name (`WSL Ubuntu · 이 PC · Needs You 3`), the sidebar title's smaller word, which is `원격` for an SSH device, the Overview's device switch, ⌘K's device row, its surface while it shows no tab, and the line under its name in Settings › Devices, in place of its Linux platform (`WSL Ubuntu · 이 PC`) (`wslPlace` in `web/src/screenMachine.ts`).
Choosing its tile scopes the sidebar, 태스크, PR, Overview, the tile counts and the ⌥⌘ numbers to its own items by the rules above (B6), and a stopped distribution reads as any device that is not connected.

A window on a machine whose core runs elsewhere shows its core's state and takes its strip, in the place and size of the connection badge, when the core cannot draw it (W1 to W3, B16):

- while this machine updates its core to this app's build, `Mac mini의 core를 이 앱의 빌드로 바꾸는 중 · 에이전트는 계속 실행돼요`, with `…`;
- while the core cannot be reached, `! Mac mini의 core에 연결할 수 없어요 · 이전 대기 중`: the node dials again by itself, and once the core answers on this build the two machines are split into two Hides (PRD device-connect-iroh B45); a node no window started splits nothing and ends the line `다시 연결하는 중` (the `core_link` frame's `splits`);
- while the dial a window's `로그인` or retry started waits on the operator, that window alone shows `… Mac mini core에 로그인하는 중` with what ssh asks under it exactly as a device's row shows it (PRD system-ssh-device-link B33): ssh's own sentence and a masked field with `로그인` and `취소`, a server's fingerprint with `이 서버 믿고 연결` and `취소`, neither chosen, a page to confirm with `열기`, or `보안 키를 터치하세요`; another window shows the link connecting and cannot answer; the answer is cleared as it is sent; Cancel, five minutes on a question, a page or a key touch, or closing that window ends the attempt, before the first question or between two as well; one press asks at most one sign-in; a connect no window made (`hide connect`, a launch) and the dials Hide makes by itself never ask, and stop at the sign-in for the window's `로그인`;
- while the link stopped on what only the operator can fix, which nothing dials again until they act, the device row's three actions: a sign-in (`! Mac mini core에 연결하려면 로그인이 필요해요`, or `! Mac mini core가 로그인을 거절했어요`) with `로그인`, which dials again and may ask; a changed server key (`! Mac mini core의 서버 키가 바뀌었어요 · 터미널에서 확인해 주세요`) with `ssh mini` and Copy and no `다시 시도`, as on the device row, since a retry would meet the same key; a Hide an update replaced on disk (`! Hide가 실행된 뒤에 업데이트됐어요 · Hide를 종료하고 다시 열면 Mac mini core에 연결돼요`) with no action, since only Hide opened again can dial; and any other such failure (`! ssh로 Mac mini core에 연결하지 못했어요 · 터미널에서 ssh mini 명령으로 이유를 확인해 주세요`) with `다시 시도`;
- after the operator ended the link here, `! Mac mini core와 연결을 끊었어요` with `다시 연결` at its end, which links it again and is, with `다시 시도` (`로그인`) and an answer to what ssh asks, the only thing the window sends while it waits;
- otherwise the shell's own connecting state.

The window takes no input while its strip shows, and sends none of what was typed meanwhile once the core is back; the strip goes when the core's snapshot arrives.
Once the two machines are split, this machine's daemon runs its own core: the window's connection drops, its address loses the node's name (`addressForRole` in `web/src/ws.ts`) and it reconnects to that core as any window of a core's machine.
A split that did not happen leaves the window as it was, the node of its core, and Settings › Devices says why on the window's own row (below).

## Another machine's work on this computer

Web owner: `web/src/guestWork.ts`, `web/src/GuestWorkRows.tsx`, `web/src/GuestPaneScreen.tsx`.

A paired machine that may open this computer runs work here, and each pane of that work is listed in this computer's 프로젝트 list whether or not that machine is connected (PRD device-connect-iroh B10, B68).
The 태스크 list does not list it, in 상태별 or 프로젝트별: the work is that machine's, and it shows in that machine's own 태스크 list and notices (D-50, D-59, D-60; operator review 2026-11-23).
A pane started in a folder one of this computer's projects holds belongs to that project: it stands under the checkout row whose folder holds it (the longest such path), after that checkout's own rows, and at the project's end, inside it, when that checkout has no row: the project's row stands for its main checkout, the checkout waits under 정리할 것, or it is a Hide AI checkout the tree does not draw (`guestPlaces`).
A project whose every checkout waits under 정리할 것 draws no row of its own, and its heads stand in its place on the columns of the work outside every project.
It is hidden with its place: folding the project hides it, and so does the closed 다른 체크아웃 fold its checkout waits in (operator review 2026-11-25, replacing the earlier rule that no fold hides it).
A fold that hides such work shows nothing of it, no count and no mark, since the machine that asked for the work keeps its rows and notices and this computer rings nothing for it; only while the center shows one of those panes does the fold that hides it, the project's row, 다른 체크아웃 or the machine's folded head, draw as holding it, as it does for this computer's own checkout in front (`guestFoldInFront`, `guestHead`).
Each place draws one machine's panes together under one head: the machine's letters in the other-device colour (`MB`), drawn only, since the words beside them name the machine, `<machine>에서 시킨 일` and how many.
Its rows are not stepped in: their marks and logos stand on the column of the place's own rows (a checkout's agent rows, a folder's), and a tree rail runs down the glyph column on their left, where a tab's guide hangs, to tie them to the head (operator review 2026-11-25).
The head folds as the list's other folds do, a row with its chevron at the end that the pointer and the keyboard press; folded, it shows its count and nothing more.
The core keeps each fold by the machine and the folder of the place it stands in (`ui_state.folded_guest_work`, `guest_work_fold_toggle`; at most 256, and past that a fold whose machine or folder is no longer listed goes first, oldest first, then the oldest of the rest opens again), as it keeps the 다른 체크아웃 fold by the project's folder, so it holds across a restart.
Every other pane stands at the end of the list under the same head, worded the same (`MacBook에서 시킨 일`), with its head where the list's folds start and its rows on a folder's column.
The row is named as that machine names the work: its agent's label or else the name its tab was given, else for a plain terminal `터미널 · <branch>` with the branch its checkout stands on, and the folder's own name only when that machine told neither (or the pane's id on its machine when its node said no folder); it follows the name when it changes there.
It starts with the status mark that machine draws the work's row with, following it as it changes there, then its agent's logo while rows draw logos (the agent that machine says runs in it; a plain terminal, or a build that tells none, draws no logo), and names its machine only through the head above it and its accessible name; it carries no count or time.
A name, a branch and an agent told are kept while that machine is away; the mark is not, so a machine that is not connected, or a build that tells none (before marks), leaves the mark's slot empty, and a build before names keeps its rows' folder names.
Screen copy never calls that machine a guest: it is named, or its work is `<machine>에서 시킨 일`.
Pressing a row, or opening that work from the window of the machine that asked for it, which shows this computer's tile there on it (D-55), shows the pane in the center as the window's own page (`Screen` `guest`), since the pane is no tab of this core's, drawn as this computer's own pane is: a tab strip of that machine's work in the same place (the project, or the machine's own group) by the rows' names, a header with the status mark, the work's name (the folder as its hint), `· <project>`, and at its end the machine's letters and `<machine>에서 시킨 일` once, and its terminal.
The operator reads it, types into it, and it follows this window's size while this window is the one typing; this computer's tile is ringed.
Splitting, a new tab, renaming and starting an agent are drawn dimmed in its menu with `<machine>에서 할 수 있어요` under each, whether or not that machine is connected (D-74), and their shortcuts say the same line as a notice in place of acting.
`닫기…`, ⌘W and the pane-close shortcut ask first (`이 터미널을 닫을까요?`, with what ends and that the machine is told); confirming sends `guest_pane_close`, from this computer's window or from the screen another computer shows of it, since either already types into the pane (D-74), and the page waits for the answer.
The machine that started the work loses its tab of it with the pane: at once while it is connected, else when it connects again or its Hide starts anew, and never with a new shell in its place.
Once it ended, the page shows what stands in its place: the next tab of that work, else the one before it, else the project row it stood under, else this computer's Workspace, never the Overview (`afterGuestClose`).
A close that did not go keeps the page and says why in one corner line: `닫지 못했어요. 이 터미널은 이제 여기 없어요`, `닫지 못했어요. 연결이 끊겼어요. 다시 해 보세요`, `닫지 못했어요. 이 컴퓨터의 Hide는 여기서 닫을 수 없어요` (an older build of that computer), or `이 터미널을 닫지 못했어요. 다시 해 보세요`.
A pane that left the list while its page is open says `이 터미널은 끝났어요`.
A program's mouse reports are not sent to another machine's pane.

A connected machine this computer opens tells its own Needs You and Done, and those rows follow this computer's in the same sections of both sidebar lists, drawn as this computer's rows are: its mark, the agent's logo only while rows draw logos, the title and the time since it changed, and under them where it runs and why it waits, the sentence its own core chose or else the ask's own words (`권한 요청에서 멈춤`, `답을 기다림`) (D-50, B49).
They stand after this computer's rows, one machine's rows together, with no head of their own; each row is shown with its machine's mark: its second line ends with that machine's chip, the one another device's row in 내 차례 wears, after the place and the reason; a short line is shared in order, not by share: the reason keeps its words (up to three fifths), the place keeps what it can, and the chip takes only what is left, from its mark and a letter up to two fifths; the row's accessible name names the machine (`PeerWorkRows`, operator review 2026-11-23, replacing the per-machine head of 2026-11-22).
They show on this computer's own window only: another computer's screen of this one shows this computer's work and no one else's.
A section is drawn for them alone, and its count, in the 프로젝트 and the 태스크 list alike, includes them.
Pressing one opens that machine's tile on that work: its screen opens the work its core told by its pane (D-78, D-81), as that machine's notice of it does, also when the press brings that tile back from behind another, whose screen takes the pane once its connection has opened again (`takeComputerWork` in `web/src/computerWork.ts`), and in a window that draws no other computer's screen (a browser tab, an older desktop app) it selects the tile; rows of this computer's own work on another machine keep the outline chip and open in that machine's tile on its page of the pane, as every open of that work does (D-55, [Device rail](#device-rail)).
This computer rings nothing for another machine's rows, and they leave the list when that machine is no longer connected.

## Mobile companion

The default connection works the same way on macOS, Windows and Linux: enable Mobile, show the QR and scan it with the phone camera.
The phone and the computer are the only endpoints that can read their messages; Hide's relay cannot read the content it forwards.
No Hide account, login, payment or Tailscale setup appears in this connection flow.

The hosted phone app at `app.withhide.dev` and the advanced Tailscale app at `/m/` share every list, detail and command screen.
The hosted start page shows the paired-device list; choosing a device opens the bundle matching its phone protocol at `/p/<n>/`, and until it opens the page shows the blinking owl over the device name, `연결 중…` and 다른 기기 고르기 (`DeviceConnecting`, `web/src/mobile/HostList.tsx`).
With exactly one saved device that has not refused this phone, the start page skips the list and opens that device as if its row had been chosen, so the phone app opens on it at launch (`hostToOpen`, `web/src/mobile/hosts.ts`); two or more devices, or one marked 연결 해제됨, keep the list.
That device's own screen reaches the list through the header's device sheet and the Settings tab, which keep 기기 추가; the demo stays on the list and the first screen only.
Every way back to the list, 다른 기기 고르기 on the `연결 중…`, version and refusal screens and leaving the demo, lands on a list that does not open the device again: the start page's own `연결 중…` shows it in place, and the others open it at `/?list=1`; an address that names a device (a link or a notification tap), a pairing link, 기기 추가 (`/?add=1`) and a computer's own add page (`/?add=computer`) go where they did.
A QR opens the shared device-first page described below, with an escaped, wrapping device name, a short line about viewing and replying to agents, 연결, the encryption assurance and five-minute expiry guidance.
Its code leaves the address before connection and is never stored.
Expired and already-used codes retain the device's existing `code_expired` wording, and four paired phones retain the existing limit guidance.
An unsupported device uses the shared version guidance below, with the device name, labelled phone app and device protocol versions, and 다른 기기 고르기.

In the hosted app, the header's device chip opens the shared bottom sheet, titled 기기, where each saved device is one row of two lines: its name on one line, cut short when long, and under it the state's dot and word with, at the right, its 내 차례 and 작업 중 counts as two small numbers in the desktop's style (내 차례 in the hold colour, 작업 중 grey), or its last successful contact when offline.
Each row leads with the device's icon in a small rounded tile, a laptop for a paired computer; the device being viewed is outlined and its word is 지금 보는 중, with no extra line.
A device whose protocol differs from the open bundle shows a warning dot and both versions in its state's place, with no counts; selecting it asks the root loader for its matching bundle or update guidance.
Neither the root list nor a bundle's picker authenticates to an incompatible device to read its status.
Choosing another device replaces the page and closes the old connection; drafts and pending actions do not move between devices.
기기 추가, the sheet's last row, opens a choice first, titled 기기 추가 under a back arrow: `Hide가 있는 컴퓨터` (Mac · Windows · Linux, its QR scanned to connect it to this phone directly) with a chevron, and `SSH 서버`, which presses nothing and says it is added in the computer's Hide (설정 › 기기 › 기기 추가 › 컴퓨터) and then shows under that computer by itself, because a phone never reaches an SSH server on its own.
`Hide가 있는 컴퓨터` opens the add page, which is the first screen's title and three steps under a back arrow, the big `QR 스캔` button, and `QR 링크 붙여넣기 ›` as one small row under it that opens a link field and 연결 on one line in place, so the keyboard never covers 연결; its back returns to the choice, and the choice's back to the list, or to the first screen when no device is kept.
다시 연결 on a disconnected device and the demo's way to a real computer open the add page directly (`/?add=computer`), since what they add is known.
The start page has no computer to ask its language, so the choice and the add page speak the phone's own language choice, else the language the last computer this phone showed chose (kept in this browser as `hide.phone.macLanguage`, absent while that computer follows its system), else the phone's language: the same language the app spoke.
The browser holds at most sixteen devices: a full browser says so above `QR 스캔` before anything is scanned, and a new device is refused while a kept one can still reconnect; a failed storage write is reported inline.
기기 지우기 is a device row's menu, opened by a long press (or a right-click or the menu key), never a button on the row; it asks for confirmation before removing that browser's saved connection and its notification subscription; scanning a fresh QR connects it again.
A device that refused this phone's credential (`revoked`) stays listed as a dimmed row marked 연결 해제됨, with the one line 7일 동안 쓰지 않았거나 이 기기에서 해제했어요 and 다시 연결, which opens the QR scanner, and 기기 지우기 in its long-press menu.
The browser keeps that device's name and room but not the refused credential, opens no status check, reconnect or notification worker for it, and a link to it shows the revoked guidance without dialing; a fresh QR from the same device clears the mark.
When a relay device is unreachable, the list stays dimmed and the list, detail and start sheet say `<device>의 Hide가 꺼져 있거나 잠자고 있어요 · 다시 시도 중`, with no Tailscale wording.
The existing automatic reconnect resumes when the device answers.

The first hosted pairing offers the home-screen hint until dismissed, once per browser storage, and keeps the existing 알림 켜기 action, denied-permission line and Safari-tab installation line.
Each saved device owns its own notification subscription; tapping a notification selects that device and opens its agent even when another device was last shown, on 볼 것 while the agent has a View to look at, as its eye row does.
The hosted app asks for no account, login or payment and loads no external script or analytics.
The following Tailscale-specific address and transport guidance remains for the advanced direct connection; the list, conversation, reply, quick keys, start and wake behavior is common to both transports.

### Settings › Devices' phones

A phone is one more device: Settings has no page of its own for phones, and Settings › Devices lists them in a group `폰` after `다른 기기와 연결` (operator review 2026-11-23; `web/src/settings/PhoneRows.tsx`, the rules in `web/src/mobileSettings.ts`).
The group's head carries only the switch 폰에서 Hide 열기, off at first; the default method is Hide's Tokyo relay, without a login, account or payment step.
An upgraded setup that already used Tailscale keeps its method and paired phones until the operator changes it.
While off, no relay link or phone connection remains and retry cannot create one.
Each paired phone is one row drawn as a computer's is: its name, a line under it with when it was last seen while it is away, whether notifications are on or off, and the days left before the seven-day revoke once it has been away a day, one state (`● 연결됨` or `연결 안 됨`), and ⋯ with `이름 바꾸기`, `연결 정보…` and, after a line, `연결 해제…`.
The pairing record carries no system of the phone's own, so the row shows none; the name it paired with comes from what the phone said it is (`iPhone`, `Android`).
`이름 바꾸기` opens the devices' rename field: `저장` keeps the operator's name beside the one the phone paired with in this computer's phone records (`mobile_rename`, saved before any list shows it), every list and `hide phone list` show it, and an empty field gives the phone its own name back; `hide phone rename <phone> <name>` does the same from a terminal.
`연결 정보…` says the way it connects, when it was last seen, its notifications and, once renamed, the name it paired with; `연결 해제…` asks `<name> 연결을 해제할까요?` with `바로 끊겨요. 다시 쓰려면 QR을 새로 찍어야 해요.` and `연결 해제`, which closes that phone at once.
With no phone the group says `연결한 폰이 없어요. + 기기 추가에서 폰을 고르세요.`.
One row at the group's foot, `폰 연결 방식`, names the method (`Hide 중계 (도쿄)` or `Tailscale로 직접 연결`) and opens a window with the relay's one connection row (연결 중…, 연결됨 · Hide 중계 (도쿄), 중계에 닿지 않아요 · 다시 시도 중 with 지금 다시, 이 Hide가 너무 오래됐어요 with 업데이트, or the relay's capacity refusal reason) over the note that only the phone and this device can read the contents, and under 고급 Tailscale로 직접 연결.
Only while 폰에서 Hide 열기 is on (or a removal is still owed) and the method is down or refused does one line over the phone rows say why, with 지금 다시 or 업데이트 where they help (`phoneProblem`); a relay still connecting, or one that works, says nothing there.
A removed Tailscale CLI cannot block relay pairing; its unfinished cleanup is that line while the connected relay's QR remains available.
The update action opens Settings > About; failures stay in that line without a banner or popup.
Opening the page makes no code and voids none.
Add device › 폰 opens the QR window: it turns 폰에서 Hide 열기 on when it is off, shows the method's connection row or Tailscale's failing steps until the way is ready, then makes one code and shows the QR, 폰으로 스캔하세요, app.withhide.dev and the code's m:ss countdown; on the relay two lines say how each phone scans it: `iPhone: App Store에서 Hide 앱을 받아 ‘QR 스캔’을 누르세요.` with an App Store link that opens outside Hide, and `다른 폰: 카메라로 스캔하고 열리는 페이지에서 ‘연결’을 누르세요.` with Add to Home Screen after it (Tailscale keeps its one line); an expired code offers QR 보기 for a fresh one, a phone that pairs closes the window, and closing it takes the code with it.
Pairing spends the five-minute code; a fifth phone is refused on the phone with the limit.

Switching Tailscale로 직접 연결 selects that method and closes the previous method's phone connections.
Only the selected method's phones appear and count toward its four-phone limit; switching back restores its previous phones.
Tailscale's checks, troubleshooting links and owned-serve failures stay in the 폰 연결 방식 window and the QR window, and the first failing step is the line over the phone rows.
Tailscale runs on the core's machine, so its failing steps name that machine.
The page rechecks Tailscale every three seconds while open; passed checks collapse to Tailscale is ready.
A foreign HTTPS entry or Funnel is refused; a failed removal remains visible until cleanup finishes, including after switch-off.
The phone pause switch is on Settings > Notifications, and its choice survives a restart.
A phone is told only when an agent waits on the operator’s answer, a question, an approval or a block, never when it finishes (status-model.md, Phone notices).
On a screen another machine shows of this one, the group says in one muted line that turning phones on or off and pairing a phone happen on that machine, then shows the reason line when there is one and the phones, each ⋯ with `연결 해제…` alone, and no switch, method row, rename or QR: a phone pairs only from this machine's own window or its terminal, hided sends that screen no code, and it refuses that screen's switch, method and rename, the first two of which would end a code shown at this machine (PRD device-connect-iroh D-53, D-70).
A computer with no window pairs a phone from its terminal with `hide phone pair`, which turns phones on when they are off, draws the same QR in the terminal and says which phone connected, every line and every refusal (a window too small for the QR, a run inside Hide's panes) one sentence in the operator's interface language; `hide phone list`, `hide phone rename <phone> <name>` and `hide phone remove <phone>` are this group's list, 이름 바꾸기 and 연결 해제 ([INSTALL.md](../INSTALL.md#connect-your-phone)).
When a new phone pairs, each phone already paired with this computer is told once, 새 폰이 연결됐어요 under the computer's name with the new phone's, whether or not the computer is in use, so a pairing the operator did not make is seen.
Each connected computer that may open this one is told once too: its window shows a notification titled 새 폰이 연결됐어요 with this computer's name and the phone's, whichever of its notification switches is on, even over a focused Hide window, and clicking it selects this computer's tile.

### Settings > Bots

Bots (봇) is a page of Settings' machine group, after Mobile, drawn from the core's `access` section (`web/src/settings/ExternalToolsTab.tsx`, `web/src/externalTools.ts`).
A bot is an AI or a program outside Hide's panes that works in Hide under a name, and this page is the only place one is made or approved: a bot waiting or a request never reaches 내 차례, a badge, a notice or the phone, and no `hide` command makes, approves, refuses, changes or disconnects a bot.
Every bot runs on the core's machine, so each line names that machine the way Settings names it.
Each bot is drawn as its owl on its tile colour, the same as its rail tile; a 전체 bot's owl wears a small lime square with a person in its lower corner, and a bot in its own space none.
Making a bot and the bots waiting for their AI are this machine's own window's alone: another machine's view of this one and the phone list the connected bots and make none.

봇 만들기, a secondary button at the head of 연결된 봇, opens the make dialog: the name the AI will use in Hide (영문·숫자·`. _ -`, 64자까지) with the owl it gets drawn beside the field as it is typed, and the two modes with one line each, 봇 공간 · 봇이 띄운 일은 봇 칸에 따로 모이고, 확인할 것도 봇이 받아요. 내 작업은 못 건드려요 and 전체 · 봇이 띄운 일도 내 목록에 들어오고, 확인할 것은 나에게 와요. 내 작업도 다룰 수 있어요, with 봇 공간 chosen, the narrower.
만들기 is off until the name is one the core takes; a name the core refuses says why under the field (같은 이름의 봇이 이미 있어요, the 16 bots full, four bots already waiting).
The core answers with the bot and a one-time code, and the dialog gives way to the sentence for the AI that will use it, `Hide의 <name> 봇으로 일해 주세요. <machine>에서 \`hide access join <code>\` 명령을 실행하고, 연결되면 \`hide guide\`의 Bots 부분을 읽고 그대로 따라 주세요.`, where the machine is the core's by its own name, never This Mac, since the reader is on another machine's screen; 복사 copies it, and the note says 코드는 10분 안에 한 번만 쓸 수 있어요.
The sentence closes on its own once its bot no longer waits: joined, taken back, or gone with a restart.

연결 기다리는 봇 (with its count) lists the bots made here whose AI has not joined yet, at most four: the owl dimmed, the name with its mode as a pill, and `n분 남음` from the code's expiry; 문장 복사 reads the live code again from the core and copies the sentence, and 취소 takes the bot back.
A bot whose code ran out keeps its row and its name, holds none of the 16 places, and says 코드 만료 with 새 코드, which opens the sentence with a new code and ten more minutes.
The bot moves to 연결된 봇 when its AI runs `hide access join` with the code; the codes live in the daemon's memory only, so a restart drops the bots still waiting.

승인 대기 (with its count) lists the requests a program put up itself with `hide access request --name <name>`, one row per request: the owl the bot will get and the name it asked under, then the machine, the program that asked (or 알 수 없는 프로그램 when the system did not say) and when it asked.
Under them the same two modes, with 봇 공간 chosen; the approve button names the choice, 봇 공간으로 승인 or 전체로 승인, a secondary button beside 거절; the core's answer takes the request out of the group, and an approved one appears in the list below.

연결된 봇 · n / 16 lists the approved bots in the order they were approved.
Each row shows the owl, the bot's name with its mode as a pill (봇 공간 or 전체), and one line, its machine, its last use (moved at most once a minute) and `에이전트 N · 미션 N`, each piece kept whole when the line wraps; 모드 바꾸기, a menu of the two modes whose other one changes the mode from the bot's next command; and 끊기, which disconnects at once with no confirmation.
A bot in its own space that started agents or missions also says 끊으면 이 봇이 하던 일은 내 것이 돼요 under its line; a 전체 bot's work is already the operator's, so it does not.
With no bot connected the list holds 연결된 봇이 없어요 alone.

A row opens nothing: the counts are the whole of what it says about the bot's work, which the operator finds in the bot's cell on the device rail, by ⌘K and by the pane head's bot name (operator decision 2026-11-14).
The gallery draws the page from invented bots at `?scene=external-tools&state=pending|connected|invites|empty`, where making a bot answers with an invented code, and the rail's bot tiles alone at `state=rail`.

### Phone demo mode

Web owner: `web/src/mobile/demoSocket.ts` (the sample host), `demoData.ts` (its content), `Demo.tsx` (the marks and the host sheet's panel), `connection.ts` (`startDemo`, `leaveDemo`), `loader.tsx` (the entry); test owners: `web/src/mobile/demo.test.ts`, `web/src/mobile/demoScreens.test.tsx`.

A person with no computer running Hide can look around every screen of the phone app with sample data.
The start page that lists the paired devices ends with `체험해 보기` and one line under it, `샘플 데이터로 둘러보세요. 컴퓨터가 없어도 돼요.`; one tap opens the hosted phone at `/p/<protocol>/?demo=1`.
The entry is a plain row of the page, not a hidden switch, and it is there whether or not a device is paired.
Only the hosted phone takes `?demo`; the page the desktop serves at `/m/` does not.
The sample host is a socket the phone's connection opens in place of the relay's, so the store and every screen read the frames a real host sends and no screen branches on it.
It sends the lists, a conversation per agent, 볼 것 and the content of its Views, the start sheet's catalog and a card per pull request, and answers each request the way a Mac would, a moment later.
The list shows 내 차례, 끝남, 다시 볼 것 (one starred task), 작업 중 and 확인함 in the core's order with a parent's children under it and a folded `더 보기`, the first agent as the release mission's Conductor with its chip, and a working agent with its pull request's mark; an agent's detail shows its conversation, and a reply gets a sample answer in the same conversation.
The start sheet and the pull request's `맡기기` sheet add a sample row to 작업 중, which opens as a started agent's detail does; an answer to the mission's decision clears it, and `머지` takes the pull request off the list.
볼 것 holds one HTML page, drawn in the sandboxed frame, and one image.
An agent's 터미널 shows a sample pane in the terminal's colours: the request, the file it read and changed with the diff, the command it ran with its output, and its question or that it is still at work; the agent's own words follow the phone's language, and file names, commands and their output are code text.
The release mission's steps wait on each other, two side by side and two not begun after them, so its page shows the rail.
The sample agents are of a kind Hide has no adapter for, and no step names a worker, so a sample screen draws the neutral terminal mark and no vendor's name or logo (a store screenshot of the demo shows no other company's mark); the start sheet's agent word and list, which name the agents the phone can start with their marks, are the one place a product name or mark appears.
The sample text is the app's own and is worded in all four languages (`web/src/i18n/resources/mobileDemo.ts`), and it is worded again when the phone's language changes; pull request titles, branches and file names are code text and stay as written.
The demo opens no WebSocket and makes no request, so it works offline once the page is loaded; a first visit on the web with no network cannot load the page, while the iOS app carries it.
It writes no host entry, credential or notification subscription, offers no notification row, and a visit leaves only the phone's own language and theme choice, which the demo shares with the real app.
A visit adds at most 10 sample agents and 40 sentences to one conversation; past that the start sheet or the reply bar shows its ordinary failure line.
A slim bar, `체험 중 · 샘플 데이터` with `체험 끝내기`, sits over every screen of a demo.
`샘플` marks the host's name in the list's header, and the host sheet holds only the sample host, a note that nothing goes to a computer and nothing from the demo is kept, `내 컴퓨터 연결하기` and `체험 끝내기`.
`내 컴퓨터 연결하기` opens the real QR scan and paste page (`/?add=1`, with the camera permission), and `체험 끝내기` opens the start page, which has no trace of the visit.
