# Web workspace, notices and the right lane

- Code: `web/src/WorkspaceScreen.tsx`, `web/src/workspace.ts`, `web/src/TitleRow.tsx`, `web/src/ui.ts`, `web/src/computers.ts`, `web/src/Overlays.tsx`, `web/src/ConnectionNotice.tsx`, `web/src/connection.ts`, `web/src/RenderBoundary.tsx`, `web/src/LaneDivider.tsx`, `web/src/laneCalls.ts`, `web/src/DeskPaneList.tsx`, `web/src/components/desk/list-head.tsx`, `web/src/explorerOpened.ts`, `web/src/paneList.ts`, `desktop/src/main/windowChrome.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Web Workspace

The web shell's Workspace screen follows the approved S6 proposal, its View areas follow the approved boards of PRD S7, and its body follows PRD right-lane: Agent Views, one lane on the right over or beside them, and a tool rail, every control sitting once, on the container it changes.
Web owner: `web/src/WorkspaceScreen.tsx`, `web/src/workspace.ts`, `web/src/LaneDivider.tsx`, `web/src/TreeButton.tsx`, `web/src/laneCalls.ts`, `web/src/ViewAreas.tsx`, `web/src/Tools.tsx`, `web/src/viewLayout.ts`, `web/src/viewDrag.ts`, `web/src/viewFocus.ts`.

The Workspace's path and icons sit in the center of the window's top row (see [The window's top row](#the-windows-top-row)); there is no toolbar row under it.
The path is `project / checkout`, where the project opens that project's panel on the Overview's Projects (PRD sidebar-task-lens B41), led by the device's colored band when the Workspace is not this Mac's.
After the path, a Git checkout shows a small neutral FileDiff and the whole checkout's uncommitted tracked/untracked status-record count; zero is hidden, and a rename can count as two records because rename folding is disabled.
Clicking the count opens Changes idempotently and leaves terminal keyboard ownership in place; its tooltip explains the count, while a conflict, loading, unavailable or stale read has a distinct small mark and never claims a clean tree.
Upstream differences use ↑/↓ counts against the tracking branch, with zero counts drawn as a quiet compare mark and no-upstream/gone distinct; the counts compare with the remote as Hide last fetched it (PRD git-freshness D-01, D-02).
Hide fetches every registered repository with an `origin` in the background on the machine that holds it, a connected device's with that device's credentials: the one in front at most once a minute and again when the window comes forward after a minute, every other one at most every five minutes, one fetch per machine at a time, and none while no window is attached.
The fetch is `git fetch --prune --no-tags --no-recurse-submodules origin` without `FETCH_HEAD` and with automatic gc and maintenance off, so it moves only remote-tracking refs and never a branch, the index, a file or a submodule: of `origin`'s configured refspecs only those that write under `refs/remotes/origin/` are passed, with `--refmap=` so no other one applies, and a repository whose refspecs write only elsewhere (a mirror into its own branches) is not fetched at all, and it never opens a terminal prompt, askpass, keychain or Credential Manager window; Git before 2.29 cannot leave `FETCH_HEAD` alone, so there the fetch writes it.
A ref lock left by the operator's own Git skips that turn; a lock still held on the third fetch in a row, or two refs that cannot both exist, is a failure like any other.
The detail opens even at 0/0 and names the tracking ref and when the remote was last checked (`N분 전 확인`), or `아직 확인 안 함` before Hide's first successful fetch.
A failed fetch keeps the last counts dimmed and says since when they are old; a credential or network failure waits for the window to come forward, any other failure retries after 1, 2, 5 and then 15 minutes, and the failure goes to the diagnostic log once.
With the background fetch turned off in Project settings the project is not fetched and the detail shows the last `FETCH_HEAD` time, the operator's own fetch.
`hide-core/src/runtime/fetch.rs` owns the schedule, `hide-core/src/fetch.rs` runs it, and `hide-host/src/worktrees.rs` (`fetch_remote`) is the node's fetch.
Only the ↑ arrow uses the existing success green and only the ↓ arrow uses warning orange; both counts and the file count remain neutral, including when the branch is ahead and behind at once.
While the branch has commits to receive and none to send, the detail ends with `받기`, which moves the branch and its files to the tracking branch as Hide last fetched it, on the machine that holds the checkout: fast-forward only, with no fetch, merge commit, rebase or push, and only from the HEAD the detail showed.
While it runs the button reads `받는 중` and stays until the Git read shows the new HEAD (once the node has moved it, a failed Git read ends the wait too); then the counts are what changed, and no message says it worked.
When uncommitted, untracked or ignored files would be overwritten, nothing moves and the detail says `커밋 안 한 파일 N개가 겹쳐서 못 받았어요` with `다시 받기`; a checkout partway through a merge, rebase, cherry-pick or revert says `진행 중인 머지나 리베이스를 먼저 끝내야 받을 수 있어요`; any other failure says `받지 못했어요` with the same button, and its reason goes to the diagnostic log.
When the branch also has commits to send, the detail has no button and says `양쪽에 커밋이 있어 직접 합쳐야 해요`, because choosing between a merge and a rebase is the operator's.
A failing fetch leaves the button, which then takes the tracking branch as last received.
`hide-core/src/runtime/checkout_git.rs` owns the run, and `hide-host/src/branch_merge.rs` (`catch_up`) is the node's fast-forward.
At the right, the current HEAD's subject and relative age open a compact history popover directly below that trigger, with up to five newest commits from the captured HEAD; no commit is invented for an unborn branch.
Above them, dimmed and marked `들어올 커밋`, sit up to five of the tracking branch's commits not yet in HEAD, with `+N개 더` when more are behind; while the fetch fails they are the ones last received and the list says since when.
A local commit no remote has is marked `푸시하지 않음` when `origin` is on GitHub.
When Git cannot say in time which commits a remote holds, or the upstream was pruned during the read, the header keeps its other facts, lists no incoming commit, and no commit opens a page; the reason goes to the diagnostic log once.
A commit GitHub can show, one some remote already has or an incoming one, opens its GitHub commit page in the Browser View from its subject; a commit only this checkout has does not.
Each compact item has its subject on the first line and short SHA and relative time on the second, with the exact local time available on the timestamp.
Its associated CI result sits at the right of that second line; commits with no CI omit the result.
The adjacent CI mark describes only that exact SHA, using GitHub's aggregate statusCheckRollup even on main without a PR, and distinguishes passing, pending, failed, none, unknown and unavailable.
The header's Git read, each CI result and the remote check share one observed shape (PRD git-freshness D-09, `hide-core/src/observed.rs`): the last value read stays, with when it was read and whether it is fresh, stale or behind a failed read.
A CI read that fails, or ages past 90 seconds, keeps each commit's last result dimmed, not openable, with `GitHub 읽기 실패 · N분 전 기준` or `N분 전 기준` in its hint (B22); a commit GitHub never answered for reads unavailable.
A Git read that fails keeps the ↑/↓ counts dimmed with `Git 읽기 실패 · N분 전 기준` instead of hiding them.
Its trigger opens the same history below itself, with initial focus on the content so no CI hint covers the first item; Tab reaches the CI links and their read-time hints.
Each CI result opens only the provider-returned URL validated against that repository and exact commit in the existing Browser View.
An outside click closes the history and keeps the clicked destination's focus; Escape closes it and returns focus to its trigger.
CI describes committed changes only, and a provider error or unknown aggregate never becomes success.
Changing device, checkout, connection or HEAD fences old results; the front checkout's file status refreshes independently of the Changes lane and stale data is labelled.
On narrow widths the relative age disappears before the subject, then the subject contracts to the commit icon, preserving the path, count and trailing tools; details remain keyboard reachable and Escape returns to their triggers.
Compact commit and CI buttons keep their own icon and text footprint even when the open sidebar leaves less space than the window width; they never overflow into Overview or Open server.
When the shell disconnects, retained upstream claims disappear until the connection is live again, and a conflict count's accessible name identifies the total changed records before the conflicted subset.
Ordinary folders carry no Git header.
Web owners: `WorkspaceTitleBar` in `web/src/WorkspaceScreen.tsx` and `web/src/CheckoutGitHeader.tsx`; core owner: `hide-core/src/runtime/checkout_git.rs`, read by `hide-core/src/checkout_git.rs` on the existing Changes pump.
Its right end holds two tool icons, in this order: Overview and `Open server`; the lane's tools are on the rail (see The right lane).
`Open server` (a globe): one known listener opens directly as a page among the lane's documents, and multiple listeners open a compact keyboard picker.
Its accessible name carries how many listeners are known (`Open server, 2 running`), so a screen reader tells a globe that opens a page at once from one that opens the picker; while the count is unknown (a remote Workspace, no connection, a discovery that is still reading or failed) the name is `Open server`, and the tooltip always says `Open server`.
A Workspace of the machine the window runs on counts as local when that machine's core runs on another machine: the core reads that machine's listeners through its link, and its server opens in that window.
The picker shows each real bind address and port, preserves IPv4/IPv6 scope, and supports arrows, Home, End, Enter and Escape.
An empty, loading, disconnected, failed or stale catalog gives small feedback in the same popover; a remote Workspace explicitly has no local discovery.
Discovery never starts or stops a server, and an opened page retains the Browser View’s own connection failure and recovery controls.
Hovering or focusing an icon shows its name in a tooltip; `Open server` has no chord.
A right-click or the menu key on the path offers Show or Hide right lane and Copy Workspace path.
An empty Agent group or draft offers an agent start, and under it a quiet `Start with terminal` in words.
An area showing a delegated child still draws that tab's canvas even though the tab stays off the ordinary strip, so choosing the child from the sidebar opens its pane rather than an empty start surface.

### The window's top row

Web owner: `web/src/TitleRow.tsx`, `web/src/windowChrome.ts`, `WorkspaceTitle` in `web/src/WorkspaceScreen.tsx`; desktop owner: `desktop/src/main/windowChrome.ts`, `desktop/src/main/host.ts`, `desktop/src/main/remoteScreens.ts`, `desktop/static/status.html` (PRD sidebar-titlebar-refresh D-15 to D-18).

The macOS desktop app has no system title bar and no `hide` title: the window's first row, 32 high in the sidebar's fill over a hairline, is where macOS's title bar and the Workspace toolbar were, and the traffic lights sit in it, centered on its height.
It opens with the sidebar's switch, the panel icon, which shows or hides the left sidebar as its chord does and names the chord in its tooltip (`사이드바 숨기기 ⌘B`, `사이드바 보기 ⌘B`); it stands at the same place whether the sidebar shows or not, so a hidden sidebar is one press away and a second press puts it back; like the chord, a click leaves the keyboard where it was, in a terminal above all, and Tab still reaches the switch.
Over the rail and the sidebar, after the switch, it names the device in front, `This Mac` or the device's name, as the sidebar's top line did, with the `This Mac ⌄` menu while the rail is hidden; while another computer's screen is in front it names that computer, by the one name its tile, the stage, its Settings row and its own page give it (`computerName` in `web/src/computers.ts`: the device the core made of it, whose name a switched device keeps as the operator chose it, else its pairing's), and carries nothing over the center (with-hide/hide#3081); its right edge is the sidebar's edge, so the divider runs from the window's top.
While that computer's view is drawn, this row keeps only its drag strip, with no switch or name in a normal window or in full screen; `drawnComputer` in `web/src/computers.ts` reads the stage's native-screen load report and placement, each kept once in the window's UI store.
Over the center it carries the Workspace's path and icons while a Workspace is in front, and nothing on any other screen (Overview, a device that is not connected), whose own header stays under it as before.
The switch's glyph starts a step after the traffic lights' space, where the device name used to; with the sidebar hidden the path follows the switch, and full screen, where macOS removes the lights, gives the space back so the row starts at its own inset.
Another computer's screen draws its own top row in a view that starts after this window's rail, so the traffic lights cover only part of its left end; the window that shows it says how much, `--size-traffic-light-inset` less the view's left edge, none in full screen or on Windows and Linux (`buttonsCover` in `desktop/src/main/windowChrome.ts`, sent with what the window calls that machine, `RemoteScreens.sendViewer`), and that page starts its switch a step past it (`useButtonsCover` in `web/src/windowChrome.ts`), where This Mac's starts; the window says it again when the view's left edge or full screen changes it, and a page told nothing (a desktop app of an earlier build) starts at its own inset, as a page that does not know the width ignores it.
Dragging any empty part of the row moves the window and a double-click does what macOS's "Double-click a window's title bar" setting says; the switch, the path, the icons and the device menu take a press instead of a drag.
The desktop page's connecting and failure states keep a drag strip of the same height, so no screen draws under the traffic lights.
Nothing stands between the row and the screen: what the window waits on is said in its lower right corner with every other notice ([While the core does not answer](#while-the-core-does-not-answer)).
Windows, Linux and a browser tab keep their own window frame and draw the same row with no traffic-light space.

### Notices

Web owner: `web/src/components/ui/toast.tsx` (`Toast`, `ToastStack`), `web/src/ui.ts` (`notices`), `web/src/Overlays.tsx` (`NoticeToasts`), `web/src/noticeFloor.ts`, `web/src/App.tsx`.

A notice the operator can act on stands in the window's lower right corner over the screen, the newest nearest the corner, and the screen under it never moves to make room.
An input box a screen keeps at the window's foot is never covered: while Desk's input boxes, or an ended session's `이어서 하기` in a box's place, are drawn, the corner stands above the highest of them, and it comes back down when they go (`useNoticeFloor`).
A sleeping session's card stands in the middle of its conversation, clear of the window's foot, so it holds no floor.
It is one of two levels.
An info notice tells the operator something that already happened (a page that did not open, a move to a related pane that did not happen, with its Retry when the core says it can be retried, a command a device that is not connected did not take, a View action refused) on the popover surface with a plain line, and leaves 10 seconds after it appears, counted down by a thin bar along its foot that shrinks to nothing as it goes; the pointer or the keyboard inside it holds the count, which goes on from where it stopped once they leave, and with reduced motion the bar stands still while the notice still leaves on time.
An important notice waits for the operator: it carries an action (check the status, Don't save, retry a close, review drafts) or a state that lasts (typed input lost, an agent Reopen ended and could not start again, a saved state Hide could not read and set aside as it started, agents waiting for room, a worktree removal that failed, an agent that did not start), is drawn with the warning colour's border and mark, and stays until it is dismissed or its cause clears.
The corner holds at most three of the shell's own notices: past that the oldest info notice leaves first, and the oldest of any when every older one is important; the same notice raised again replaces the one shown and comes back newest.
The agent close notice, the draft recovery line and a Workspace's agent start notice stand in the same corner and stay while their state does; an agent that is still starting is drawn at the info level and leaves when it has started.
Every notice the shell raises leaves when the device in front changes, as before.

### While the core does not answer

Web owner: `web/src/ConnectionNotice.tsx`, `web/src/connection.ts` (`connectionNote`, `noteShown`), the clock in `web/src/ws.ts` (`awayClock` of `web/src/mobile/link.ts`).

A window whose connection to its core is down keeps its last screen where it stands and says so in the corner, over the other notices, never in a line that moves the screen (operator decision 2026-12-29, replacing the badge under the top row).

- What ends by itself is said only once it lasted five seconds, the phone's own wait ([A lost connection](devices/phone.md#a-lost-connection)): `다시 연결하는 중` beside a turning ring over `연결되면 저절로 사라져요`, on another computer's screen with the name the showing window gives it, `Mac mini에 다시 연결하는 중`. Going to another computer's tile opens its connection anew each time, so an ordinary switch shows nothing; a tile that was left counts from when it shows again.
- A key typed or pasted into a terminal meanwhile is not queued, so the first one brings the notice at once with `방금 친 글자는 전달되지 않았어요` under it, and that line stays as an info notice for its ten seconds once the connection is back. No other dropped press says anything.
- What only the operator can settle, such as a sign-in on a window whose core is elsewhere ([Device rail](devices/rail.md#device-rail)), is said at once as an important notice with its action, and stays until it is settled.
- `연결 끊김 - hide 명령을 다시 실행하세요` waits the five seconds too, as an important notice, since the desktop app attaches to the next daemon by itself.

It has no `✕` while the connection is down.
A web page under it gives way to its still, as under a menu ([Overlays](../browser-displays/page-behavior.md#overlays)), since nothing else says why the window does not answer.

### A part that cannot be drawn

Web owner: `web/src/RenderBoundary.tsx`, `web/src/App.tsx`.

A part of the window that fails to draw takes no other part with it: the top row, each window-wide notice, the sidebar, the screen in the center, each overlay and the browser displays' bridge fail on their own, and the page keeps its connection to the core.
The sidebar, at its own width, and the center screen show one quiet line in their place, `이 영역을 표시하지 못했어요. 다음에 바뀔 때 다시 표시해요.`; the top row keeps an empty strip of its height the window is dragged from, and a notice, an overlay or the bridge that fails is left out.
A part is drawn again on the next change to the core's snapshot or to the page's own state, a new diagnostic not counted, and nothing listens for that change while every part draws.
The failure is a diagnostic naming the part and the error, once per error until the part draws again; there is no banner.
Only when the window's frame itself cannot draw does the line take the whole window, under the drag strip.

### The right lane

The Workspace body, under the top row, is Agent Views (the Agent area), one right lane, and the tool rail, 48px wide, at the window's right edge.
The lane has two columns (PRD lane-two-columns B1): the viewing column on the agents' side, which holds the front Agent tab's desk (its View areas, cards among their tabs) with its list column at its left, the file tree there while it is on, and the tool column beside the rail, which holds one tool; both, or one alone, are drawn, and with neither the lane is closed.
The layout reads `terminal | [file tree | viewer] | tool column`: the file tree is the viewing column's list column, no tool of the tool column, so the Project, Memory or Changes can stand at the right while the tree is open at the left (operator decision 2026-12-12, mission-152, Hide Bot thread 105).
The rail's top is the viewing column's: the desk's button (the documents' file icon), which draws no number: the tabs on the front Agent tab's desk, shown or folded, are given as its accessible description and at the end of its hint, whose scope is that tab (`Documents · <tab> · N views open`), so it is read neither as one pane's `N views` nor as the checkout's (PRD lane-desk-pair-view D-29, D-35, B14; operator decision 2026-11-25, which took the badge away); an agent's View waiting in its pane's list is not counted, and with an empty desk the button is off, still answering a hover or the keyboard with its hint `No open document` (B2).
Below a short rule the rail lists the tools, Project, Memory, the file tree's folder and Changes from the top, the Project's before the checkout's, each an icon alone (a briefcase, a brain, an open folder, a file diff) whose name, scope and chord are its hint on hover (`Project · herdr-ide`, `Memory · herdr-ide`, `파일 · herdr-ide  ⇧⌘E`, `Changes · settings-ui  ⇧⌘G`) and whose name is its accessible name (B3; PRD lane-two-columns B25).
There is no Work tool, no Files tool and no PRs tool: the Sessions list is the sidebar's 태스크 list, the pull requests live in Overview's PR tab, and what Files held is split between the documents and the file tree (D-03; mission-170).
Memory is a tool of its own beside the Project tool, not a tab inside it, so what waits on the operator now and what Memory asks to be tidied each have their own icon and number (operator decision 2026-10-23, replacing PRD lane-two-columns D-20).
A second short rule between Memory and the file tree's folder marks where the Project's tools end and the checkout's begin (PRD work-tab-pr-lens D-37); it is derived from each icon's scope, so an icon of the other scope moves it.
A rail button is drawn pressed, with a primary bar at the rail's edge, while its column shows it: a tool icon while the tool column shows that tool, the folder while the viewing column's list column shows the file tree, the documents button while the viewing column draws the desk.
Pressing a tool icon opens the tool column on that tool, or swaps the tool it shows; pressing the pressed one closes the tool column, and the viewing column stays (B14).
The rail's folder is the file tree's, the same state as the list column head's folder and ⇧⌘E: pressed, it turns the viewing column's list column into the tree, the desk beside it, and pressed again it takes the tree away, the tool column left as it is either way, so the two folders are always pressed together (mission-152).
A closed lane that a tool icon, an open, a reveal or a card opens shows that one column alone, the other closed, whatever the lane held when ⌘E closed it; only ⌘E brings back both columns (operator decision 2026-10-23, replacing the mockup's reopen of the other column).
Pressing the documents button brings the desk to the front of the viewing column with the keyboard on its active area's front tab, so a click or Tab enters the document and Escape closes the lane; pressed while it is in front, it folds the viewing column, and pressing it again brings the same desk back (B11, B30).
Its hint counts the tabs on the front Agent tab's desk, and there is no 보기 button (PRD lane-desk-pair-view D-29, B14).
The Project icon is a briefcase and the file tree's an open folder, so neither repeats the Overview's dashboard mark or the other's folder.
The Project icon carries a gray number counting its project's 흘린 것, no number at 0, its hint ending in it, such as `흘린 것 2` (PRD project-panel-results, the operator's choice of 2026-10-31).
The Hide AI icon carries the same gray number, the sum of its Memory and 제안 tabs' numbers (see Hide AI: the Hide AI tool), none at 0 or while Hide AI is off, its hint ending in `메모리 1 · 제안 3`.
The warning colour is the operator's 내 차례 alone, so these two numbers are gray, and Settings > General's `도구 아이콘의 숫자` switch (on by default) turns both off; with it off the hint and the accessible description still say the count (operator decision 2026-11-25).
There is no Mission icon and no Mission tool: a mission pressed in the Workspace opens as a card tab on a desk, and every mission is listed on the page's mission screen (see The mission screen; PRD mission-screen D-02, B18).
The lane has no pin: the desk takes its place on its own, and focus mode is the desk beside one pane (PRD lane-desk-pair-view D-08, D-50, replacing PRD session-docs-and-assistant B33 and lane-two-columns B15).
The rail's `…` menu holds Expand, which moves both columns together, and with the lane closed the `…` is off (B15).
The desk's tab row draws the same Expand as a button just left of its `✕` (`DeskExpandButton` in `web/src/DeskPairControls.tsx`), on the usual screen and in focus mode alike, its hint naming ⇧⌘↩ and drawn pressed while the lane is expanded, when its hint reads `원래 크기로` (`Collapse`).
A Workspace seen for the first time shows Agent Views alone, its lane closed.
Changes' header names its tool, then its scope behind one small icon, a branch for the checkout, in the scope text's colour, and ends with `✕`, which closes the tool column (B14); the icon is decoration.
Its scope reads `Changes · <checkout>`; a new checkout in front updates it.
The Project tool has a head of its own (see The Project tool).
The viewing column has no header of its own: the desk draws its View areas with their tabs, a card's tab among them.
At the desk's left stands a Hide Bot thread's list (`ThreadList`) for the session in use, on the usual screen and in focus mode alike (operator decision 2026-12-11, mockup ②-b; `DeskPaneList` in `web/src/DeskPaneList.tsx`, its facts handed to `threadList` by `paneList` in `web/src/paneList.ts`).
The session in use is focus mode's left pane, else the pane of the desk's Agent tab the keyboard was last on; pressing another pane's terminal, its sidebar row or ⌃⇥ moves the list with it, and the list has no switcher of its own, since every other pane's marks and `뷰 N` already stand on its head.
Under a head in the tab strip's height naming the session, its agent's logo or a shell's mark and its name, with the file tree's folder and then the column's fold at its right end (`ListHead` and `ListFoldButton` in `web/src/components/desk/list-head.tsx`), the list holds a thread's groups in a thread's order: 볼 것, the session's Views as its `뷰 N` menu lists them, the first five and then `이전 N개 ›`, which lists the rest in place; 미션, the mission it conducts, with the workers among its children under it; 작업, its other direct children in its children chip's order, each with its state's mark, the first three and then `모두 보기`; PR, its own and its descendants' pull requests, newest first; and 브라우저 and 파일, the desk's tabs no pane owns, what the operator opened there, newest first: its pages, and its files, a file's changes and files outside every checkout, a file its Views show left out and a card tab too, being what a mission's or a pull request's line opens.
While the session made nothing the list is not drawn and the desk takes the width, the operator's own tabs standing on its strip alone, since a column of them would only repeat it; the rail's folder or ⇧⌘E still brings the file tree into the column.
The head's folder, its hint `파일 · <project>`, turns the same column into the front checkout's file tree (operator decision 2026-12-12, mission-152): the head then reads an open folder and the project's name, its hint the checkout's branch and folder, and the folder becomes a list icon, `목록으로`, which turns the column back to the list; the rail's folder and ⇧⌘E are the same toggle.
The head's fold (`목록 접기`) puts the column away, to its rail, whatever it holds: from the list a `desk_lane` fold, and from the tree one `workspace_view {explorer: false, list_folded: true}`, which takes the tree away and folds the column in one event (`foldTree`; operator, 2026-12-19); the rail's head is the unfold (`목록 펴기`) where the fold stood, with the folder under it ([A Hide Bot thread's list](hide-bot-thread-list.md)).
The tree takes the list column's width, and a folded list's column shows the tree at that width: the folded rail's folder unfolds the column on the tree, and closing the tree folds it back.
The tree lists the checkout of the Workspace in front, on this machine or on the connected device whose pane it is (`explorerContext`), so a device's pane shows that device's files, which its helper lists and watches.
A file the desk already shows as a file tab, or as its page for an HTML file, reads `열림` (`Open`) at its row's right end, and pressing it brings forward the tab of it used last instead of opening another, as any open of a shown file does; a file is marked by its machine, its checkout and its path, never by a tab's View id, which another desk repeats (`openedFiles` in `web/src/explorerOpened.ts`).
Each press is the one the same thing takes elsewhere: a View comes forward as its `뷰 N` menu brings it; a child opens as a tab of the desk, the session in use staying where it is, as its children chip's tree opens it ([A session as a View](views.md#a-session-as-a-view)); a mission opens its map as its chip does; a pull request opens its card as its PR mark does; a tab the operator opened comes to the front.
The rows have no `×` and no `⋯`: the tab's `✕` closes a View, and the sidebar ends a session.
The list's column is a thread's (`DeskListColumn`), first standing at its floor, 165, its edge dragging the width the core keeps for every list of its kind and folding it to a thread list's icon rail, as the head's fold does, whose unfold and 볼 것 item unfold it ([A Hide Bot thread's list](hide-bot-thread-list.md)).
A desk tab is its kind's mark and its name alone, never the opening agent's name after it (D-30, B13): a file its name, an image pasted into a terminal `붙여넣은 이미지` (`Pasted image`) rather than the name Hide gave its file, a page its title, a card its short name (`PR #12`, a mission's or a plan's title, `기록` for a session's record), the full name in its tooltip; who opened it is the logo at the right of its path toolbar ([View openers and comments](views.md#view-openers-and-comments)), and a View the operator opened has none.
A card tab's path line, where a file has its path toolbar, says what the card points at: a pull request its number and title (`PR #12 · <title>`), a record `세션 기록 · <agent>`, a plan or a mission its full name, and a card whose tab already names it whole the place it covers (a project's or a worktree's folder, a cost card's last seven days); a mission's adds `모든 미션` and ⚙, and a pull request's GitHub page is the card's own button, not the path line's.
The agent a card belongs to is the logo at the path line's right, its hint `이 카드의 에이전트`, pressed to go to it, as an agent's View has its opener: the core's one owner, the agent a card pressed where no agent is opens beside (a record's or a plan's session, a mission's Conductor, the agent that made a pull request); a card with no such agent here has none.
Only the card in front of an area draws, and only the desk's front card is read: a record or a pull request card in front of another area keeps what it last drew until the operator brings it in front, when it is read again, and one that drew nothing yet says it shows once in front, with no spinner (D-13).

