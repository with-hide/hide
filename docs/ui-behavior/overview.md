# Overview, tasks, the PR list and code hosts

- Code: `web/src/Overview.tsx`, `web/src/overviewTasks.ts`, `web/src/OverviewGraph.tsx`, `web/src/overviewGraphModel.ts`, `web/src/PrList.tsx`, `web/src/prWork.ts`, `web/src/BacklogTab.tsx`, `web/src/overviewBacklog.ts`, `hide-core/src/tasks.rs`, `web/src/taskList.ts`, `web/src/codeHost.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Overview

Web owner: `web/src/Overview.tsx` (the modal and the page, the title and the device switch), `web/src/MainScreen.tsx` (the tab row with its counts and controls, the unreachable device, the Home with no project, the side panel), `web/src/overviewTasks.ts` (a device's tasks as the record and the backlog read them), `web/src/OverviewRecord.tsx` (a session's record beside the tabs at Home), `web/src/BacklogTab.tsx` and `web/src/overviewBacklog.ts` (백로그), `web/src/ProjectsTab.tsx` and `web/src/overviewProjects.ts` (Projects), `web/src/QuickAdd.tsx` and `web/src/quickAddChoice.ts` (the quick add), `web/src/issueMarks.tsx` (an issue's glyph and labels), `web/src/IssueDialogs.tsx` and `web/src/issueStart.ts` (Start).
Core owner: `hide-core/src/agent_state/tally/tasks.rs` (the tasks), `hide-core/src/runtime/backlog.rs` (the backlog's add, retry, undo and origin), `hide-core/src/runtime/disk_sweep.rs` (the Projects tab's disk), `hide-core/src/tasks.rs` and `hide-core/src/local_issues.rs` (issue sources).
The Overview has six tabs in this order: Work, PR, Projects, Backlog, History and Usage (PRD overview-redesign; mission-170).
Work and the sidebar's 태스크 list share canonical agent facts; Work adds their explicit delegation and delivery relationships without replacing the sidebar.
PR lists every open pull request of the scoped project(s), other people's included, replacing the removed sidebar PR tab.
Projects opens a project home, Backlog combines source-qualified issues, and History searches retained operator requests.
The removed copied-conversation index and its raw transcript search remain retired; History uses the existing session-work ledger instead.

### The page and the device switch

The Overview opens from the sidebar's Overview row, the top row's Overview button or ⌘⇧O, initially on the device in front on the rail.
An agent pane's `개요에서 보기` opens it instead on Work, whatever tab was last, on the device that pane runs on, with its session chosen on the map (PRD pane-open-in-overview B4).
Work, PR, Projects, Backlog and History share the chosen device and optional canonical project scope; Usage always shows the core machine's global account usage.
It opens on Work the first time and remembers the chosen tab for the current window.
It opens as a centered modal over a mounted Workspace, as large as the window allows with the window inset (`--size-settings-sheet-window-inset`) clear on every side and at most `--size-overview-sheet-w` by `--size-overview-sheet-h`, preserving terminal geometry and output, and otherwise as a central page.
Its head is the title `Overview` and the device switch: every connected device as its rail tile and name, a device that does not answer marked `연결 안 됨`, and every other device's tooltip carrying `내 차례 N` (B2).
With This Mac alone there is no switch, since there is nothing to choose.
Choosing a device changes only what the Overview shows; the rail, the sidebar and the Workspace in front stay, and a project chip that was set clears.
The tab row shows Work, PR, Projects, Backlog, History and Usage, with counts derived from the same scoped records each view shows; a count is drawn only once the device has answered, so a device on its way or not answering shows the tabs' names alone.
A device that does not answer, the core's `not_connected` among them, which the sidebar and the title row call `연결 안 됨`, dims the live Work, PR, Projects and Backlog tabs, and their body holds `<device>에서 응답이 없어요 · <언제부터>` and `다시 연결`; the age is the core's `unreachable_since_unix_ms`, and the diagnostic reason stays in the line's tooltip.
A device on its way (no status from it yet, its projects being read, or this machine's terminal engine connecting) holds in those tabs' place only a spinner and what it waits for, never an empty map or list drawn from records nobody has read.
History keeps searching the core's retained requests for that device and marks its disconnected state in the view.
Usage stays available on a device that does not answer, because choosing a different device does not change the core machine that owns its ledger; on a device reached over SSH or WSL alone its tab is dimmed, saying it is the core machine's accounts and which tile shows it, and an Overview that stood on Usage shows Work there ([Device rail](devices.md#device-rail)).
The project chip at the row's right filters the five device views; changing the device clears it.
Usage replaces the project choice with one global account scope line naming the actual core machine.

A backlog row or session record opens the Overview's detail surface, while a project row opens its project home.
Issue and History record details use the wide detail surface with Back; the underlying list remains mounted and inert, preserving its search, filters, page and scroll.
Other records keep the existing side panel, floating below the Overview panel breakpoint.
Escape closes the panel first and the Overview after it, background click and ⌘⇧O close the modal, and closing returns the keyboard to where it was before the Overview opened (B16).
Choosing another tab closes the panel.
The Overview replaces the search palette in one action and returns to the palette's original keyboard owner; Settings and other dialogs prevent a second Overview modal, and navigation from inside the Overview closes it as part of that action.
Native browser displays use the existing dialog still rules without reloading.
Every tab, the device switch, the project chip, a row, a fold line and every button of the panel take the keyboard with a visible focus ring and an accessible name, and a state is written as a word (`묻는 중`, `일하는 중`) as well as drawn in its colour (B64).
The Overview draws its first screen from the snapshot without waiting for any disk or GitHub read, and a closed Overview adds nothing to terminal output or key input (B63).

The Home with no project shows the factory owl, `일할 프로젝트를 추가하세요` (Add a project to work in) over `폴더나 Git 저장소를 고르면 에이전트가 그 안에서 일해요.`, and Add project with its chord (⇧⌘N); a browser tab has no chord for it (Chrome keeps ⇧⌘N), so the button stands alone there (`EmptyWelcome`, `web/src/components/empty-welcome.tsx`).
Under it a quiet `Try it on a practice screen first` opens the [Practice window](practice.md#practice-window).
With projects and no agent awake, Work shows the welcome described under [Work](#work); the backlog remains available.
Before the first snapshot the shell's own connecting state shows instead.

### A device's tasks

The sidebar's 태스크 list draws a device's tasks; Overview Work reads the same canonical agents and explicit relationships.
A task is a root agent and every descendant it has on any device, with the checkouts they work in and every pull request the link record joined to one of their sessions; an issue or a memo the task started from rides it (B10).
An agent Hide AI started for a home (PRD hide-ai-work-home) is a task only while it calls the operator, the same rule the sidebar's Needs You follows.
The core derives the tasks from facts it already holds, stores none of them, and rebuilds them only when their inputs change, so a new agent, an ended one or a new pull request changes the task in place.
A fork is a root of its own and so a task of its own.
A task belongs to the device its root agent runs on.
A connected device's branches, worktrees and fetched refs follow within seconds of changing there, through that device's own Git watch, without a reconnect (PRD git-freshness B19); while the device is not connected its rows keep their last values dimmed, and a reconnect reads them afresh (B21).
The Overview reads the same tasks for the Projects tab's `최상위 태스크` counts and the order of Backlog's sections.

### Work

Web owners are `web/src/overviewGraphModel.ts`, `web/src/overviewMapLayout.ts` (the force map and its drags), `web/src/overviewGraphLayout.ts`, `web/src/overviewGraphLines.ts` (which lines are drawn, the team outline, a project's accent and glow), `web/src/OverviewGraph.tsx` (folding and what each folded session is drawn as) and `web/src/overviewGraphNodes.tsx` (PRD overview-main-map).
Work offers graph and list views over real live agents, grouped by project and explicit parentage.
Both views share All, My turn, Working and Unread results; My turn is the core's group alone (`group` `needs_you`, the rule every number of the operator's turns follows), so a read question or a read View is no one's turn and stands on the map as an idle session, while Working and Unread results count the canonical marks `going|waiting` and `done|unread`; the My turn chip and the `나를 기다리는 것` head draw no number, since the device rail and the 내 차례 band carry it (operator decision 2026-11-25); the chips are labelled `지도의 세션` (Sessions on the map), because they and the project rows count the map's sessions only, never a mission's own Needs You item, which the device's Needs You number counts.
Include sleeping starts off and excludes only `asleep`; idle sessions marked `quiet`, Seen demands (read questions and read Views) and `unknown`, remain available.
The list orders My turn, Working, Unread results, unknown, idle and sleeping, retaining fifty-row pagination.
A filter dims the sessions it does not match instead of removing them, so a filter never moves a circle; an excluded ancestor of a present session stays as dimmed context, and dimmed sessions never increase match counts.
A filter with no match shows Show all sessions, distinct from no session awake and layout failure.
With no session awake (none at all, or only sleeping ones while Include sleeping is off) there is nothing to filter or arrange, so the toolbar, the chips and the map give their place to the welcome: the agents owl, `에이전트에게 일을 맡겨 보세요` (Hand an agent some work), `<project>에서 시작` when exactly one project is in scope, and New agent with its chord (⌘N), which opens the start panel on that project, or on the panel's own default with several; with sleeping sessions, a quiet `잠든 세션 N개 보기` under it shows every session, as Show all sessions does, and a mission waiting on the operator stays listed under the welcome.
A team folds into its root, and a project folds into one circle (PRD overview-main-map D-19).
A team whose every descendant sleeps opens folded; one the operator folded or unfolded keeps that choice.

What the operator arranges on the map is remembered by the core in `ui_state.overview_graph` (PRD overview-graph-remembered D-05, D-06): the filter and Include sleeping, the hidden projects, the folded projects, the teams folded or unfolded by hand, and where projects and sessions were dropped.
It comes back as it was left when Overview is closed and opened, when the tab or the project scope changes and comes back, and after the app restarts, and every window shows the same arrangement.
Each action is one event to the core: a filter, a hide, a fold, Fold all, Unfold all, one drop, Reset layout; a drag sends nothing until it is released (B16).
Places are kept for each map apart: a device's map of every project, and each project's own map (B4); they are kept divided by the interface scale, so a moved project or session keeps its place on the map when the scale changes (B13).
A record whose project or session is gone draws nothing, and a new session finds its place beside its parent or in its project as before (B12).
Each kind of record keeps at most 512, and past that the least recently changed is forgotten with a diagnostic; a stored record this build cannot read loads as nothing, the rest of the arrangement and of the UI state load, and the load leaves a diagnostic (B15).
Selection, the side column's search, the graph/list choice and the camera are not remembered.

The graph is a force map centred on the operator, the way Obsidian's graph view is drawn (PRD overview-main-map D-01, D-20): a `나` circle is fixed at the centre, and every session without a lineage parent (a root) is held loosely toward it by a faint line.
Each project gathers around its own place on an ellipse around the operator, so a project's sessions settle as one cluster apart from the others.
A delegated session is the root's circle drawn smaller: its agent's logo, its state on the ring and the corner mark, tied short to its parent by a faint line, and a grandchild sits outside its parent the same way (D-02).
Behind each project's cluster is a soft glow in the project's accent colour, and its name sits in bold, larger than a session's title, in that colour above the cluster; there is no band or box (D-17).
The accent is one of sky, violet, lime and amber, chosen by a stable hash of the project's id.
Pointing at a project's name or its row in the side column, focusing either from the keyboard, or choosing one of its sessions so its details open, makes that project's glow and name clearly stronger, and they return when the pointer leaves or the choice closes; the current pane's highlight at entry lights nothing, and reduced motion changes them without a transition (B21).
Placement is computed in the web shell and settles before the first paint, so nothing wobbles on open; every start position comes from the session's id, so the same sessions open in the same shape (D-13).
Status, labels, letters, filters, selection, hiding and folding never enter the layout key.
When a session appears, every placed session holds still while only the new one finds a place beside its parent or in its project; a session that leaves takes only itself away.
Admission keeps the map within the 400-node budget (below); a map the layout cannot place fails into the existing Retry and session list.
A root's circle shows its title and its sidebar second line (what it is doing, what it asks, what it waits for); a descendant shows only its title, plus what it asks in amber while it is the operator's turn.
Under every circle's title, the model and effort Hide proved it launched the session with sit in one small quiet line (`opus · high`), as the start chose them; a session Hide did not start, or one whose conversation has changed since, shows no line rather than a guess.
Under that, a session working in a linked worktree carries a small branch chip (the folder's name for a detached one), but only where its lineage parent works in another checkout, so a team inside one worktree names it once on its top session and a session in the main checkout has none; the project stays the repository, never the worktree.
State words and judged tasks are not drawn under circles; the accessible name reads title, state, provider and the launch choice.
The ring colour of each circle encodes its mark (working and waiting alike, my turn, unread result, quiet), with the StatusMark beside it, a breathing dot for working and a still one for waiting, and a dashed outline on the current pane's session (operator decision 2026-12-02 took the dashes off a waiting session's ring).

Lines carry no words.
Parent-to-child lines are always drawn faint; choosing a session brightens its team's lines and draws one dashed outline around the team's circles and words, which goes away when the choice is cleared (D-03).
The letters between the same two sessions are one solid line with direction arrows.
A communication line touching the chosen session, or the session under the pointer or keyboard focus, carries one small badge at its middle: an envelope with its letter count, summed over both directions; its hint says the counts per direction with both sessions' names, and every other line stays bare.
A pair in different teams is always drawn; a pair inside one team is drawn only while that team is chosen.
Every drawn root is joined to `나` by a faint line; a root whose mark is `turn` draws an amber arrow to `나` instead, and a descendant's ask reaches the operator through its root, which the core marks as the operator's turn.
A folded team that holds the operator's turn draws the amber ring on its root and the amber arrow to `나`; a folded project keeps its colour border and wears the turn's `!` badge at the top of its circle, with the same amber arrow (B26).
A reply wait is not drawn as a line, because the core does not name its recipient.
An unresolved endpoint is never joined by a similar name or pane number; only independently proven device, pane and native-session endpoints join current rows, and missing results, stale sessions and unproven recipients create no line.
The graph draws at most the newest 2,000 letters; no letter subject or body reaches the graph or its panel.

With nothing chosen, the side column lists each project with a search box, its session count, its nonzero My turn, In progress and Unread counts in their colours, and nothing else: no Fold or Hide words (PRD overview-graph-remembered D-02).
Pointing at a row or moving the keyboard into it shows an eye at its end, whose tooltip and accessible name are `<project> 그래프에서 숨기기`, and a touch screen, which has no pointer, always shows it; pressing it takes the project off the map.
Before the eye the same pointing shows a `+`, `<project>에서 에이전트 시작` as on the sidebar's project row, which opens the [Start panel](start-usage.md#start-panel) on that project (issue #2514).

The map starts new work where it is drawn (issue #2514).
Each unfolded project has a start circle where its next session would stand: a root session's circle size, a faint dashed outline in the project's colour with a `+` inside, no words and no line to `나`, named and hinted `<project>에서 에이전트 시작`; it lights and turns solid under the pointer or focus, and pressing it opens the start panel on that project.
It takes part in the placement as a place with no push of its own whose room reaches a gap past the farthest corner of a session's circle and words, so no session covers it, from whatever angles the sessions start at, and it does not spread the project; the project's name and glow take it in, and it moves with a project drag and folds away with the project.
A folded project's name under its circle carries a `+` beside it instead, faint until the circle is pointed at; the name itself stays the project's drag handle and the row's own press keeps moving the camera, so neither becomes a start.
`나` wears a small ringed `+` on its rim, `새 에이전트`, which fills under the pointer or focus and opens the start panel on no project, choosing its target as ⌘K's `에이전트 시작…` does; Hide has no session outside a project to start instead.
Wherever the map draws a project, it also draws `프로젝트 추가`: a dashed, rounded place in the widest gap between the projects (opposite a lone project), quieter than any of them and turning solid and filled under the pointer or focus, placed with them so it covers none, which opens the sidebar's Add project dialog (⇧⌘N).
A start from the map or the side column keeps the operator on the Overview, where the new session joins the map.
Choosing a session of a hidden project, from Waiting on you or the session list, shows the project again and opens that session.
Choosing a project's name moves the camera to that project's sessions; a project outside the graph budget opens its project scope instead.
Hiding removes that project's sessions, name, glow, outlines and lines from the map without moving any other circle; its row stays, dimmed, keeps its counts, and shows a crossed-out eye without pointing, named `<project> 그래프에 다시 보이기` and pressed, which returns the sessions to the same places (B9).
A hidden row's name is not a button that moves the camera, because there is nothing on the map to move to; the eye of a project outside the graph budget is disabled (B11).
The search box finds projects and sessions: the project list keeps the projects whose name holds the words, and under it `세션` lists, first twenty by title, the sessions whose own title, checkout or branch holds them, each with its state, agent, project and a `그래프에서 숨김` mark for a hidden project; more than twenty says how many more, and nothing found says `일치하는 항목 없음`.
A project's name finds the project and not each of its sessions again, because its row already stands for them.
While the search has words and nothing is chosen, the map dims every session, project name and folded project it does not find, as a filter dims, and moves nothing; a session found by its project's name stays bright, and a folded team's root stays bright when it holds a found session.
Choosing a found session, or Enter in the search box, which takes the first one (else moves the camera to the first found project still on the map), shows it as a pane's `개요에서 보기` does: its hidden project shows again, its folded project and team unfold, its panel opens and the camera centres it; Escape returns to the column with the search as it was.
Hiding never affects the list view or the filter counts.
Hiding the project of the selected or highlighted session clears that selection.
Below the project list, Waiting on you lists each root whose turn it is, drawn on the map or not, with its project, title and question, and Go answer focuses the asking pane: the root when it asks, else its first asking descendant.
A root in a hidden project stays in the list with a `그래프에서 숨김` mark, because hiding a project from the map does not make its question wait less (D-21).
Folding a team leaves its root circle with a chip that counts its descendants and shows their My turn, Working and Unread marks; choosing the chip unfolds it, and the descendants come back to their places (B24).
Folding a project, from the faint fold button beside its name in the map (clear while the name is pointed at), turns its cluster into one circle in the project's place, filled faintly and bordered in the project's colour, keeping the project's glow and its emphasis, with its name at the expanded name's size and colour, its session count and nonzero counts; a line between that project and another ends on the circle, and choosing the circle unfolds the cluster to its old shape; both places share one fold state, and the button never starts a project drag (B25).
Fold all folds every project into its circle and leaves each team's own fold as it was; Unfold all opens every project and every team; both sit in the toolbar of the graph view (B26).
A project folds and unfolds only on the map: its name's fold button, its folded circle, and Fold all or Unfold all; the side column does not fold (PRD overview-graph-remembered D-03).
Choosing a session by click, Enter or Space replaces the column with its panel: title, state, project and branch, provider and proved launch model and effort, what it does now, what it asks the operator when it asks, its team (every descendant with its state; choosing one selects it), its counterparts with sent and received counts only, and `세션 열기 · 기록 보기`.
Below the Overview breakpoint the panel overlays the graph; Escape closes the panel first, and changing filter or scope clears a selection that no longer matches.
Hover and keyboard focus outline the pointed session and its counterparts and never open details.

Project names, each project's start circle and the map's `프로젝트 추가` place share the 400-node budget with sessions; admission prioritises the selected session's project and the protected current session, and the remaining room is shared in identity order.
An oversized project retains stable-ID representatives and a reserved access slot, where a chosen hidden member appears without moving another member; the paged list searches every matching session, and selecting one outside the graph budget opens its project scope with that session selected.
One-project scope offers All projects to return.
When the confirmed focused device, pane and native session have a graph proof at entry, that exact session is highlighted without opening details; pane reuse cannot inherit the initial selection.
Every other opening only highlights; a pane's `개요에서 보기` chooses the pane's session as a click on it would: its panel opens, its team's outline is drawn, and the camera centres it at a readable zoom; Escape closes the panel back to the project list and Waiting on you, and the next Escape closes the Overview and gives the keyboard back to that pane (PRD pane-open-in-overview B5, B6, B12).
To show it, the map shows its hidden project again and unfolds its folded project and the folded team it is in, as one change each the core keeps; the filter stays, and the chosen session is drawn even when the filter or `잠든 세션 포함` would leave it out, until its choice closes (B7, B8).
A session outside the graph budget opens its project scope with the session chosen, and a session the map does not know yet opens Work with nothing chosen and a line in the diagnostic log only (B9, B10).
The first camera, and Fit graph, put the operator at the centre of the view at the zoom that shows the whole map; when that zoom is too small to read, the first camera instead centres the current session (or the operator) at a readable zoom.
The map takes its first camera again each time it comes back on screen: after a filter that matched no session, after the Sessions list, and after a failed placement's retry.
Fit graph, Current pane and Reset layout remain explicit keyboard-accessible controls.
Two things drag, neither opening details (D-18).
A project's name, or its folded circle, moves every session of the project and nothing else, and the project stays where it is put.
A session's circle follows the hand and its team is pulled along by the physics; on release it stays where it was put and the rest settles around it.
With reduced motion, nothing is pulled while a circle is held, and the map settles at once on release.
Clicking a circle opens details, and the text below it remains a selection target without becoming a drag handle; outlines, glows and lines follow the moved circles.
A released project or session is remembered where it was put, and opens there again; a project's drop carries the dropped sessions it moved with it (B3).
A map that is open never jumps to a remembered place: what it already placed stays where it is.
Reset layout forgets this map's places, places the map again from the start and restores the initial camera without dispatching pane moves; the forgotten places are never drawn again, neither before the core's answer arrives nor after reopening, and the other maps' places, hiding, folds and filter stay (B5).
Selection, pan and zoom stay local to the mounted view, and closing the view stops the map's physics and ends its listeners.

### PR

Web owners are `web/src/PrList.tsx` (`OverviewPrs`) and `web/src/prWork.ts` (`overviewPrModel`, `overviewPrEntries`).
The PR tab lists every open pull request of the chosen device and optional project scope, other people's open pull requests included (excluding merged and closed ones); ⇧⌘R (`Open PR list`) and the Project tool's PR count open this tab.
Its header shows `PR`, the scoped open count (`<project> · 열린 것 N` or `열린 것 N`), and a host link (`GitHub ↗` / `GitLab ↗`) when scoped to one repository.
Four filter chips in order narrow the list from core-owned facts alone: `리뷰 기다림 N` (`pr.work.asked_of_me` is `direct` or `team`), `에이전트가 연 것 N` (`row.by_agent` or live `row.agents`), `다른 사람 N` (not `에이전트가 연 것`, and `pr.work.mine` is `false` or `author_is_bot`), and `전체`.
When an extra question could not be read (`mine` null or `asked_of_me` `unknown`), affected pull requests stay uncounted in the decided chips and appear in `전체` with the core's `unjudged` reason line.
Each row draws its PR mark and number (`#N` / `!N`), title, project tag when listing several projects, who holds it (live agents from `row.agents` opening their pane on press, else the author's name), reviewers when known, state (the core's `ReasonLine` for board rows, falling back to the core's `pr.state` for pull requests outside the personal board), and hover actions (`⋯`).
Hovering or keyboard-focusing a row opens the PR hover card (`CheckoutCardHint`), and pressing a row opens the PR card as a desk tab (closing a modal Overview first; ⌘-click opens the host page).
A host that cannot be read keeps its reason line: a whole-host refusal (`gh`/`glab` missing, outdated or signed out) shows the blocked lines with `설정 열기`, and a stale, partial or single-host refusal beside a readable host draws the warning line above the readable pull requests.

