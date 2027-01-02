# Navigation, search, keyboard shortcuts and overlays

- Code: `web/src/recent.ts`, `web/src/areaCycle.ts`, `web/src/keyboard.ts`, `web/src/SearchPalette.tsx`, `web/src/search.ts`, `web/src/Palette.tsx`, `web/src/shortcuts.ts`, `web/src/shortcutLabels.ts`, `desktop/src/main/menu.ts`, `web/src/components/ui/context-menu.tsx`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Recent navigation

Web owner: `web/src/recent.ts`, `web/src/areaCycle.ts`, `web/src/viewFocus.ts`, `web/src/keyboard.ts`, and `CycleOverlay` in `web/src/Overlays.tsx`.

Recent place or View tab cycling (⌃Tab / ⌃⇧Tab in the desktop app, ⌥` / ⌥⇧` in a browser) follows where the keyboard is.
In a View area it walks the tabs of that exact area that its strip draws, in recent-use order; in focus mode that is the left pane's tabs and what the operator opened during the mode, never a tab folded under `다른 것 N` ([focus mode](areas.md#focus-mode)).
The View scope includes device, checkout and area ID, so an Agent area with the same ID or another checkout cannot widen it.
A document, diff, View tab bar or visible native browser page names its View area.
Everywhere outside a View area it walks the places the operator has been, in recent-use order (issue #301): the agent panes the keyboard has been in, one row per pane across every device, project and checkout; the missions whose detail the mission screen showed; the automations whose detail the automation screen showed; each bot's room in Desk, a place of its own named and faced as that bot, `Hide Bot` under it (PRD Hide Bot 2 D-19; operator decision 2026-12-04), so after bot A's room and then bot B's the cycle walks B, A and then the pane before; and each thread the operator has been in at a room's right, a place of its own beside its room (operator decision 2026-12-18). The order survives a reload, quitting the app and a daemon restart.
In a bot's room the place is the thread open at its right, and the room itself while none is (`deskPlace` in `web/src/areaCycle.ts`); a new thread being written is not one yet.
A room left for one of its threads gives the thread its spot in the order (`record_place_visit` in `hide-core/src/runtime/recent_places.rs`), so the chord from a thread opened through its room goes back to where the operator was before the room, as it did when the room was one place.
A list is where the operator picks a place, never one: the Overview, the mission table and the automation table are no rows, and neither is an automation's form, a View display or a project.
A terminal pane in a tab an Agent area of the Workspace in front draws (its normal tab or a delegated child's canvas), or that area's tab bar, puts the keyboard in the Agent area; from a tab bar the pane in use is the one the core focuses in that tab.
A place joins the order the first time the operator is on it, and a commit's passing frames on the way to its place are not visits; a mission joins once the operator moves on from it, to another place or by a commit to another mission, so ↑ and ↓ through the mission screen's list record only the mission they stop on, which reads as the first place until then; a pane that closes, a mission or automation the core no longer lists, a deleted bot's room and its threads, a deleted or swept thread (each leaving the core's order too), a thread whose line the page does not hold, and Desk switched off are no longer rows.
A pane row is titled by the agent it runs, with the place as Recent Panels names it and `Terminal` beneath, and the agent's status mark; a pane running no agent is never a row.
A mission row is titled by the mission, with its project, `미션` and its state's pill word beneath (`herdr-ide · 미션 · 진행 중`) and the mission screen's mark; an automation row by its name, with `자동화` and its runs not looked at beneath (`자동화 · 안 본 회차 2개`) and the automation row's mark; a bot room's row is the bot's name and face, with `Hide Bot` beneath, or that it holds an unread reply; a thread's row is its number and title as ⌘K names it (`#7 로그인 오류 원인 찾기`) with its bot's face, and its bot beneath (`Hide Bot · 스레드`), or that it holds an unread reply.
From a pane running no agent, a mission or automation table, the sidebar, tools, search, Settings, a dialog, Main or Overview, the first chord lands on the most recent place; from a place (an agent pane, a mission's or an automation's detail, Desk) the cycle starts on it and the first chord lands on the place used before it.
Outside the Agent area, opening the cycle neither invents a pane origin nor records the underlying pane as visited.
The Overview modal and page supply no origin; their first cycle chord selects the most recent place, even with a Workspace View owner underneath.
Escape cancels the cycle and keeps Overview; committing closes Overview and brings that place forward.
A focused View area keeps its own scope even when it has zero or one tab or its target retired; it never falls through to places.
With the keyboard in a Hide Bot thread's left, drawn beside the thread at the room's right (a session opened there, the thread's desk and its tabs, a page of that desk, its list or file tree), it walks that left's items alone, as a focused View area walks its own tabs (operator, thread #94, 2026-12-11, replacing the decision of 2026-12-10, thread #66, which also took the chord in the thread's conversation; `threadScope` and `threadCycle` in `web/src/areaCycle.ts`): each session opened at the left that a row, a card or a record still names, unless `×` cleared its ended line from the list, and every tab of its desk; the thread's conversation is no item.
They come in the order the operator used them in that thread, the one in use first, then the tabs never used in the desk's order; with 볼 것 all at the left no item is in use, and the first chord lands on the one used last.
Each thread keeps its own order for the page's life, at most 64 items a thread and 32 threads (`observeThreadItem` in `web/src/recent.ts`); the keyboard landing in an item (a session's terminal or box, a tab of the desk) and a session opened at the left, wherever the keyboard is, are its visits, while a press in the list or the file tree beside them is not, since they are where an item is picked.
Whether the keyboard is in the room's left is recorded as it moves, as the keyboard owner is (`keyboardInDeskLeft` in `web/src/viewFocus.ts`), so the keyboard falling to the page when a session at the left gives way still counts as the left; the thread's conversation and its reply box, the room's chat, the sidebar, the bot settings or an automation at the right, and a folded left are outside every left, and there the chord walks the places, where the bot's room and the thread at its right are each one.
Releasing on a session opens it at the left as its row in the thread's list does, on its terminal, or gives the keyboard to it where it already stands; on a tab, brings it to the front of the thread's desk with the keyboard, as its browser line does.
A left's items with nowhere else to go do nothing, never the places; another thread at the right, the room left, the left folded or the thread's desk losing a tab while the chord is held ends the cycle or drops that row, as a View area's does.
With no place visited, or no other place besides the one in use, the place cycle is a no-op.
Holding the chord's actual modifier freezes the order and scope and previews in Recent places or Recent View tabs without moving the committed tab, layout, screen or keyboard owner.
Repeated forward and backward chords walk that frozen order; Escape or losing the window cancels without a selection event.
Releasing the modifier on a View tab commits one in-place selection; on a pane it brings the pane's device, project, tab and pane forward with one event, as choosing it in the Agents list does, and the pane receives the keyboard; on a mission it shows that mission's detail on the mission screen as a row of the screen's list does (a mission of another device brings the device forward first); on an automation it shows that automation's detail; on a bot's room it shows that room, its right side as it was left except a thread there, which closes, the cursor then in its conversation's box ([Hide Bot's threads](hide-bot.md#the-room)); on a thread it opens that thread at its room's right with the cursor in its box, as a press on its line does.
Closed or moved View tabs leave the frozen candidates; removal of the origin area or checkout cancels, and no other area replaces it.
Places that stopped being rows leave the frozen candidates; a highlight that left moves to the next surviving place, and with none left the cycle ends.

Global Recent Panels is a separate, named command, unbound by default and assignable in Settings alongside the Agent pane and View tab commands.
It walks every unified surface in recent-use order across projects, checkouts and connected devices: terminal tabs, View files, diffs and browser displays, plus the single Overview page.
The Overview modal creates no Global Recent Panels visit.
An Overview page revisit moves its single device page row to the front; its tab, device and filters remain page-local, and a removed device retires its page row.
Recent Panels holds no Project Overview row, since that screen is gone (PRD overview-device-tasks B61).
A Global Recent Panels commit shows an Overview at once or brings one Workspace surface forward with one event; a View target also receives the keyboard.
Menu and palette invocations of either family select the next or previous valid target immediately, with no held modifier or second selection.
A bound Global Recent Panels chord keeps the same hold, release and cancellation behavior.
Recent Projects (⌥Tab / ⌥⇧Tab) walks the projects and every bot's room in the one order they were last in front, titled `최근 프로젝트 · 봇` (operator decision 2026-12-22); it restores each Project's last Workspace surface, never its Overview.
A bot is one row, as a project is, with its name and face and the thread its room comes back with beneath (`#8 …`), else `Hide` or that it holds an unread reply; choosing it opens the room as its sidebar tile does, a thread left at its right staying there.
In a bot's room that room is the first row, so one chord goes back to the project the operator came from.
Projects and then bots not used yet follow the used ones, and no bot is listed while Hide Bot is off.
Both global lists and the place cycle carry a device chip on a row outside the device in front (a pane or a mission of another device; an automation and Desk are the core's own and carry none) and move the rail, sidebar and center together when committed.
The session uses one bounded recent-surface history; the View area cycle filters it and appends normal area tabs not yet visited.
The place cycle reads the core's order of place visits (`ui_state.recent_places`, saved with the UI state); the page decides what a visit is and reports it with `place_visit`, and the fifty most recent places are kept, shell panes included, since an agent may start in one later; a state folder an earlier build wrote loads its pane order (`recent_pane_ids`) as pane places.
Until the core's order moves after a report, the page puts the place it reported first, so a cycle opened before the echo arrives starts where the operator last was.
The shown tab of the recorded keyboard area is the current visit, including native browser pages; intermediate commit frames are not visits.

Reopen Closed Tab is disabled when the session-local recent-close stack is empty or a restore is already running, and restoration works regardless of which surface currently owns focus.
Pressed while this machine's newest close is still being confirmed, it is accepted and waits: the closed item reopens as soon as the engine confirms the close, and nothing reopens if that close is refused or fails, or if another close starts first.
Restoration is one action with no confirmation: an in-flight pane shows inline progress, and a restore without a target pane shows a compact inline warning.
Missing cwd, an unavailable prior conversation, a missing file, and a retryable failure all use the same inline notice vocabulary, without a banner, card, or modal.
A definitive close refusal removes its reserved reopen entry, while an unconfirmed result keeps the entry and explains inline that Hide could not determine whether the item closed.
With no other project or tab available, navigation keeps the current selection without a modal; selecting an empty project shows its existing empty state.
Automatic pruning and concurrent-selection recovery use structured diagnostics without a modal.

The project identity is scoped by device, following the sidebar's Project > Workspace > Agents hierarchy; two checkouts of one repository share a project cycle, and panel history is one order over every project, narrowed to a project for its own last-surface lookup.
Both the recent-panel and project switchers show at most nine rows around the highlight.
Project rows show the last surface and checkout, and bot rows the thread they come back with; panel rows show their project and checkout (collapsed to the checkout alone when both share a name) and their surface type.
A row's device chip follows its detail line, truncated before it would crowd the detail, with the status mark, title and checkout intact; a device absent from the registration map is named by its actual remote ID rather than presented as local.
Every device chip on an agent, a child or a descendant names its machine as the device rail does (`machineName`): the window's own machine is This Mac whatever name the core registered it under.
A panel row whose tab holds exactly one agent pane is titled by that agent's identity with its status mark; a tab with no agent or several keeps the tab label.
Recent Panels and Recent Projects history is session-local and retains only existing projects, bots and surfaces; a deleted highlight moves to the next surviving entry without reordering the held cycle, and if none survives, the cycle cancels and keeps the current selection.

Next tab and Previous tab (⇧⌘] and ⇧⌘[ in the desktop app on macOS, Ctrl+PageDown and Ctrl+PageUp on Windows and Linux) choose the tab beside the one in use, in the order its tab strip draws, wrapping from the last tab to the first and back, as every browser, terminal and editor does.
They step through the tabs the strip of the View area that holds the keyboard draws, so focus mode's folded tabs are passed over, and otherwise through the Agent area in use, the strip ⌘1-9 numbers; the choice is the one a click on that tab makes, and the keyboard follows it.
A strip with one tab stays as it is.
There is no overlay and nothing to hold: ⌃Tab stays the recent-use cycle.
A browser tab has no default chord for either, because Chrome keeps both pairs for its own tabs; Settings, Shortcuts can bind them there.

## Search keyboard navigation

Web owner: `web/src/SearchPalette.tsx` (⌘K), `web/src/search.ts`, `web/src/searchStart.ts`, `web/src/recent.ts`, `web/src/relations.ts`, `web/src/searchDetail.ts`, `web/src/searchGithub.ts`, `web/src/Palette.tsx` (⌘P and the diff palette), `web/src/components/sidebar-header.tsx`; core owner for the GitHub search: `hide-core/src/runtime/issues.rs`.

⌘K finds things to open and offers commands to start a session and open a URL.
On the web, the Search half of the sidebar's top line, which shows `Search` and the bound chord, opens the same palette Command+K opens, and the query row carries an `Esc` keycap.
Its own wide layout is a list on the left and the highlighted row's detail on the right, one and a half times the width ⌘P, the shortcut sheet and the start panel share; a dialog under 800 px, too narrow for both, draws the list alone.

### What a query finds

A nonempty query also searches saved session goals, goal flow names and original requests in a separate `세션` group, including ended sessions within Copied history.
Enter on that group opens the record in Tools; the existing Agents group still opens the live agent.
With summaries Off it searches saved raw requests only, without generated goal or flow matches.
The core's bounded local record search runs independently of other groups, drops an answer for an older query and makes no GitHub request while typing.
The session group carries its current loading or failure state; a successful search with no session matches draws no group, preserving the palette's existing no-match state when no other kind matches.
The creator-session action in an output panel opens the same record.

A query finds an agent, project, checkout, device, issue or pull request by name, and an issue or pull request by `#number` (`#273`, or `273`); an exact number match lists first, as its own row, issue and pull request separately.
After them come the agents the core links to a pull request of that number (its session made it or its branch has it; every one the core links, a merged one included, which is more than the agent's PR mark draws), in `Agents` on every device, so `#275` reaches the agent that works on pull request 275 though no word of its row holds the number; an issue's number brings no agent.
An agent is found by its title, by the name the engine knows it by (`hide agent spawn --name`), by its place and by its state sentence; the core carries that name on the agent row (`given_name` on the wire), on this machine and on a device alike, and leaves it out when the engine has none or has only a name Hide made up from a pane id (a task's `hide-claude-w9j-p52`, a wake's or a fork's), which would print the id the rule below keeps off every row.
A query holding `:`, as every pane's id does (`w9J:p52`, as Copy name and ID carries it or `$HERDR_PANE_ID` gives it), lists first the agents whose id holds it in its case, on every device, the whole id before longer ones (`:p5` lists `w9J:p5`, then `w9J:p52`); without a `:` no id matches, and no row prints the id.
Only digits in the query match a number by substring on other rows.
Search groups together its matching issues, pull requests, agents, projects, checkouts, devices, missions, automations, and the start-session command.
It adds threads and bots while Hide Bot is on.
Each of these groups stands where its best result ranked and keeps its results in rank order.
Matching saved sessions and results from a requested GitHub search follow those groups.
Every group shows its first four results, so each kind that matched is on the first screen, and folds the rest under one `N개 더 보기` row in the fifth place (operator decision 2026-12-05; `foldTypedSections` in `web/src/search.ts`).
The count is every match the window holds: no cap cuts the ranked list before it is grouped, since folding keeps what is drawn short and only the operator's ↵ draws a whole group.
↵ on that row unfolds the rest below it in place and the row reads `접기`, which folds them again; a group stays unfolded while the palette is open.
A result a pane id or a number names exactly leads its group, a GitHub result too, and is never folded however many there are; `명령` is never folded.
For a mission in a bot's own folder, search, its detail and the recent list show the bot's name in place of a project or path.
A mission is found by its title or its project, with its progress and project under it and its device's chip when that device is not in front; ↵ opens it as a mission chip does (`openMission`), its map as a card with its checkout brought forward, on the mission screen when no list holds that checkout, and as a card on Desk's desk over Desk.
An automation of this window's core is found by its name or its schedule, with its mark, its schedule under it and why it is paused at its end, and opens on the automation screen.
Search covers every connected device; a result not on the device in front carries that device's chip after its title, and choosing it brings that device forward with it.
On this computer's own window `Agents` also lists the Needs You and Done rows a connected computer that runs its own Hide told of its own agents (`peerAgentEntry` in `web/src/search.ts`), found by title, place and why it waits as any agent is, and by the pane id that computer knows it by, with that computer's mark and chip, except in Desk's ⌘K, which lists none; choosing one opens it as its row in the sidebar lists does, on that computer's screen with the agent's pane chosen, or that computer's tile in a window that draws no screen of it (`openComputerAgent`, D-78). The other agents that computer runs are not listed, since it tells this one only those rows (`docs/INSTALL.md`, What each system supports).
An agent row is the agent's status mark, its title, and under it its name, place and state (`observer-instant-pane-topology · hide › main · Working`); a name the title already reads as, ignoring case, or no name at all draws nothing for it; an issue or pull request row carries its number, state and, for a pull request, its CI.

`브라우저에서 URL 열기` is listed first while the query is a web address: one written with `http://` or `https://`, or a loopback host a dev server runs on (`localhost:5173`, `127.0.0.1:3000`), read by the same rule as the View address field (`addressUrl`); any other text is a name to search.
Enter opens the address as a browser display in the Workspace in front, in its active View area, as New tab does.
Pages are drawn by the desktop app, so in a browser tab, and on a screen with no Workspace in front, the row stays listed, dimmed, with the reason under its title, and Enter does nothing.

`스레드` matches a thread by title, exact number, first-post excerpt or the words of its open question, using the window's snapshot.
A thread result shows its bot's face and tile dot, number and title, bot name, its state's word (`작업 중`, or `새 답글` while it stands in 읽을 것 at rest or over a session at work) and last activity, and Return opens the thread.
When the thread has an open question, Return focuses its reply box.
`봇` matches bot names, and Return opens the room.
Typing filters in-memory bot and thread rows without reading thread bodies or asking for more rows.

### What an empty query shows

The list starts with at most three lines from the sidebar's `내 차례`, in the same order, including a bot's question.
A bot question opens its thread with the reply box focused.
A connected computer's line opens on that computer, as in the sidebar, including when empty search is opened over Desk.
The group is absent when there is no line.

`이어서` shows the five sessions, bot threads and bots' own conversations the operator last asked something of, in one list, the last asked first (`마지막으로 시킨 순`, operator decision 2026-12-22).
Only the operator's own words count: a letter or another agent's request to a session, and an automation's, another bot's or a connected program's message in a thread, move nothing, and what was only looked at is ⌃Tab's to go back to.
A session's time is its last request the core reads as the operator's (`request.request`), a thread's the row's `operator_at_unix_ms`; both are the core's saved record, so the order survives a reload and a restart.
A thread kept from before that time was, when the operator opened it, stands by when it last moved until they write in it again.
A post placed in a bot's room with ⌘↵ is its thread's, never the bot's conversation's as well.
A session's line leads with its status mark and a thread's with its bot's face; then come the title, the project and checkout or the bot, the state's word and how long ago it was asked.
A bot's own conversation is a line by the bot's name with `대화` beside it, and Return opens its room on the conversation.
The conversations in front as ⌘K opens are left out (the pane in use, or in a bot's room the thread at its right or else the bot's conversation, and a session at its left), and so are the lines of `내 차례` above; over Settings or the Overview none is in front.
A delegated session or a bot thread's session the operator wrote to folds into the line of what started it as `↳ n`.
Branches are not listed: the project's own group below holds them.

`봇` shows the bots as chips with their sidebar tile dots.
Return on a chip opens its room.
The heading uses the front project's name, followed by its PRs and branches, the one in front among them, up to three with a row to expand the rest in place.
The heading shows the branch and PR counts.
The project group leaves out checkouts and associated PRs for branches a mission assigned to its own change nodes on that device.
It keeps checkouts with no creation owner in the window's snapshot, including existing branches used for a delegated session.
The project group is absent when there is no front project or no eligible row.
`명령` offers `새 세션`.
There is one list and a typed query replaces its empty groups.
The empty list sets the height of both columns up to the scroll limit, two rows past a typed query's height so the five lines of `이어서` leave `새 세션` in sight, leaving 6 px between its last row and the footer.

### The detail

The highlighted row says what it is with the facts the snapshot carries and no others (a missing value has no line): a pull request's review, branch and the issues it closes, an issue's owner checkout and closing pull request, an agent's checkout, the pull requests the core links to it (`#275, #260`) and last words, and `N분 전 읽음` for the GitHub-backed ones.
A pull request or an issue with sessions in the link record adds the count the record summary carries (PRD link-graph B35).
Under `관계` it shows the highlighted item’s related issues and checkouts, including their PRs and session lineage, when it has more than itself.
The thread preview shows its first post, last available reply line and reply and session counts.
The footer line says what ↵ does and has 6 px of padding above and below its key hints.

### GitHub

Typing never calls GitHub.
Opening ⌘K asks once per app run for the project in front when nothing has read it (one of the core's own, or one of a node that dials the core; never a dialed device's), and a checkout row shows a spinner while that read has no answer and a warning mark with the last value's age when it failed; the reason is in the log.
A query with a GitHub project the core reads (its own or a node's that dials it) offers `GitHub에서 "…" 검색`; choosing it sends one `github_search`, and the row shows a spinner, then the pull requests and issues GitHub holds under `GitHub` (an exact match to one already held is not listed twice), `GitHub에도 없음` (or `검색 결과 없음 · 일부 저장소만 검색` when the core covered only some of the projects), or `GitHub 검색 실패 · 다시 시도`.
A pull request's row, held or found on GitHub, leads with its PR mark without the number and says its state in the muted word; a found one's state is the core's (`pr_state`), as a held one's is.
The query's words match like a search box, and a query is capped at 200 characters.
The same query already searching is not started again, and an answer for an older query is dropped.
Search targets use confirmed project repository choices and valid catalog repository names; an unknown or malformed local name is resolved by the worker, while a node project without a valid name is left out.
Choosing a GitHub result opens it in the browser.

### Keys and results

Up and Down move the selection in display order, stopping at either end, while typing continues in the query field.
Return opens the highlighted result through the existing agent, checkout, Overview or Pull requests actions (an issue or memo opens the Overview on the device that holds it, at the item in 백로그 while it is not started, and once it is, at its task in the sidebar's 태스크 list with its record, and a pull request opens its PR card); Escape closes the sheet.
The selected row scrolls into view.
Filtering preserves a surviving selection by identity; a retired selection moves to the first remaining result.
Empty results have no selection, and arrows or Return require no modal acknowledgement.
A stale result is checked against the live result set before execution.

### File search

⌘P lists what hided's index ranked for the typed query, with the same focused query field and first-result selection, and never executes results from a previous query or checkout while its asynchronous index is updating.
The index follows files made or removed after it was built, on this machine and on a device: opened five seconds or more after its last walk, ⌘P lists the old files at once and says `Indexing…` only while it has none, and the list updates in place when the new walk lands.
↵ opens the highlighted file; ⌘↵ opens it beside the active View area, and the footer hint says so.

## Keyboard shortcuts per system

Web owner: `web/src/shortcuts.ts` (the registry, the rule and its exceptions), `web/src/keys.ts` (terminal keys), `web/src/shortcutLabels.ts` (every chord a screen prints), `web/src/keyboard.ts` (the window listener); desktop owner: `desktop/src/main/menu.ts` (the menu's accelerators); test owners: `web/src/shortcuts.test.ts`, `web/src/shortcutsDoc.test.ts` (fails when the Every command table below and the registry disagree), `web/src/keys.test.ts`, `desktop/src/main/menu.test.ts`, `web/e2e/korean-input.spec.ts` (Hangul composed through the browser's input-method path: the ⇧↩ order and a composing Escape), and `web/e2e/chords.ts`, through which every web e2e presses its chords as the runner's system does.

The rest of this document writes chords as macOS has them; this section is how Windows and Linux press each one.
Which system applies is the one the operator types on: the desktop app's, or the browser's for a browser tab, whatever system the daemon runs on.

### The rule

On Windows and Linux every ⌘ is Ctrl+Shift, as in Windows Terminal, GNOME Terminal, WezTerm and kitty, so a plain Ctrl key reaches the shell and the agent CLIs (Ctrl+C, Ctrl+R, Ctrl+W, Ctrl+K, Ctrl+D and the rest); the only plain Ctrl keys the app takes are text size and, in a browser tab, the ones Chrome keeps for itself.
A ⇧ or ⌥ that a macOS chord adds to ⌘ makes it Alt+Shift there, the layer Windows Terminal puts its panes on (Alt+Shift+D splits a pane there too): ⌘T is Ctrl+Shift+T and ⇧⌘T is Alt+Shift+T, so no chord needs more than three keys.
The chords the rule puts on that layer take no key a shell or an agent CLI documents: readline reads Alt+Shift+B as Alt+B (`do-lowercase-version`), so Alt+B, Alt+D and Alt+T still reach the shell and Claude Code.
None of them is a key Windows, GNOME or Chrome lists as its own, except Chrome's Alt+Shift+T (below).
Windows can be set to switch the input language on Alt+Shift, and a Linux layout can be too (`grp:alt_shift_toggle`); a chord still runs there, because chords match the physical key, but whether the layout switches as well is unconfirmed on a real Windows machine.
A chord without ⌘ is the same keys on every system: ⌃Tab is Ctrl+Tab and ⌥1 is Alt+1, so those Alt chords take keys a shell reads as Meta, as they do on a Mac whose terminal sends Option as Meta.
Chords are written in words joined with `+`, in Windows' order Ctrl, Alt, Shift, as Windows Terminal writes them, so every chord the rule makes begins with `Ctrl+Shift+` or `Alt+Shift+`.
AltGr types a character on Windows and Linux layouts (Windows reports it as Ctrl+Alt), and a key pressed with it is never a chord.
A stored chord set keeps macOS chords, so a set a Mac saved means the same keys through the rule on Windows and Linux, except that ⇧⌘X, ⌥⌘X and ⌥⇧X are all Alt+Shift+X there, so a set binding two of them, or binding one onto a default that is another, is refused whole and the defaults run, and a chord recorded there as Alt+Shift+X is stored as ⇧⌘X; on those systems a desktop pane chord needs Ctrl+Shift or Alt+Shift, a browser chord Ctrl or Alt, and the Windows or Super key is refused because the system keeps it.

### Exceptions

Each exception has a dominant convention on Windows and Linux, or a chord the system keeps, behind it.

- Text size is Ctrl and =, - or 0, as in Windows Terminal, GNOME Terminal, WezTerm, VS Code and every browser.
- The tab beside is Ctrl+PageDown (previous Ctrl+PageUp), as in Chrome, Firefox, VS Code and GNOME Terminal; the rule's Ctrl+Shift+] would be a chord no one there knows.
- The recent project cycle is Ctrl+Shift+` (previous Ctrl+Alt+Shift+`): Alt+Tab is the system's window switcher on Windows and Linux and never reaches an app, so the cycle moves to ` under the rule, the key macOS keeps for its own window cycle.
  Going back adds Alt to the Ctrl+Shift the cycle already holds, the one four-key desktop chord: a held cycle commits when its Ctrl is released, so the rule's Alt+Shift+` could not step back inside it, and GNOME keeps Alt+Shift+` for switching between an app's windows.
- In a browser tab, Reopen closed tab is Ctrl+Alt+Shift+T: Chrome keeps Alt+Shift+T to focus its toolbar, which keyboard users rely on, and the macOS browser chord ⌥⇧T is those same keys there.
- In a browser tab, Switch sidebar list is Ctrl+Alt+Shift+B for the same reason: Chrome keeps Alt+Shift+B to focus its bookmarks bar.
- Not yet handled: a browser tab's area cycle is Alt+` and Alt+Shift+` on Windows and Linux (Chrome keeps Ctrl+Tab, as it keeps ⌃Tab on macOS), and stock GNOME and KDE take both to switch between an app's windows, so on those desktops the cycle reaches the page only once the desktop's keys are changed or the cycle is bound to another chord in Settings, Shortcuts.
- Move to Trash in the Explorer is Delete, as in Windows Explorer and the Linux file managers.
- Copy Relative Path is Alt+Shift+H: the rule would give it Copy Path's Alt+Shift+C, VS Code's own chord for it is a two-step sequence (Ctrl+K, then Ctrl+Shift+C) that the registry cannot hold, and Alt+Shift+R opens the PR list.
  A browser tab has neither path chord, because Chrome keeps ⌥⌘C (Inspect); the menu items work there.
- Cut, Copy and Paste in the Explorer are the system's own clipboard chords: ⌘X, ⌘C and ⌘V on a Mac, Ctrl+X, Ctrl+C and Ctrl+V on Windows and Linux.
  The tree answers them only while it holds the keyboard, so a terminal keeps ⌘C for its selection and Ctrl+C for the interrupt, and a text field keeps its own.
- Inside a text field, a palette, a board or a document, no terminal holds the keyboard, so the system's own command key applies: ⌘↵ is Ctrl+Enter (send a form, open a ⌘P result to the side, open a pull request on GitHub), ⌘-click is Ctrl-click (a link, a pull request, an issue), and Ctrl+S saves the document in front as well as Ctrl+Shift+S.
  A file or diff View's comment chord ⇧⌘. is Ctrl+Shift+. there for the same reason ([View openers and comments](views.md#view-openers-and-comments)).
- The digits follow the rule: a tab is ⌘1-9, so it is Ctrl+Shift+1-9 there, a device is ⌥⌘1-9, so it is Alt+Shift+1-9, and an agent row stays ⌥1-9, Alt+1-9.
  A bot is ⌥⇧1-9 on a Mac and Ctrl+Alt+Shift+1-9 there (mission-132): the rule would leave it Alt+Shift+1-9, the devices' keys, Windows Terminal switches its tabs with Ctrl+Alt+1-9, and no system, shell, agent CLI or browser keeps the four-key layer, which Previous recent project already uses.
  No digit is on plain Ctrl: ⌃1-9 would take the control bytes ⌃2 to ⌃8 send a terminal (NUL, Escape, ^\ to ^_).

### In a terminal

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Copy the selection | `⌘C` | `Ctrl+Shift+C` (the terminal's even with nothing selected, so Chrome's element inspector never opens), or `Ctrl+C` while text is selected |
| Interrupt the program | `⌃C` | `Ctrl+C` with nothing selected |
| Paste | `⌘V` | `Ctrl+Shift+V` |
| Paste from this computer's clipboard using the browser, including in another computer's screen | `⌘V` | `Shift+Insert` |
| Delete to the line start, go to the line start or end | `⌘⌫`, `⌘←`, `⌘→` (sent as ^U, ^A, ^E) | `Ctrl+U`, `Home` and `End`, which the terminal sends as typed |
| A newline the agent keeps in its prompt | `⇧↩` | `Shift+Enter` |

Ctrl+C copies only while text is selected and clears the selection as it copies, as Windows Terminal does, so the next Ctrl+C interrupts; with nothing selected it reaches the program.
Every other plain Ctrl key reaches the program, apart from text size (Ctrl+=, Ctrl+- and Ctrl+0) and the tab beside (Ctrl+PageDown and Ctrl+PageUp).
Settings, Shortcuts refuses a binding on the terminal's copy or paste chord.
On Windows and Linux, Ctrl+Shift+V in another computer's screen uses the browser's paste to send text from this computer's clipboard. This view cannot paste images (`web/src/keys.ts`).

While an input method composes (Hangul, kana, pinyin), the keys in this table are the input method's and none is sent; a ⇧↩ that ends a syllable reaches the program after that syllable, never before it (`web/src/terminals.ts`).
The syllable being composed is drawn in the terminal's own colours, underlined.
Anywhere in the window, an Escape pressed while a field composes is the input method's too: it never closes the dialog, sheet or palette the field is in (`web/src/keyboard.ts`).

### Every command

The hold hint follows the same table: holding Ctrl+Shift alone in the desktop app on Windows and Linux floats the tab numbers, holding Alt+Shift alone the device numbers, and holding Alt alone the Agents-list numbers.
A command marked none has no chord until the operator binds one in Settings, Shortcuts, where it can be bound; the browser tab's moved chords are the ones Chrome keeps for itself on that system.

Settings, Shortcuts (PRD settings-cleanup B60-B63, B66) lists the editable pane and navigation commands, each as its name and a chip holding its chord.
Pressing the chip, or Enter on it, waits for the next chord, which applies at once; there is no second Apply step, Escape cancels the recording without closing the sheet, and a refused chord leaves the old one with the reason beside the row.
The chip's accessible name carries the command and its current chord.
The restore-default and clear controls of a row show while the pointer is on the row or the keyboard is inside it (and always where there is no hover), and keep their place so the chip does not move.
The eight area commands have no chord until the operator sets one, so they fold into one line that says how many are still unset and opens to a row each.
The numbered chords are fixed and read as one row per family under Fixed, whose subtitle names the modifier to hold to see the numbers ("Hold ⌘ to see the numbers", the system's own modifier names elsewhere); a browser tab has no numbered chords, so those rows say so and carry no subtitle.
In the desktop app on macOS and Windows, one line under Fixed names Hide & Peek's chord, which every app hands to Hide (`Hide & Peek · 어느 앱에서나 ⇧⌘Space`), and goes to its row in Settings › Labs, where it is changed ([settings.md](settings-labs.md#labs)); the chip there is the same recorder as these rows (`ChordButton`), and a row refuses that chord, which the app takes before the window hears it (`Hide & Peek이 쓰고 있는 키예요: ⌥⌘K`).
The sheet carries no row or explanation for a command the removed native app alone ran (`toggle_conversation` stays in a stored set and is never run here).
On another computer's screen in the desktop app, the page lists the chords of the window that shows it, which that screen runs ([devices.md](devices.md#device-rail)): one line names that computer as the window does and says its keys follow this window and are changed in this window's own Settings › Shortcuts, and each row is the command and its chord with no chip, restore, clear or Restore all defaults.
From a desktop app that sends no set, that page is its own editor as before.

| Command | Desktop app, macOS | Desktop app, Windows and Linux | Browser tab, macOS | Browser tab, Windows and Linux |
| --- | --- | --- | --- | --- |
| New tab | `⌘T` | `Ctrl+Shift+T` | `⌥T` | `Alt+T` |
| Close focused view or pane | `⌘W` | `Ctrl+Shift+W` | `⌥W` | `Alt+W` |
| Reopen closed tab (exception) | `⇧⌘T` | `Alt+Shift+T` | `⌥⇧T` | `Ctrl+Alt+Shift+T` |
| Add project | `⇧⌘N` | `Alt+Shift+N` | none | none |
| Start agent | `⌘N` | `Ctrl+Shift+N` | none | none |
| Next recent tab | `⌃⇥` | `Ctrl+Tab` | `` ⌥` `` | `` Alt+` `` |
| Previous recent tab | `⌃⇧⇥` | `Ctrl+Shift+Tab` | `` ⌥⇧` `` | `` Alt+Shift+` `` |
| Next tab (exception) | `⇧⌘]` | `Ctrl+PageDown` | none | none |
| Previous tab (exception) | `⇧⌘[` | `Ctrl+PageUp` | none | none |
| Next panel (all projects) | none | none | none | none |
| Previous panel (all projects) | none | none | none | none |
| Next recent project or bot (exception) | `⌥⇥` | `` Ctrl+Shift+` `` | `⌥⇥` | `` Ctrl+Shift+` `` |
| Previous recent project or bot (exception) | `⌥⇧⇥` | `` Ctrl+Alt+Shift+` `` | `⌥⇧⇥` | `` Ctrl+Alt+Shift+` `` |
| Select agent 1-9 | `⌥1 … ⌥9` | `Alt+1 … Alt+9` | none | none |
| Select tab 1-9 | `⌘1 … ⌘9` | `Ctrl+Shift+1 … Ctrl+Shift+9` | none | none |
| Select device 1-9 | `⌥⌘1 … ⌥⌘9` | `Alt+Shift+1 … Alt+Shift+9` | none | none |
| Select bot 1-9 | `⌥⇧1 … ⌥⇧9` | `Ctrl+Alt+Shift+1 … Ctrl+Alt+Shift+9` | none | none |
| Search | `⌘K` | `Ctrl+Shift+K` | `⌘K` | `Ctrl+Shift+K` |
| Open file | `⌘P` | `Ctrl+Shift+P` | `⌘P` | `Ctrl+Shift+P` |
| Overview | `⇧⌘O` | `Alt+Shift+O` | `⇧⌘O` | `Alt+Shift+O` |
| Open missions | none | none | none | none |
| Add to backlog | `⇧⌘M` | `Alt+Shift+M` | `⌥⇧M` | `Alt+Shift+M` |
| Focus sidebar | `⇧⌘P` | `Alt+Shift+P` | `⇧⌘P` | `Alt+Shift+P` |
| Toggle left sidebar | `⌘B` | `Ctrl+Shift+B` | `⌘B` | `Ctrl+Shift+B` |
| Switch sidebar list (exception) | `⇧⌘B` | `Alt+Shift+B` | `⌥⇧B` | `Ctrl+Alt+Shift+B` |
| Toggle device rail | none | none | none | none |
| Toggle right lane | `⌘E` | `Ctrl+Shift+E` | `⌘E` | `Ctrl+Shift+E` |
| Toggle Project tool | none | none | none | none |
| Toggle Hide AI tool | none | none | none | none |
| Open Project Memory | `⇧⌘L` | `Alt+Shift+L` | `⇧⌘L` | `Alt+Shift+L` |
| Open PR list | `⇧⌘R` | `Alt+Shift+R` | `⌥⇧R` | `Alt+Shift+R` |
| Conversation ⇄ terminal | `⌘J` | `Ctrl+Shift+J` | `⌥⇧J` | `Alt+Shift+J` |
| Toggle documents | none | none | none | none |
| Toggle Changes tool | `⇧⌘G` | `Alt+Shift+G` | `⇧⌘G` | `Alt+Shift+G` |
| Show or hide files | `⇧⌘E` | `Alt+Shift+E` | `⇧⌘E` | `Alt+Shift+E` |
| Find in pane | `⌘F` | `Ctrl+Shift+F` | `⌘F` | `Ctrl+Shift+F` |
| Dictate | `⇧⌘S` | `Alt+Shift+S` | `⇧⌘S` | `Alt+Shift+S` |
| Save file | `⌘S` | `Ctrl+Shift+S` | `⌘S` | `Ctrl+Shift+S` |
| Keep open | `⇧⌘K` | `Alt+Shift+K` | `⇧⌘K` | `Alt+Shift+K` |
| Split right | `⌘D` | `Ctrl+Shift+D` | `⌘D` | `Ctrl+Shift+D` |
| Split down | `⇧⌘D` | `Alt+Shift+D` | `⇧⌘D` | `Alt+Shift+D` |
| Focus pane left | `⌥⌘←` | `Ctrl+Shift+Left` | `⌥⌘←` | `Ctrl+Shift+Left` |
| Focus pane right | `⌥⌘→` | `Ctrl+Shift+Right` | `⌥⌘→` | `Ctrl+Shift+Right` |
| Focus pane up | `⌥⌘↑` | `Ctrl+Shift+Up` | `⌥⌘↑` | `Ctrl+Shift+Up` |
| Focus pane down | `⌥⌘↓` | `Ctrl+Shift+Down` | `⌥⌘↓` | `Ctrl+Shift+Down` |
| Zoom pane | `⇧⌘↩` | `Alt+Shift+Enter` | `⇧⌘↩` | `Alt+Shift+Enter` |
| Focus mode | `⌘.` | `Ctrl+Shift+.` | `⌘.` | `Ctrl+Shift+.` |
| Show task steps | `⇧⌘U` | `Alt+Shift+U` | `⇧⌘U` | `Alt+Shift+U` |
| Close pane | `⇧⌘W` | `Alt+Shift+W` | `⌥⇧W` | `Alt+Shift+W` |
| Larger text (exception) | `⌘=` | `Ctrl+=` | `⌘=` | `Ctrl+=` |
| Smaller text (exception) | `⌘-` | `Ctrl+-` | `⌘-` | `Ctrl+-` |
| Reset text size (exception) | `⌘0` | `Ctrl+0` | `⌘0` | `Ctrl+0` |
| Focus next Agent area | none | none | none | none |
| Focus previous Agent area | none | none | none | none |
| Grow Agent area | none | none | none | none |
| Shrink Agent area | none | none | none | none |
| Focus next View area | none | none | none | none |
| Focus previous View area | none | none | none | none |
| Grow View area | none | none | none | none |
| Shrink View area | none | none | none | none |
| Move to Trash (exception) | `⌘⌫` | `Delete` | `⌘⌫` | `Delete` |
| Copy Path | `⌥⌘C` | `Alt+Shift+C` | none | none |
| Copy Relative Path (exception) | `⌥⇧⌘C` | `Alt+Shift+H` | none | none |
| Cut File or Folder (exception) | `⌘X` | `Ctrl+X` | `⌘X` | `Ctrl+X` |
| Copy File or Folder (exception) | `⌘C` | `Ctrl+C` | `⌘C` | `Ctrl+C` |
| Paste File or Folder (exception) | `⌘V` | `Ctrl+V` | `⌘V` | `Ctrl+V` |
| Settings | `⌘,` | `Ctrl+Shift+,` | `⌥,` | `Ctrl+Shift+,` |
| Keyboard shortcuts | `⌘/` | `Ctrl+Shift+/` | `⌘/` | `Ctrl+Shift+/` |

## Keycaps, tooltips, and icon buttons

Every icon-only control has a tooltip and an accessible name carrying the same words as the tooltip.
A chorded tooltip reads the label followed by the shortcut chord; a chordless control shows only the label.
The sidebar Settings tooltip and accessible name append the host's current shortcut in parentheses to the translated label.
There is no native platform tooltip layered underneath the shared one; the shared tooltip is the only tooltip in the main shell.
A shortcut keycap (`Kbd`), such as the sidebar's `⌘K` or a session head's `⌘E`, is an outline with no fill and muted letters, so the chord reads without a grey box above the words it sits beside.
Tooltip hover has a short reveal delay, and an exact modifier hold reveals shortcut hints faster than a hover tooltip does.
In the desktop app, holding ⌘ alone (Ctrl+Shift on Windows and Linux) floats each tab's number at its top left in the Agent area in use, holding ⌥ alone floats each Agents-list row's number at its top right, and holding ⌥⌘ alone (Alt+Shift on Windows and Linux) floats each device tile's number at its top left, the corner a tile's marks leave free: a keycap in the popover colors with a border, a small shadow and one mono digit, positioned over the row or tile rather than in it, so a title, a row's time, its fold slot and a tile's marks never move.
The number is the screen order at that moment, first to ninth, top to bottom for the rows the Agents list draws (a folded parent's descendants are not rows) and for the rail's tiles, and an item past the ninth carries none.
A tab is the exception, as in a browser: ⌘1-8 select the first eight tabs of the Agent area in use, left to right, and ⌘9 its last, so with ten or more tabs the last one carries 9 and the ninth to the second-to-last carry none, and with fewer the last tab carries its own place and ⌘9 reaches it too.
Adding ⌥ to a revealed ⌘ hold turns the numbers to the devices at once, and releasing it turns them back.
Holding ⌥⇧ alone (Ctrl+Alt+Shift on Windows and Linux) floats each bot tile's number at its top right in the sidebar's bot section, in tile order, and ⌥⇧n opens that bot's room as pressing its tile does when its room is not in front (mission-132); with the section folded no tile shows a number and ⌥⇧n still opens the nth bot, and a device in front whose tiles are off (one reached over SSH or WSL alone) or not connected numbers none.
A chord an earlier version let the operator bind that a numbered chord now holds (⌥⌘1-9 went to the devices) is dropped from the stored set with a diagnostic, the command keeping its default, and the rest of the set stays.
While Projects is on screen the same hold shows those Agents-list numbers, since ⌥n still selects by them, each once: on the agent's raised row, else on its row under the checkout that owns its pane.
The numbers follow every line the list draws, in drawn order after its folds (mission-132): a mission's, an automation's and a Hide Bot thread's own line take theirs where they stand among the sessions, in 내 차례 and 읽을 것 of both lists and in the 태스크 list's 작업 중 and opened 쉬는 중, and ⌥n on one does what pressing it does (`pressOwnAsk`, `web/src/ownAsks.ts`); a folded section, a folded thread tab and the folded `잠든 스레드` line number nothing, nor does another computer's row.
In the 태스크 list the numbers read the list's own rows (`frontTasks`, `web/src/frontTasks.ts`), so a project that narrows the list narrows them too.
The hint appears only after a short hold of the exact modifier; releasing it before then shows nothing, so a ⌘C never flashes numbers.
Releasing the modifier, adding another, pressing any key during the hold (including the numbered chord itself), losing the window, hiding the page, or opening a sheet, menu, dialog, palette, or cycle clears the numbers at once; the same modifiers still held after that show nothing until they are released and held again.
The keycaps and the hover tooltip never share space: a tooltip hangs beside its trigger and a keycap sits inside the trigger's own box.
In the desktop app a tooltip avoids the browser pages on screen: it opens on its usual side, else the opposite one, else across, whichever first fits the window clear of every page, because a page is drawn over the shell (Browser displays).
A browser host has no numbered chords, so holding ⌘ or ⌥ (Ctrl+Shift or Alt on Windows and Linux) there shows nothing.
Pane focus, active tab, tab order, zoom state, and disappearing anchors all update which controls can show a hint or tooltip; pointer exit, mouse down, scroll, key down, losing key window status, and anchor removal all dismiss an open tooltip.

Destructive buttons are named by their result (`Move to Trash`, `Close 3 panes and remove`, `Stop work and close`), never by a generic "Delete" or "OK" that hides the consequence; the non-destructive option is the default/cancel action, except in the sheet that closes an agent with the agents it spawned.
There the operator chose `모두 닫기` as the Enter default (PRD close-agent-subtree D-07, D-18), and a descendant whose status is unknown gives the default back to `취소`; the removal dialogs that ask the same question keep no default.
Escape closes the innermost open layer and returns focus to whatever held it before that layer opened, including a terminal that was focused when a sheet, menu, or overlay opened over it.
A context menu returns focus to its real target; a delayed focus return from any layer leaves a newer control or layer's focus in place.
A tooltip or hover card is not a layer: an Escape pressed while one shows still reaches the terminal or the screen it was meant for, and closes the tooltip on its way, whether the tooltip's own dismiss or the shell answers the press.
A disabled control cannot activate, and destructive meaning always comes from the control's role rather than from its text color alone.
Hover and focus are local presentation state: they never publish core snapshots, dispatch core events, or trigger Git/disk work by themselves.
Pending operations show explicit progress and remain disabled for the duration; a shared control style never invents its own pending or error state independent of the actual operation.

## Sheets, overlays, and abnormal states

Search, New Agent, Settings, and file search each host the same tooltip overlay and the same sheet container language: headline titles, supporting text, and consistent spacing.
The Settings sheet grows with the presenting window up to a maximum, so an ordinary window reads a tab without scrolling; the Settings scene (its own window) keeps its smallest size.
A selected provider card uses a stronger fill and border while keeping its status readable; disabled Start/Add controls keep their existing enablement conditions.

Loading, local-only, no-workspace, disconnected, and unreadable states are each distinct and each drawn in its smallest form: a badge or a dimmed row before a banner, following design principle 9.
A value Hide cannot read is shown as unreadable (a question mark or equivalent), never as a false zero or a silently empty state.
An alert, banner, or sheet for a failure is a deliberate product decision, never a default: a failure the operator cannot act on goes to the diagnostic log instead (design principle 13).
Retryable failures offer Retry attached to the exact target that failed; a definitive refusal and an unconfirmed/timed-out result are told apart in their copy, because only the definitive case can safely remove state (such as a reopen entry or a pending pane).

### Action menu presentation

The terminal, pane header, Agent and View tabs, Projects session rows and Tasks rows show a shared leading icon column and one muted heading naming the target.
Opening a menu still acts on that target without selecting another tab or marking a session read.
The heading follows the target's current name; the terminal close action reads `Close terminal` without repeating the name.
Copy, Paste, Select all, Find, Split right, Split down and Zoom remain direct terminal actions, with the existing platform-specific chords.
Related sessions, fork destinations and copied session details are submenus; Agent and View tab directions are grouped under Split and Move, with Rename beside New tab on an Agent tab.
Only directions already offered by the layout are shown under Move.
The command identities and their eligibility stay the same; a submenu whose choices share the same refusal shows that reason once on its disabled trigger, and mixed eligibility keeps the reason beside each disabled choice.
Escape closes the innermost submenu first, returns focus to its trigger, then closes the root menu and restores the original target's focus.
A menu that opens at the pointer on a right-click, which macOS sends on the button's press, chooses nothing when that button is released over one of its items; the menu stays open and the next click chooses (`useOpeningPressGuard`, `web/src/components/ui/context-menu.tsx`).
Close and archive stay neutral, while removing an archived session keeps the destructive color and existing confirmation.
The Tasks action formerly labelled `pane으로` reads `터미널로 이동`; the four supported interface languages use the same structure.
The approved B layout is implemented by the shared action-menu components; original visual boards are maintained separately.