The desk takes its place (PRD lane-desk-pair-view D-50, replacing B16's floating desk): whenever it shows on the usual screen, from a pane's `뷰 N개`, ⌘E, the rail's desk button or an agent's View brought in front, it stands at the body's right as a column of the body, and every pane of the tab stays, narrowed on its left, so nothing covers a pane.
Each terminal's grid follows its new width with one resize as the desk opens, closes or its divider lands, never during a drag; a desk that stands for a page it widens stands at the page's width in that one move, and coming back to a Workspace whose desk stands fits each terminal at its narrowed width only.
A tool floats: the tool column opens over Agent Views at their right edge, set apart by a shadow and a left border in both themes, and the terminals under it keep their grid and layout, are not dimmed, and keep their input and output (B20).
A file or any View opened while a tool floats, from Changes or anywhere else, shows its desk on the tool's left, the two floating together over the panes, which do not move; when the tool closes, by its `✕`, Escape or a press outside it once that press ends (so what was pressed takes it before the panes narrow), the desk settles and takes its place as above.
A tool opened while the desk already stands floats the same way, the desk lifted onto its left at the desk's width, the two one layer; the panes keep the width the standing desk left them, so nothing resizes, and when the tool closes the desk is back in its place; a tool never covers the desk.
While the desk floats with a tool, the desk button folds the desk and leaves the tool, and ⌘E closes the lane; the desk either brings back stands.
Agent Views keeps its minimum beside a standing desk: the larger of 480px and what the front tab of each Agent area needs for every pane it draws to keep the pane floor ([The pane floor](areas.md#the-pane-floor)), so a tab of two panes keeps the 480px and a seven-pane tab keeps seven panes' floors.
The desk gives way first, down to its 360px minimum; in a body too narrow for Agent Views to keep its minimum beside even that, such as a 1024px window with the sidebar shown or a seven-pane tab in a laptop's window, the desk floats over the panes as a tool does, the panes keeping their width and nothing resizing under it, and stands again once the window is wide enough or the tab's panes fit.
The desk stays up until the operator takes it down: a click on a terminal pane, choosing an agent or a tab, another Workspace in front and a restart all leave it as it was; a press on a pane or a tab outside the floating layer closes a floating tool.
⌘E closes the lane whole; Escape inside the lane or on its rail first closes a floating tool beside or over the desk, which then stands, and otherwise closes the lane as ⌘E does, and either hands the keyboard to the focused pane, so a tool, an open or a reveal afterwards opens its own column alone and only ⌘E brings both back (operator decision 2026-10-23); Escape first closes a menu, popover or search open in the lane, and Escape in a terminal is the program's.
Escape in a document's editor is the editor's too: it lets the next Tab leave the editor rather than indent, the keyboard's way out of a document, and Escape from where Tab lands (the tab strip, the path toolbar) closes the lane (PRD lane-desk-pair-view B30).
In a body too narrow for both columns at their widths the viewing column gives up its width first and the tool column after, each taking its stored width back as the window widens; in a body too narrow for even their minimums the two columns stack, the one brought to the front last drawn and the other behind it (B19).
Expand gives the lane the whole body between the sidebar and the rail, the tool column keeping its width and the viewing column taking the rest; Expand again or Escape returns to the lane, widths and terminal layout as they were, no terminal resizes meanwhile, and Agent Views under an expanded lane take no pointer or keyboard (B15).
While the keyboard is in the lane, a document, a page, a card or the tool, the Zoom pane chord (⇧⌘↩, Alt+Shift+Enter on Windows and Linux) is Expand and Expand again, so one key fills the window with whatever the operator works in; anywhere else it zooms the focused pane.
The tool column's `✕`, the pressed tool icon and the tool's chord close the tool column alone, closing no view; the documents' `✕`, drawn once at the right end of the tab bar of the area at the viewing column's top-right corner as a tool's head draws its own, closes the viewing column the same way, every view kept on the documents button (operator decision 2026-10-24); the viewing column also closes with its desk's last tab; and a lane whose last column closes is closed, the keyboard going to the focused pane (B12, B13, B14).
⌘E (`Toggle right lane`) closes the lane while it shows and otherwise brings it back with the columns it had, so a lane closed whole by ⌘E or the path menu's Hide right lane returns both columns; a lane whose columns were closed one by one has nothing to bring back and opens on the documents when the checkout has some, else on the file tree beside the empty desk (B15).
The columns are kept with the Workspace, so ⌘E after an app restart brings back the same, and the path menu's Show right lane does the same as ⌘E.
Documents coming back take the keyboard into their active View area, the editor of the document there or the page, as an open does, so typing, ⌘S and ⌘W act on what came back rather than on the terminal it was pressed from; a tool leaves the keyboard where it was (B16).

The documents are the front Agent tab's desk: its View areas, with their tabs, splits, previews, browser displays and cards, each page inside its area's bounds (see View areas and Views per Agent tab).
The active document's header starts with the checkout's name, then the path in ` › ` steps, cutting a long path at its start so the file name stays; document and page toolbars keep their path or address and controls.
A file outside the checkout keeps its whole path, read from `~/` when it is under the home folder of the machine it is on (`~/Downloads/report.pdf`), and an image pasted into a terminal reads `붙여넣은 이미지` (`Pasted image`); the hint over the path names the whole path either way (`pasted` and `home_relative` on the core's display, `filePathLine` in `web/src/Editor.tsx`).
The file tree is the tree as it was, its rows, menu, drags and file management (see [Explorer file management](files.md#explorer-file-management)); with no document open it opens the viewing column at the desk's own width, the desk's empty place beside the tree reading `파일을 고르면 여기 열려요` (`Pick a file to open it here`), so a file picked there moves nothing (operator decision 2026-12-12, choice ㄱ); the tree has no disabled button and no `tree only` notice (B4, B5).
Opening a file, a diff or a page from the file tree, Changes, ⌘P, a terminal link, Open in Browser or Open server shows the documents in the viewing column with the opened tab in front, floating with the tool while one floats and else standing, and leaves the tool column as it is (B6, B7); the preview, Keep open and Open to the side rules are unchanged.
What a terminal link opens is the pane's whose terminal the link was in, a shell's as an agent's: it is in that pane's `N views`, and in focus mode on the desk beside that pane; the operator opened it, so it is never `볼 것` (PRD lane-desk-pair-view D-54).
What the file tree, ⌘P, ⌘K, History or an address opens is the operator's and belongs to no pane, not even the one that held the keyboard.
A diff opened from Changes, a commit or a changed file, opens in the viewing column while the Changes list stays in the tool column (B7).
Select in File Tree, a reveal, or a terminal link that names a folder shows the file tree in the viewing column's list column with the row unfolded and selected, and leaves the tool column as it is (B8).
A pull request's card, a session's record, a mission's map, or a project's worktree table or cost opens as a tab on a desk, in front of that desk's other tabs, and leaves the tool column as it is; the same card again brings its tab forward, and a card's data is read only while its tab is in front (PRD lane-desk-pair-view D-13, B9).
A changed file pressed on a card opens its diff as another tab of the same desk, the card's tab staying beside it (B10).
Closing a document tab closes that view alone, the unsaved-draft protection as it was; closing the last one closes the viewing column, the lane staying while it has a tool column and closing otherwise (B12).
⇧⌘E (`Show or hide files`) presses the rail's folder, the file tree in the viewing column's list column on or off, and ⇧⌘G (`Toggle Changes tool`) the Changes icon: the tool column opens on it, swaps to it, or closes when it already shows it (PRD lane-two-columns D-08; sidebar-task-lens D-19, D-29; mission-152); `Toggle Project tool` and `Toggle Hide AI tool` do the same for the Project and Hide AI icons and have no chord until one is bound; a chord bound to the retired `Toggle Mission tool` runs `Open missions` (PRD mission-screen D-12).
⇧⌘L (`Open Project Memory`) opens the Hide AI tool on its Memory tab, and ⇧⌘R (`Open PR list`) opens the Overview on its PR tab for the front device; neither closes what it opened when pressed again (B25).
`Toggle documents` presses the documents button and has no chord until one is bound.
On Windows and Linux these chords are Alt+Shift+E, L, R and G; in a browser tab Chrome keeps ⇧⌘R for reload, so the PR list is ⌥⇧R there, and ⌥⌘1-4 select a device tile in the desktop app (⌥⌘1-9, see the device rail) and do nothing in a browser tab.
A chord the operator had bound to `Toggle Memory tool` or `Toggle PRs tool` runs `Open Project Memory` or `Open PR list` instead, unless that command has a chord of its own (B25).
A chord the operator had bound to the retired `Toggle Work tool`, `Toggle Files tool` or `Toggle File Tree` is dropped without an error, and the rest of their set stays.
The desktop app's View menu names the lane commands, and a chord bound to any of them in Settings, Shortcuts keeps doing the same.
Each sends the value the lane should end at, so the same command arriving twice lands where it did once.
A right-click or the menu key on the Workspace's path offers Show or Hide right lane with the same effect as ⌘E.
A file read opens the documents when its document is ready, in the Agent tab that requested it.
Choosing another Agent tab while it reads leaves the checkout's Views and selection as they are, and closing a requesting tab drops only that tab's pending open.
When several tabs request the same file during its read, they share the read and document buffer while each keeps its own display request.
A buffer opened through another path before the read answers retains its draft and save state, and the pending GUI displays still open in their requesting tabs.
Closing that buffer's last current display does not cancel another tab's pending GUI open.
Choosing an agent or a tab from the sidebar, the palette, a tab cycle or the tab strip, or a terminal taking the keyboard, leaves the lane where it is; the lane keeps its tool column, and the viewing column shows the chosen tab's desk (see Views per Agent tab).
A new checkout in front changes the documents and the file tree to that checkout's.
A card opens on the desk of the Agent tab it was pressed for (operator decision 2026-11-09; PRD lane-desk-pair-view D-12):

| Pressed on | Opens on |
| --- | --- |
| An agent's row (a parent's or a child's, in the 태스크 list or the 프로젝트 tree) or its pane's head: its PR mark, its record, its mission mark | The desk of that agent pane's Agent tab, whoever made the pull request |
| A card on a desk (a session's record, a mission node's panel): a pull request, a child's record, a node's plan | The same desk, as a tab in front of the card |
| A place with no agent (the PR list, Memory, the 제안 tab, ⌘K, the Project tool) | The desk of the Agent tab of the agent that owns it, the pull request's maker or the session's own agent |
| A mission's row (내 차례, Needs You, the Overview) or a pane's mission chip | The desk of its Conductor's Agent tab |

With no such agent on this machine (it ended or sleeps, a person made the pull request, the mission has no Conductor, or the owner runs on a connected device) the card opens on the desk in front.
A card whose subject is gone keeps its tab, which says so in its body; its tab closes like any other.
With no Workspace in front the Overview's own panel opens the items as before (B22).

⌘⇧P shows and focuses the sidebar.
`Toggle device rail` has no default chord either and is bound the same way; it shows or hides the device rail.

The lane has a divider at its left edge and one between its two columns (B17).
A divider shows its grip on hover, keyboard focus and while dragging; a drag moves a guide with the pointer and lands once on release, and a focused divider moves one 32px step per arrow key, each a separator that reports its width.
Fast arrow presses retain every step before the preceding width has been confirmed, and reloading restores the final width.
The column divider trades width between the viewing column and the tool column, so the lane and Agent Views keep theirs; the lane's divider changes the width of the column at the lane's edge: a standing desk's down to where Agent Views keeps its minimum, narrowing the panes once it lands, and a floating column's over Agent Views, where it may reach the body's left edge.
The lane keeps two widths (D-09): the desk starts at 520px and is never narrower than 360px, and the Project tool, Memory and Changes share one width that starts at 400px and is never narrower than 360px; the file tree takes the list column's width, which every list of its kind shares (`desk.lane.list_width`).
The widths are the Workspace's, the same on every Agent tab's desk, and documents widened to read a page leave the tools as they were.
A web page opened into the lane that is not the page this Workspace drew last in front of its desk widens the documents, when they are narrower than 900px, to 900px, so a site lays out its desktop screen: an open from the file tree, a terminal link, `hide browser open` from the operator's pane, History, Recent Panels, a page's own new tab that puts a page in front of its area, or the desk button bringing up a page an agent opened while the lane was closed (PRD browser-width-zoom B1-B5; lane-two-columns B18; lane-desk-pair-view B2).
It widens only as far as Agent Views keeps its minimum beside both columns, so a narrow window gives the page less than 900px, and it never narrows wider documents.
The widened width is stored as a divider landing is, so a narrower width the operator drags afterwards stays through a file tab and back, the lane closed and opened again and the desk folded and brought up again over the same page; choosing a page tab already open, a restart, an agent's open behind the page in front and an expanded lane widen nothing, and a width the core refuses leaves the page at the width it opened at, with only the log saying so.
A tool opening or closing over the panes, a desk floating with it, expanding and coming back, a drag in progress, and anything inside the lane, an open, a close, a tab change, a split or a drag of a view, resize nothing; only the desk standing up, going away or its divider landing resizes the terminals, once each.
Changing Workspace or lane geometry during a divider drag cancels its guide without saving a width, and releasing the old pointer cannot change the new Workspace.
The lane's columns, its tree and two widths are stored per Workspace and survive a restart, the desk standing and not expanded (B17); a lane a build before mission-152 stored on the Explorer tool comes back with the tree in the viewing column and no tool column, its Explorer width dropped.
A Workspace stored by a build with the one-tool lane comes back closed at the default widths, its open documents, splits and comments kept and counted on the documents button (B23, D-10).

Agent Views is always live: clicking a pane or a tab focuses it and typing goes to it, and chords such as ⌘F, ⌘T and ⌥W act where the keyboard is, a View area, the lane's tool or a pane.
A lane going out of sight with the keyboard inside it, or a viewing column that folds or closes while the keyboard is in its documents, hands the keyboard to the focused pane.
That handback retires the hidden region as a command target in the same drawing, even when the terminal input is already the shell's active element and no new focus event fires; input the operator moved to another live column or a popup keeps its owner.
Tab never walks into a folded or stacked-behind column: it is inert and holds no Escape layer or focus return, and a native page in it is hidden before it goes inert.

An Agent tab shows the focused pane's status mark, then title, using the sidebar row's title and mark rules; the agent's logo stands between them only while the agent logo view mode shows it ([Agent logo view mode](agent-rows.md#agent-logo-view-mode)); a tab with no agent keeps the neutral `>_` in both modes.
A custom label wins; an empty, numeric, or `Tab N` label instead follows the focused pane's chosen agent title (the name a person gave the session, in Hide or in the agent, Hide AI goal, automatic name, then provider, as [Task identity](../status-model.md#task-identity) defines), foreground process name, then `Tab N` using the engine's tab number; a workspace label is never a tab or agent name.
A plain terminal tab shows the terminal icon and that name; terminal titles are never used to guess a process.
Local and remote process names are read only for focused panes of attached tabs, outside the runtime lock, on focus or agent-state changes and a 30-second recheck.
The foreground process is the process-group leader, or the last returned process when the leader is absent; its name is the basename of `argv0`, falling back to `name` only when `argv0` is empty, and to `Tab N` when both are empty.
The tooltip and accessible name carry the kind, full name and agent state; widths, scrolling, truncation and close behavior stay the same.
Every Agent tab reuses the same name and Rename field in its area menu described below.
Rename opens an inline field with the displayed name selected: on a tab whose focused pane runs an agent that has reported its session, Enter names that session, as the agent row's `Rename…` does ([Sidebar](sidebar.md)), and clears a name the tab itself was given, so the tab follows the session; on any other tab, one whose agent has reported no session yet included, Enter saves to that host's engine; an empty name restores automatic naming, and Escape or blur cancels editing.
While saving, the committed name stays unchanged; a refusal or timeout keeps the entered text with “이름을 저장하지 못했어요 · 다시 시도” below it, Enter retries, and Escape returns to the prior name.
Failure details go to diagnostics, with no banner; a successful name survives reconnect while the engine keeps the tab.
Copy name copies the displayed name.
A View tab carries the file-type mark, and a diff tab the comparison mark, so a kind is never told by color alone.
A View an agent opened that the operator has not looked at yet leads its tab with the `볼 것` mark, something to read, before that mark, and its hint and accessible name add `볼 것`; a tab drawn only one mark wide shows the `볼 것` mark in the mark's place (PRD unseen-agent-views B10).
Its title is cut at the tail to fit, and its tooltip and accessible name carry the kind, the full path, and `Preview` or `Unavailable` while the view is one, so a long path stays readable.
A dirty view shows a warning-colored mark after its title.
Closing a view is always called Close view, distinct from moving a file to the Trash and from closing a pane or tab.
The close chord, ⌘W in the desktop app and ⌥W in a browser, closes the smallest unit that holds the keyboard: the focused View area's active display, or the focused terminal pane.
Before that, the close chord and the close-pane chord (⇧⌘W, ⌥⇧W in a browser) close what covers the screen, as a window's close does: the innermost menu, popover, dialog or sheet (Settings, Shortcuts, the Overview over a Workspace, the Start panel), a close's confirmation, which stays unanswered as with Escape, or the Overview screen, which gives way to the Workspace in front.
Windows and Linux press the same chords through the system rule, Ctrl+Shift+W and Alt+Shift+W in the desktop app, and plain Ctrl+W stays the terminal's.
Nothing under a cover closes, since the operator cannot see it; a filter, a field being added, a drag and a pane's find bar answer Escape but cover nothing, so the chords pass them.
The page records its last focused region as View area, pane, the lane's tool, or none from focus events, including native browser-page focus; the chord does not walk the active DOM element or choose a region from panel size.
When the desktop app hands the keyboard back from a native page to deliver a menu command, the focus the shell's last element regains is not a move while that command runs, so ⌘W and ⌘T pressed in a page act on that page's View area; once the command has run, the keyboard's owner is the shell element holding it, so after any other command from a page the next chord acts where the operator now types.
Expand and Expand again from a page are the exception: the desktop app leaves the keyboard in the page and the page stays its owner, so the next key scrolls or types in the page and the next ⇧⌘↩ returns the lane (`pageKeepsKeyboard` in `web/src/shortcuts.ts`).
A card's tab closes like any View's, so a pane or a View that holds the keyboard keeps the chord, and the tool column closes nothing (PRD lane-two-columns B13, B16; lane-desk-pair-view D-13).
Otherwise, with the lane's tool or nothing focused, nothing closes and a diagnostic states why (PRD lane-two-columns B16).
Tabs close only from their own close control or menu; closing a tab's only pane still removes its tab through the engine.
An unavailable or retired keyboard target never falls through to closing a different pane or a whole tab.
When a connected pane selects, splits, moves, or closes a View through `hide view`, the same View layout rules apply to that pane's Workspace even while another Workspace is in front.
These commands do not move the keyboard target; a close that would lose the last View of an unsaved document reports the refusal and keeps the draft.
`hide file open` puts a file into the calling pane's own Workspace, a file of another checkout of its device included, which stays that checkout's document, and `hide diff open` puts the calling pane's changed-file diff there; neither selects that Workspace or another tab.
Each of them, and `hide browser open` for a page, opens one View, or finds the same file, diff or address where it already is; an agent never splits the View areas, which only the operator does (PRD unseen-agent-views D-24).
An open with `--beside` opens nothing and is refused with the next action to run it again without `--beside`.
What an agent opens is unseen until the operator looks at it, and waits as `볼 것` (To look at) on its row, in 읽을 것 once the agent stopped, never in Needs You ([status-model.md](../status-model.md#a-view-to-look-at)).
The operator looks at it on any screen that shows this machine with the keyboard there: this machine's own window, or a paired computer's tile showing this machine's screen ([ADR 0063](../adr/0063-a-paired-view-is-the-operator.md)).
Where it lands follows Views per Agent tab below: only the pane the operator watches puts it on a desk, and any other agent's waits in its pane's Views list (PRD lane-desk-pair-view B1, B2, D-36).
`hide view select` follows the same rule as an open; `close`, `list` and `show` work on any View of the checkout, on a desk or not.
`hide view split` and `move` apply to a View on a desk only; one waiting in its pane's list is refused with `view_not_in_lane` and the next action to leave its layout to the operator (B33).
A browser page's own new target, bound to its area, does not open the lane.