### A record beside the tabs

At Home, where no Workspace is in front to draw a desk, a session's record opens in the panel instead (PRD sidebar-task-lens B17, B40); another record replaces it (B16).
The record is the same one a record's card tab draws, in the same order and with the same reading, failed, retry and disconnected states (B17, B21); [The session record](#tasks-card-tabs-and-the-pr-list) owns its parts.
The panel's head is ✕ and `Workspace 열기 · 레인에서 보기` (B18).
`Workspace 열기` closes the Overview and brings the session's pane forward; `레인에서 보기` closes the Overview, opens the checkout and shows the same record as a card tab on its desk.
A task on another device reads `<device> 기기로 가서 열기`, which brings that device forward, and a record of a task whose root runs on another device than the one the Overview shows carries `<device>에서 실행 중인 자식 에이전트는 <root device>의 이 태스크에 속해요` above it (B14).
A task whose checkout is gone has neither button and shows its record alone.
A record whose session ended reads `이 세션은 끝나서 기록이 없다` in the record's place, and the panel stays open (B21).
Closing the panel reads the desk's own record again when a record is its tab in front, so the two places never fight over the one record a window opens.

### 백로그

Backlog lists both Local issues and eligible GitHub issues for a project, with source-qualified identities so `L-N` and `#N` never collide.
The saved Issue source choice (Auto, GitHub or Local) remains the default for older entry points; it does not hide either source in Overview.
Local issues remain in `local-issues.json`, numbered per project; GitHub issues are read and written through the owning machine's `gh`.
An open Issue source menu follows the core's stored choice as it arrives, including an acknowledgement received after the menu reopened; selecting an item does not create a second, optimistic choice in the shell.
A project's source defaults to GitHub when its repository reads as a GitHub repository and to Local otherwise (a folder, a repository with no GitHub remote, or `gh` not installed); a project of a device the core dials has no source, while a project of a node that dials the core keeps its source, its issues and its Start (PRD core-host-node-move D-29).
The core hands the web a source-neutral task (the id the source shows, URL, title, open or closed, labels, when it was made and last changed), so no view reads a GitHub shape, and a new source is one more adapter in `hide-core/src/tasks.rs`.
A GitHub project can therefore keep Local issues beside its GitHub issues.

Above the projects, while the device has open missed work and Hide AI's summaries are on, one folded line `놓친 일 N ›` in the missed-work colour (`--missed`) gathers it (PRD sidebar-task-lens D-52, B52); missed work never takes the warning colour, which marks only an agent that waits on the operator now, and the same colour marks each item's kind, the Project tool's `놓친 일 N` and a backlog item made from missed work.
It opens in place to every open missed item of the device's sessions, live or ended, newest first: the missed sentence with `백로그로 · 무시`, or `무시` alone for a missed question, which is answered nowhere here, and under it the session's title and the item's kind, which open that session's record in the panel; a Hide Bot thread's missed lines stand in the same list, under each its thread chip, the bot's face and `<bot name> #n`, in place of a session's title, which opens the thread in its bot's room at the message that turn answered ([hide-bot/room.md](hide-bot/room.md#finding)), and its `백로그로` goes to the project whose list holds it; a thread lists its lines in each project it worked in, once when two of them are shown, and none when it worked in none, and a deleted thread's open lines leave the list (`MissedRow` in `web/src/SessionRecord.tsx`, `ThreadSourceChip` in `web/src/PaneThreadChip.tsx`; PRD bot-thread-analysis D-08, D-09, D-11, D-14, B9-B13, B16, B17); the questions an agent asked the operator are not missed work and stay in that session's `나를 기다리는 것` (PRD session-record-goal-flow D-12, D-13).
With no open missed item, or with summaries off, the line is not drawn.

백로그 has one section per project, the projects with a task that needs the operator first, then the most recently active (B25).
A section identifies its project, source-qualified items and open or started counts.
Status, source, author, assignee, labels and literal title search filter before the initial fifty visible rows; Load more increases the visible bound.
The add control opens the shared quick add, whose explicit destination and repository disclosure apply here too.
Enter submits the title through that quick add: a memo stands as an `L-N` row, and an explicit GitHub destination shows a dimmed `만드는 중` row that becomes the `#N` row once the issue exists (B29).
The input locks during creation, then shows its success line and closes as described below; an empty or blank Enter does nothing, and a title stops at 256 characters.
A GitHub issue made here, by the quick add or by `백로그로` carries the title alone: no request, answer or body leaves the device.
A failed GitHub create keeps its row with one line of why (`gh가 설치되어 있지 않음`, `GitHub에 로그인 안 됨`, `GitHub 원격 없음`, `네트워크 또는 사용량 제한`), `다시 시도` and `지우기` (B30).
A failure no retry can change (an add the core refused, or a repository that moved) offers `지우기` alone; the core keeps at most eight such rows, the oldest leaving first.
`다시 시도` names the same add, so an issue the first try made is joined rather than made again, even after a restart; past eight waiting creates a new add fails at once with `만들기를 기다리는 항목이 너무 많음`.
A GitHub create is made only in the repository the project was connected to when it was asked; when Connections changes meanwhile, the create stops before the issue exists, fails with `프로젝트 저장소가 바뀜`, and its `다시 시도` makes nothing in the new repository.

Open unstarted items are the initial view; status filters can include started and closed items without changing their identity or Start eligibility.
A GitHub row is `#N`, the title, a flag when it came from missed work, its labels, its age, `↗` (GitHub) and `▷ 시작`; a memo row is `L-N`, the title, the flag, its age and `▷ 시작` (B27).
A memo is also a to-do on [the task board](task-board.md#what-a-to-do-is), where its parts are edited; its detail here shows its `메모` alone, while `▷ 시작` hands the agent its `할 것` and `메모`, and with the board on how it ends, and is [a run of it](task-board.md#how-a-run-ends) as 맡기기 is.
Memo flags belong to the memo's device and path/number; GitHub flags remain shared by repository/number.
When one source cannot be read, its last known rows and failure remain beside the other source's usable rows; an unreadable source is never an empty successful result.
On a device the core dials every section is the one line `이 기기에서는 <project> 프로젝트의 이슈를 읽지 않아요`, with no input and no `▷ 시작` (B36).

A row opens the item in wide detail: its title, `#N` or `L-N`, its source, when it was made, its labels, `나온 세션` for an item from missed work (the session's title, the goal flow it came from and the missed sentence, which open that session's record; PRD session-record-goal-flow B31; for a Hide Bot thread's line its thread chip in place of the title, opening the thread at that message, dimmed once the thread is deleted, PRD bot-thread-analysis B11, B17), `▷ 시작`, `GitHub에서 열기` for a GitHub issue, and `되돌리기` while it is not started and Hide made it: every memo, and a GitHub issue made by the quick add, the backlog's input or `백로그로`; an issue someone else made never offers it (B31).
The wide detail renders the real body as sanitized Markdown with actual metadata and comments, retaining loading, stale and failed states.
Comments load fifty at a time up to two hundred, with each comment bounded to four thousand characters; truncation remains visible.
A Local issue's detail also has `이슈 닫기`, which becomes `이슈 다시 열기` once it is closed; it sends the core's `issue_set_open`, the status mark turns `완료` and the row leaves the initial open view, and it stays reachable under the Status filter's `완료` or `전체` for reopening.
A GitHub issue has neither: it closes on GitHub, and the core refuses a close of any key that is not a Local one (`issue_set_open.not_local`).
`되돌리기` deletes a memo or closes a GitHub issue and the row leaves the backlog; a missed line it came from opens again with `백로그로 · 무시`, and a close that fails leaves why and `다시 시도` in the panel with the row in place (B32).
Undoing a memo on one device preserves another device's memo, origin and missed line even when their path and number match.
The record that names a Hide-made GitHub issue keeps the newest 256 typed items, so an older issue no longer offers `되돌리기`; a refusal from the core (the issue is not one Hide made, or not the project's repository), which sent nothing anywhere, reads `되돌리지 못함` with no `다시 시도`, while Hide's record that could not be read just now (`unavailable`) says so with `다시 시도` (`undoRetryable` in `web/src/overviewBacklog.ts`).

`▷ 시작` opens the Start dialog, which turns an item into work in one step: a worktree named for the item, its base, the agent, and the agent's first prompt.
The name opens as the issue number and the title's English words (`192-hided-sigterm-handler`, `L-3-...`, or `issue-192` when the title has none), and when Settings > Hide AI > Features allows it the background AI's name replaces it once it answers, unless the operator has typed; `↺ AI 이름으로 되돌리기` brings the AI's name back.
A name that is already a branch says so, and when a worktree has it the primary button opens that worktree instead.
The first prompt is filled from the item's body, which the dialog reads when it opens, names the item, and for a GitHub issue asks for a pull request that closes it when Settings > Agents > Starting work says so; for an item that came from missed work it also carries the original request and the answer of that turn, which stay on this device and are never written to GitHub (B33).
The detail, origin, Start prompt and naming body use the selected workspace and device as well as the item key; a same-path memo or a late read from another device supplies none of their words.
Closing a panel or Start dialog releases only its owner's origin, including when the connection closes.
The operator edits the prompt before starting.
Starting creates the worktree, writes the link into it, starts the agent with the prompt as its first instruction, then brings the new pane's Workspace to the front; a folder project has no worktree, so its agent starts in the folder with the prompt.

### Adding to the backlog from anywhere

`백로그에 추가` (⇧⌘M; Alt+Shift+M on Windows and Linux; ⌥⇧M in a browser tab, where Chrome keeps ⇧⌘M) opens one input at the top center of any screen, even while a terminal holds the keyboard, and takes the keyboard; ⌘K or the find bar closes first (B37).
A second press closes it.
Above the input stand the project it will go to and why it was chosen: `고른 태스크의 프로젝트` (the project of the record, item or project the Overview's panel shows), `걸러 보는 프로젝트` (the Overview's project chip), `앞에 있는 체크아웃`, or `백로그가 있는 첫 프로젝트` when none of them keeps a backlog (B38).
Tab from the title walks the projects of that device that keep a backlog, resetting the destination to Local; Shift+Tab moves focus back to the explicit destination controls.
A project of a device the core dials has none and is never offered, and with no project to offer the input reads `백로그를 둘 프로젝트가 없음` and Enter does nothing.
Quick add defaults to Local, independently of the project's older Issue source preference.
GitHub requires an explicit destination choice, with the canonical repository and public, private or unknown visibility shown before Enter.
Only the typed title is sent to GitHub; neither the session request nor its answer or body is copied there.
Enter makes the item; the input locks as `만드는 중` until it exists, and a failure keeps the typed title with one line of why and `Enter로 다시 시도`, which names the same add, so the issue is made once (B41).
A failure no retry can change hands the input back with its reason: the title can be edited, Tab chooses another project, and Enter makes a new add.
Once made, `<project>에 이슈 #N 만듦 · 보기` or `<project> 백로그에 메모 L-N 저장 · 보기` takes the input's place for about 2.4 seconds and the input closes; `보기` opens the item in the Overview's 백로그 (B40).
Escape or a click outside closes it without making anything, and closing returns the keyboard to where it was, a terminal included, which loses no input meanwhile (B40, B42).
Pasted text with line breaks joins into one line and stops at 256 characters (B42).

### Projects

Projects is one row per project of the device (B48).
Its top line is `<device> 디스크 여유 X / 전체 Y · 프로젝트 합계 Z · 정리하면 W 확보`, the free space in the warning colour below 10 GB (`LOW_FREE_BYTES`, the cleanup sheet's own threshold), and a small `계산하는 중` while the sweep runs, the sizes in mono and the words in the body font; a device the core dials has no top line (B47).
A row reads the project's name with its GitHub mark (a Git project whose issues are not on GitHub has the folder-with-branch mark) or `폴더`, `최상위 태스크` (a colour bar and the counts that are not zero among `내 차례 N · 작업 중 N · 대기 N · 읽을 것 N`, `쉬는 중 N` when all four are zero, `태스크 없음` with no task), the backlog's `N ›`, the disk, `처리할 일`, the last activity and `열기 ↗` (B48).
The backlog's `N ›` opens 백로그 on that project, and `열기 ↗` closes the Overview and opens the project's most recent checkout.
`처리할 일` is `머지됨 N → 정리` while the project holds merged checkouts and empty otherwise; pressing it opens the disk cleanup sheet on that project's finished checkouts (B49); a project of a device the core dials says `머지됨 N` with nothing to press, since its cleanup is that device's.
Projects that rest with nothing to clean fold at the bottom into `조용한 프로젝트 N · X GB ›`, which opens in place (B50).
The disk cell is a bar and a number: the bar's length is measured against the device's largest project, its purple share is what a cleanup frees (the build cache and dependencies of finished checkouts), its tooltip lists build cache, dependencies, Git, worktrees and the rest with `정리하면 N GB`, and the number opens the disk cleanup sheet on that project (B51).
A folder project has its total alone, with the tooltip `폴더 합계`, and no sheet.
Pressing the `디스크` head orders the rows by size, the quiet ones unfolded among them, and pressing it again restores the order (B52).

While the tab is on screen the core measures the device's projects one at a time in the order the tab shows them; a measured cell keeps its last value dimmed with a small spinner beside it, and a cell never measured since the app started reads `-` until it fills (B53).
Leaving the tab starts nothing more, and a measurement stays fresh for ten minutes, so returning within them shows it at once and returning later dims it and measures again; choosing another device measures that device's projects (B54).
A project whose measurement fails or runs out of time keeps its last value (or `-`) with ⚠ and one line of why in its tooltip, and the next project's measurement goes on (B55).
A project of a device the core dials is not measured: its cell is empty and nothing spins (B56).

A row opens the project home (`web/src/OverviewProjectHome.tsx`) within Projects.
It retains the project's path, last activity, Open, New agent, actual activity, source preference, storage, cleanup and registration settings.
Beside those controls it lists the project's actual sessions and checkouts, and links to Work, PR, Backlog and History with the same canonical project scope.
Back returns to all projects; opening a checkout closes Overview and uses the existing device-qualified Workspace route.

### History

Web owners are `web/src/OverviewHistory.tsx`, `web/src/overviewHistoryState.ts` and `web/src/RequestHighlight.tsx`; the source is the existing session-work ledger.
History initially searches original retained operator requests, including requests saved while summaries were Off or failed.
Generated titles and goal flow names are an explicit additional search scope, and a flow name match opens that session's record (PRD session-record-goal-flow B32); no raw copied-transcript index is restored.
Project scope means the immutable original project recorded for the session, never its current checkout, branch or guessed title.
Device, original project, agent, status and time filters apply before a fifty-result page is selected.
The query is literal text of at most two hundred characters; each session shows at most two matching snippets and names further matches.
The UI keeps the current page and a bounded cursor history, with loading, empty, failed, disconnected and retained-offline states kept distinct.
Typing uses one cancellable debounce and stale query or connection replies cannot replace the current results.
Selecting a saved request opens the record's Requests, unfolds it, centers its exact saved offset and highlights the literal match.
A request that retention removed says it is unavailable; the record never substitutes another request with similar text.
Back restores the list's query, filters, page and scroll, and returns keyboard focus to the selected row.

### Ways in, and the views it replaced

The breadcrumb's project name, a cross-project chip and a Recent Panels project open the Overview's Projects on that project's device with the project's panel beside it (PRD sidebar-task-lens B41).
An issue or a memo from ⌘K, a session record or a missed line's `· 백로그 #N` opens the item in 백로그 while it is not started, and once it is shows its task's row in the sidebar's 태스크 list with the root's record as a card tab on a desk, or in the Overview's panel at Home (PRD sidebar-task-lens B40); a pull request opens its card as a desk tab.
A pane head's agent tree button shows that agent's row in the sidebar's 태스크 list, unfolded and selected, with its record as a card tab on its tab's desk, and no Overview opens (B40).
A link panel's `대화 보기` and parent line open that session's record, as a card tab on the desk in front when a Workspace is in front and otherwise in the Overview's panel (B58).
`⇧⌘A` and the `Agents overview` command are gone, and no menu or shortcut list names them (B59).
The Overview starts on Work when the window loads and keeps the tab chosen while that window runs; obsolete Home places resolve to a current view rather than an empty screen.
The old copied Conversation history and its index remain removed; retained-request History follows the session-work retention choice described in [Project sessions and Memory](../ARCHITECTURE.md#project-sessions-and-memory).

## Tasks, card tabs and the PR list

Moved to a private document: `docs/tasks-and-pr-list.md` in with-hide/hide-private.
A 태스크 row whose agent opened a View the operator has not looked at draws that View as a chip on a line of its own under its line, in both views, a child's row in an opened tree too, in 작업 중 while its agent works, in 읽을 것 once it stopped, and in whatever group the row stands in once read: the unseen dot, its file mark, its name and `외 N개` (`LookChip`, `web/src/components/linked-view.tsx`; operator decisions 2026-11-21, 2026-11-23).
The 태스크 list's 내 차례 is the group, as the 프로젝트 list's: a question, approval, block or decision the operator read leaves it and rests in 쉬는 중, where every row stands newest first by the time it shows, a read ask by its ask and the others by their latest prompt (operator decision 2026-11-26, replacing the read asks first of 2026-11-23), with the turn mark dimmed to `--opacity-read-turn` as the 프로젝트 list dims a read one, its question as a resting row's grey line and its View chip, under the head `쉬는 중 N` with no count of its own; a working row adds no question count (operator decisions 2026-11-12, 2026-11-23, 2026-11-24; the core stands them, `tasks::Standing`, and the phone's 쉬는 중 keeps the same order).
작업 중 stands its rows, working and waiting alike, by the operator's latest request, newest first, and a row with none after them by its latest change, so a turn's end or a wait never moves a row there and only a new request brings one to the top (operator decision 2026-12-06, replacing working before waiting and most recent first; `tasks::Standing`, the phone keeping the same order).
An automation's run the operator looked at after it came to 내 차례 rests in 쉬는 중 too, as a row of its own among the tasks by when it ended, counted in `쉬는 중 N` ([The automation screen](automations.md#the-automation-screen); `restingRows` in `web/src/taskList.ts`).
A turn the agent ends with news under a read question, a finish, work left, a block or a new question, is listed as that turn, with the read question counted behind its line as `외 N건` ([status-model.md](../status-model.md#a-question-still-waiting)).
A row whose only call is the View draws the chip too, under the agent's own line (`끝남 · …`), its mark staying the turn; an external tool's question on such a row is the tool's and no line of the operator's, so the row then says nothing beside the chip.
A row whose change of state moves it to another group, or to another band of its project in 프로젝트별, slides there from where it stood while the rows it passes make room, and lands with a light that fades; one that leaves a folded `쉬는 중` comes out of the fold's own line, and its mark changes colour and fill on the way (`ListMotion`, `web/src/components/list-motion.tsx`; operator decision 2026-12-03); a reduced-motion setting moves it at once.
One change moves once (operator decision 2026-12-06): only an element whose place in the order changed slides, the row that moved and the rows it passed, so a row that only shifted because a line came or went above it (a result line, a question line) lands at once, and a slide still running finishes its course unless the next change moves that element again.
Pressing the row, or its number, goes to the agent's pane only and opens no View; pressing the chip opens the View in focus mode with the keyboard on it ([Focus mode](areas.md#focus-mode)).
The 태스크 list's 내 차례 draws the missions that are their own Needs You item with the same row and choices as the 프로젝트 list's Needs You, counted in its head with the tasks; with-hide/hide-private `docs/tasks-and-pr-list.md`, 내 차례, says where they stand.
Its 내 차례 lists what the front device's tile counts as the 프로젝트 list's Needs You does, by the same operator decision of 2026-12-03 ([Sidebar hierarchy](sidebar.md#sidebar-hierarchy) for the rule; `elsewhereTasks` in `web/src/taskList.ts`); the same private document says where they stand in each view.

## Code hosts

A project is read from the code host its remote names, GitHub or gitlab.com; `docs/ARCHITECTURE.md`, Code hosts, owns how the core picks the host and what each one declares.
Every screen that names a project's pull requests takes the host's look from `web/src/codeHost.ts`: its mark, its name, its word for an item (`PR`, `MR`) and its number form (`#12`, `!12`).
A number is drawn from the reference the core carried for it, never parsed from or built into an address on the screen; a place that has no reference and no host keeps `#12`.
The words Hide gives its own lists stay Hide's: the Overview's `PR` tab and its counts read `PR` for a gitlab.com project too.
An action the host does not offer is not drawn, not drawn disabled: on gitlab.com today a card has no hand-over, merge queue, branch update, linked issue or new issue, and its Merge appears only once the host declares the merge.
Hide AI follows the same rule: for a host that files no issues, such as gitlab.com today, a suggestion that would leave an issue shows no `GitHub 연결 필요` hold, and Settings › Hide AI draws no GitHub signals row.
A line about a read names the host and its program (`glab 로그인 필요`, `GitLab 읽기 실패`), and a line about one pull request calls it what its host does (`MR`), except two rare notices that keep main's words on both hosts: the card or phone page of one no longer listed, and a merge that met a moved head.
A mission names every change request it holds or raises by the reference the core carries beside the number: a node's own, held in the project's list or not, the one it is stacked on, the one a waiting node waits on or whose CI it waits on (`!44 머지되면`) and the one a raise or a held cell is about (`계획에 없던 MR !50`), on the map's cards and its summary, the node panel and its record, 내 차례, the reasons and the phone's steps; the words of a stack's destination name the host's item before its plain number (`MR 40`), and a core that sends no reference, or one that has not read the project's repository yet, reads `#n`.
The host mark among a project row's buttons in the sidebar opens the repository its last read named, on that host; a project no read named yet has no mark there.
With GitHub as the only host, every screen reads as it did before hosts.

### Settings › Remote repositories

The tab lists one row per host: GitHub always, and GitLab only while a gitlab.com project exists.
There is no switch to turn a host on or off.
Each row says whether its program (`gh`, `glab`) can read the host now, and a row that needs a sign-in shows the program's sign-in command to copy.
Check again reads every project again.
When a host cannot be read, the PR list keeps the other host's items and marks its head with that host's reason, and the phone's PR tab says the same line under its head.
