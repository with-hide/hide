# Start panel and Usage

- Code: `web/src/StartPanel.tsx`, `web/src/startTargets.ts`, `web/src/startDraft.ts`, `web/src/startMentions.ts`, `web/src/components/desk/attach-files.tsx`, `web/src/agentPicker.ts`, `web/src/components/agent-picker.tsx`, `web/src/components/usage.tsx`, `web/src/components/usage-windows.tsx`, `web/src/UsageOverview.tsx`, `web/src/usageHistory.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Start panel

Web owner: `web/src/StartPanel.tsx`, `web/src/startTargets.ts`, `web/src/startDraft.ts`, `web/src/startMentions.ts`, `web/src/startAnswer.ts`, `web/src/agentPicker.ts`, `web/src/components/agent-picker.tsx`.

The start panel starts an agent supported by the shared adapter with a first instruction anywhere hide can reach (PRD home-device-rail D-17..D-22).
It remains independent of the inline group/draft start: a successful start makes its own tab in the target checkout's selected group rather than consuming the draft whose form happens to be open.
⌘N opens it in the desktop app, where it is also File › Start agent; in a browser tab ⌘N stays the browser's and `에이전트 시작…` in ⌘K, found by typing, opens it, on every screen; the `새 에이전트` half of the sidebar's top line opens it in both.
It floats at the ⌘P palette's place and width with no backdrop, and the keyboard lands in its text box, `에이전트에게 무엇을 요청할까요?`, which grows with what is written to about six lines and then scrolls.
Enter starts the agent when the path menu is closed. Shift+Enter adds a line and keys during input method composition stay with the input method.

At a word boundary in the first instruction, `@` offers files and folders at the root of the selected checkout on its own device.
Type a name to search throughout that checkout, or a path such as `@src/` or `@src/lo` to list or filter that folder's immediate children.
The menu shares the [session box](session-thread/waiting-line.md)'s file index. The daemon infers folders from the whole indexed file list before limiting the menu to 80 matches. The menu marks partial results when there are more matches or the walk hit its cap. Type more of the name to narrow the search. Empty folders, ignored paths and symbolic links stay out.
The menu stays open while typing a dotfile name such as `@.gitignore`, but never enters `@./`, `@../` or `@.git/`. It offers no skills, sessions, commands or paths outside the checkout. Changing targets keeps the draft and shows results only for the new device and checkout. An unavailable target has no fallback.
Until a new worktree exists the menu searches the project's primary checkout, which can differ from the base branch.

↑ and ↓ move the highlight, Tab enters a folder and Enter or a click picks the row. With no row to pick, Enter keeps the panel open while the search is pending. Once the search finishes with no matches or fails, Enter starts the agent with the text as written, including a word like `@types/node`. Holding Enter after a pick never starts the agent. Escape closes just the menu and stops searching the current word. Tab leaves a folder with spaces in matching quotes, so typing a space can end the search.
A pick replaces the search at the caret with a relative path and a space, as in `@src/` or `@"src/login form.ts"`. A picked path is plain text, so moving the caret back to the end of `@src/` opens the folder menu again. Hide sends only the text, with no file contents attached.

A file from outside the checkout, such as a screenshot or a log, is attached as in a [session's box](session-thread/thread.md): dropped anywhere on the panel, whose border alone lights, pasted into the text, or picked with 📎 at the left of the agent.
It stands over the text with the same tiles, `✕`, progress, caps and refusals, and a file still read in or refused holds `시작`.
`시작` sends the files first: the daemon stores them, on the target's device when that is another machine, and answers the first instruction with their paths before the text (`start_words`, [attachedWords](../../web/src/attachments.ts)), and only then does the start go, so a new branch, a device and a paired computer's own screen all start with words that name files there.
Files alone are an instruction.
While they go the panel reads `시작하는 중` and its text cannot change; a file that cannot be stored, a device out of reach or a lost connection starts nothing and says why, the words and files staying for another press.
The files are the draft's as its text is: they stay over a close, go once the agent is up, and come back with the text when a start did not go (`START_TRAY` in `web/src/startDraft.ts`).
A machine whose own Hide dials this computer takes files from its own screen alone: 📎 is off with why, and a file already attached holds `시작` there under `<device>에는 여기서 파일을 붙일 수 없어요`.

Opened while Settings is up, it takes Settings' place: Settings closes and the target is the front device's most recently used project.
Over the text is where, one quiet row of words: the device when the target is another device's (its chip in the other-device colour), then the project `›` the branch; under the text is who, the agent kind, the model and the effort menus drawn as words that light on hover, and `시작 ⏎`; Enter or `시작` sends one `agent_start_in_checkout` with a fresh request id, the text as the agent's first instruction, typed once the agent's screen takes input or handed to the CLI as its own argument where that is proven (ARCHITECTURE.md, the first prompt).
The target defaults to what is in front: the checkout of the Workspace in front (a worktree when that is it), a project's main checkout while the Overview is filtered to that project, and the front device's most recently used project while the Overview with no project chip or Settings is, or `프로젝트 추가` in place of the start control when it has none; a device's surface in front makes that device the target's.
The project menu lists the front device's projects, then each other device's under its name, with a separator between devices, a check on the chosen project and a search field, and ends, whatever the field holds, in `프로젝트 추가…`, which closes the panel and opens Add a project with the front device as Host; a device that is not connected is listed with `연결 안 됨` and its projects cannot be chosen.
Choosing a project starts on its main checkout; the branch menu, lists that project's checkouts by branch with its main checkout first, marked `기본`, then the checkout in front, marked `지금`, then the rest as the catalog lists them, with a search field and, for a Git project, `새 브랜치에서 시작…` at its end.
`새 브랜치에서 시작…` puts a new branch's name field, its base (the core's `start_base`: the project's saved base, else its default branch, else the one the project's own folder stands on) and an `✕` where the branch chip was; the start then creates that worktree and starts the agent in it, and `✕` goes back to the project's main checkout.
A target whose device stops answering after it was chosen stays chosen: the panel says `<device> · 연결 안 됨` with `다시 연결` and holds `시작` until the device answers, and never moves the start to another target.
A target on a paired computer, one that runs its own Hide, is that computer's own work (PRD device-connect-iroh D-59, D-73, B64): `시작` closes the panel and hands the start to that computer's screen, which its tile then shows, and that screen starts it on its own core with the same text, agent, model, effort and branch and moves to it as its own start would (`web/src/computerWork.ts`); the panel keeps the words until that computer says the start went.
When the folder is no project of that computer, the start adds it as one first and starts once it is listed; that wait and the wait for the screen's first snapshot end 30 s after the start reached the screen, read before anything is made, so a start that did not go by then starts nothing.
Once that start is made there, it is followed to its own end whatever is opened or started after it; while its tab exists and its agent is still coming up, the words wait for the agent's own answer with no bound of their own, as a start on this computer's does.
When that end can no longer be read (that computer's screen closed, loaded again or crashed, or lost its own Hide), the words come back with `<computer>에서 이 시작이 어떻게 됐는지 알 수 없게 됐어요. 그 컴퓨터 화면을 확인한 뒤 다시 시작하세요`, and nothing is sent again on its own.
A start that did not go opens the panel again on its words and target with why: `<computer>의 화면이 열리지 않아 시작하지 않았어요` when the screen did not open within 30 s, `<computer>에서 준비가 제때 끝나지 않아 시작하지 않았어요`, `<computer>에서 이 폴더를 프로젝트로 더하지 못해 시작하지 않았어요`, `<computer>에서 앞선 시작들이 아직 끝나지 않아 시작하지 않았어요` when that screen still follows eight starts, that computer's core's own reason, or `<computer>에서 답이 없어요` when nothing answered within 160 s and no tab of it was made there; a newer draft keeps its own words and target, and an answer that arrives after the panel gave the words back changes nothing.
Where no screen of that computer can be drawn here (a browser tab, an older desktop app), `시작` starts nothing and says `<computer>의 일은 그 컴퓨터 화면에서 시작해요`, keeping the words.
The kind menu holds Claude Code, Codex, Antigravity, Grok, Pi, omp, Hermes and OpenCode with their provider marks; the model menu is the chosen kind's catalog, each model once (Antigravity's from `agy models`, started with `--model`), and changing the kind takes that kind's list and the model and effort last chosen for it.
The model a start that names none runs wears one small dot beside its name (`DefaultMark`, `web/src/components/default-mark.tsx`; operator 2026-12-26), named `기본` aloud and on a rest, so the default stays in sight after another is chosen; every picker of a model or an effort, on the desktop and the phone, marks it by this one dot and marks what is chosen by a check, or by the lit cell of the phone's effort strip.
While nothing is chosen the closed menu names that model and its row is the checked one, and Hide sends no model; a press on the marked row goes back to that (`pickedChoice` in `web/src/agentPicker.ts`).
The default is what the agent's own CLI says of the account on the target's machine (`cli_default_model`); where the CLI does not say, before the list was read, or where Hide reads no list of that machine (a paired computer), no row is marked or checked, the closed menu says what it chooses (`모델`), and a second press on the chosen row chooses nothing again.
It is the account's: a checkout whose own agent settings (`.claude/settings.json`, `.codex/config.toml`) or a variable set only in the pane's shell name another model or effort runs that one, which the menu does not say.
The effort menu stands at the model's right for an agent that takes an effort at its start (`efforts` in `contracts/agent-adapters.json`: Claude Code and Codex) and is not drawn for another.
It lists that agent's efforts once each, less the ones the CLI says the chosen model does not take, by the model menu's rules: the marked one is what the CLI says that model runs at, so it follows the model chosen, and none is marked where it does not say, never a guess.
An effort the chosen agent or model does not take, remembered or picked before the model changed, reads as nothing chosen and is not sent.
Codex's `persistent` stands last, after `ultra`, by the same rule and under Codex's own name; it keeps one turn working for hours rather than thinking harder, so the guide and the mission help tell an agent never to choose it as the highest effort.
The effort menus of an automation, a Conductor candidate and a running session leave out the same ones; the first two still list the one already saved, and a session whose model is not known lists them all.
The agent menu lists items, one per agent and profile the target's machine has (PRD agent-profiles-phase2 B2): each agent's `Claude Code` first, standing for its built-in account, then one `Claude Code · work` for each profile the machine lists for it, in the machine's order; beside profiles the first says whose account it is where the machine can say (`Claude Code · me@example.com`), and each mark wears its account's letter but the one the agent's starts take; there is no profile menu beside it.
A machine that lists no profile of any agent shows the agent names alone and nothing at their right, as before (B1).
Once it lists one, each item shows its account's weekly percent left at its right end, `—` where that is not known (an agent that reports no usage, a gateway or API-key account, a failed read, a device's account, which is read on this machine alone), and two items in one account show that account's same figure; the panel asks for no new reading, and a low figure never changes the item (B3, D-11).
The menu opens on the item the core would pick for the project, which is the project's choice (Project settings › Agent accounts) while the machine lists it and else the agent's default (B5, D-03), or the next account while that one is all but used up and the agent switches accounts by itself ([Settings › Agents](settings-language-devices-agents/agents.md)); the panel remembers the agent as before and no item.
The item the menu first showed for an agent stays the shown item while the panel is open, until the operator chooses another or the project, device or agent changes (the next one shows what the core would pick), and an item the machine stops listing is replaced by the one the menu then shows: a project choice that moves in another window under the open panel does not change the account a `Claude Code` already shown would start.
The item shown is the item started, every time, on a machine with no profile at all too (the start names `default` there and the core never picks again), though not on a device whose Hide predates profiles: `Claude Code` starts the built-in account even where the project preselects `work`, and `Claude Code · work` always starts work (B4, D-02); a start that names no item, `hide agent spawn` with no `--profile`, takes the project's choice and a child of the same agent its parent's.
A device target lists that device's items, with no figure, since its usage is not read here; one that stops answering after it was chosen, and one whose Hide predates profiles, list each agent's built-in item alone, and the menu says why in one quiet line under the items (`<device> · 연결 안 됨`, the panel's own offline wording, or `이 기기는 아직 프로필을 지원하지 않아요…`), where a device whose profile list could not be read now keeps showing the last list it gave (B6).
A model remembered for the agent that the chosen item's list does not have opens as nothing chosen, and the model menu lists the item's own models by the names the agent shows for them, sending the model itself (PRD agent-profiles-phase2 B5, B8).
The new-worktree dialog, Start from an issue, 맡기기 and an empty tab's start keep the agent menu without items and name no profile, so the core picks, and their model and effort menus are those of the profile it would pick for the project.
A start on a connected device lists that device's own models and defaults once they are read, and this machine's model names alone until then.
While the catalog is being read the model menu shows the remembered model or `모델`, is disabled, and gives the reason in its tooltip; starting is never held back by it.
Once the reading is over and there is no list to open, whatever the agent (Hide reads none of Hermes's or OpenCode's; a list that failed to read, a signed-out agent's too), the box opens to one line to type a model's name in, with why there is no list and `모델 이름을 적으세요. 비워 두면 기본 모델을 써요.` under it (`ModelNameSelect`, `web/src/components/model-name.tsx`).
It shows the name typed, or `기본 모델` while the line is empty, which sends none; the name goes to the agent as one argument, less the spaces around it, and a name the agent does not know is said by the agent in its pane, never swapped by Hide.
A name with a space or a sign no model has, and one that is too long, is refused by the core as the start is asked, in words that say which (`coreError.start.modelCharacters`, `coreError.start.modelTooLong`).
Every supported agent start, here or in a dialog, is remembered by the core with its model and effort, nothing chosen included, so the next open preselects that kind with both and no `recent` mark; the target is not remembered and follows what is in front on every open.
Resuming a session is no choice of what to start next and leaves what is remembered as it was.
Escape with the menus closed or a press outside the panel and its menus closes the panel and keeps the text for the next open. A successful start clears it.
The panel follows only the answer carrying its own request id, even after it closes: a refusal or a failed start shows its reason inside the panel and keeps the text, and a start that went brings the center to the new pane, on a device by moving the rail, the sidebar and the center together, except a start from an open the Overview's work map made (a start circle, a `+`, `나`'s `+`), which leaves the Overview in front, the layer over a Workspace and the page alike, and presents nothing (the panel's `stay`; issue #2514).
Over the Overview's layer the panel is drawn inside that layer, since a modal layer keeps the pointer and the keyboard to its own subtree and would read a press on the panel as outside.
The page opens that Workspace only after the core has selected the correlated pane and its checkout lists it, including the first start after setup.
A newer page visit cancels that pending presentation; the answer never sends a second focus request or closes an Overview opened over work.
An agent that fails to start after its tab opened puts its text back in the draft with the reason, unless a new draft took its place, so the next ⌘N shows both; the reason stays until the text changes.
A start with no answer in 90 seconds, the core's own limit for one, says so inside the panel.
New worktree, Start from an issue and 맡기기 carry the same kind, model and effort menus with the remembered choice preselected, and what they start becomes the next default; New worktree's kind menu starts with `Terminal only`, which is never remembered.
A worktree created on this machine, from New worktree, the panel, Start from an issue or 맡기기, comes forward the way a start does: the core selects its new pane once its checkout is listed, and only while the operator has visited nothing else since, within the 90 seconds and with the same engine connection; otherwise it stays where it is, and the page never sends a focus of its own for it (with-hide/hide-private#311).
A worktree created on a device is opened once that device lists its pane, through the device's own focus.
A new worktree's branch starts from `origin/<base>` as Hide last fetched it when the local base has no commits of its own, so a base the operator fetched but never pulled is not where new work begins; a local base with unpushed commits, or with no fetched copy, is started from as it is, and the new branch tracks no upstream either way ([ARCHITECTURE.md](../ARCHITECTURE.md), `worktree_control::new_branch_start`).
A worktree a mission's worker is started in, in the mission's own project, takes the mission's destination as that base, by the same rule, rather than the branch the repository's folder has out.
Settings > Agents > Starting work has no default agent of its own.

## Usage

Web owner: `web/src/components/usage.tsx`, `web/src/components/usage-history.tsx`, `web/src/components/usage-history-table.tsx`, `web/src/components/usage-amount.tsx`, `web/src/UsageOverview.tsx`, `web/src/usageHistory.ts`, `web/src/usage.ts`, `web/src/settings/UsageTab.tsx`.
The core owns account windows and shared preferences (`usage`, `ui_state.usage`); all limits refer to the core's own node, even with a remote device in front.
The declaration lists every agent; only agents with a declared limit source appear in the footer and popover.

The footer draws up to three pinned account windows at its left edge, and, while the device rail is hidden, the View menu, Help and Settings at its right edge.
It stays at the sidebar's foot whatever list the sidebar shows, a device's or a tool's, empty or full: the list's slot fills the column above it (`data-sidebar-list` in `web/src/sidebar.tsx`), so no list moves it.
Defaults pin the weekly window of each agent that is on by default and reports one (Claude Code and Codex), leaving a slot for the operator's own pin.
Each chip shows the agent mark and its rounded percent, naming the window when the agent has multiple visible chips.
A numberless not-started, expired or unreadable chip draws its mark dimmed and always names its window.
Each chip has its own accessible name with agent, window and value.
Success is below 70%, warning starts at 70%, danger at 90%.
Loading or unavailable agents collapse their pins into one dimmed mark; recent stale and fallback readings keep their values until the reset.
An agent that answered keeps a chip for each pinned window it could not read, every one of them included, with `Unavailable` in its accessible name.
At narrow widths the footer wraps rather than clipping its controls.

Any chip opens the 320-wide Usage popover above the footer.
Its first row shows today's estimated API-rate equivalent cost and new tokens side by side; token categories are behind `Token details`.
New tokens means input, output and cache writes; cache reads stay separate, and All tokens adds them to new tokens.
Cost is an estimate at public API rates, not the account's bill; its tooltip states this and the full history repeats it below the table.
An unpriced model or incomplete native usage makes a known subtotal a lower bound with its reason; a wholly unpriced amount says `Price unavailable`, a missing price table says `Pricing pending`, and a table older than sixty days is marked stale.
No calls means No data, never a zero dollar amount; a known free price remains zero.

Hide AI's own background calls (agent summaries, Memory, Factory, issues and worktrees), which no session file records, are inside the headline totals, bars and grass; the popover draws no separate Hide AI line, and the full history's table is where Hide AI is read apart from the agents.
Unknown Hide AI calls make the inspected day's summary and the selected period's total a lower bound, drawn `≥` with a mark and spoken as "at least", including the full-history summary, whenever that day or period contains unknown calls.
A missing model price alone does not make known tokens a lower bound.

Below the summary, a `7 days` / `30 days` segmented choice switches between seven daily bars and thirty 12-pixel contribution squares; thirty days is the initial view.
The bars show the most recent seven civil dates, labeled by weekday with Today at the end, and scale new tokens against the largest day in that period.
The squares show the most recent thirty civil dates in Sunday-first columns, with no calendar numbers or weekday labels.
The selected period's cost and new-token total stay visible while a day is inspected, below the bars or beside the grass.
The core prepares daily amounts, boundaries and quartile levels; the page selects and sums those amounts without repricing calls or reading sessions.
The amounts count every machine the ledger counts: this one, each connected device with no Hide of its own, read here, and each machine this one opens that runs its own Hide, whose days it hands over ([ADR 0028](../adr/0028-usage-accounting.md)); account limits stay this machine's own.
A device that only another machine opens is counted there, not here, so two machines can show different totals.
Once more than one machine is counted, the day's label adds `All devices`, and under the day's amount one row per machine, this one first, then each machine Hide still knows and each other one that used a day of the period, gives its cost and new tokens, or No data, the same rows on every day so a hovered day never moves the calendar (`usage-devices.tsx`); each machine Hide still knows whose numbers are not current, offline or failing, adds one dim line under them with the time they are from (`windows-pc · 3시간 전 기준`), never a banner.
Closed nonzero days set quartiles, or quarters of the maximum with fewer than seven such days; level zero uses secondary and the other four use primary over secondary.
During initial backfill unread cells are outlined, and file progress and `so far` remain visible.
Hover or keyboard focus previews a day in the summary; clicking pins it, leaving restores the pinned day, and Today returns to today.
In the grass, Up and Down move one day and Left and Right move a week; in the bars, Left and Right move one day.
Home and End reach the visible range's ends.
Changing period clears the preview, keeps a pinned date within the new range and otherwise returns to today.
A day change keeps the closed detail row and grass geometry stable; expanded token categories wrap at the available width.
The summary's cost and new tokens stay on one line, shrinking only when the text size makes them wider than their half of the row, because a value that wrapped would move the hovered day out from under the pointer.
Hovering a weekly limit outlines the recent seven days, and a five-hour limit outlines today; leaving removes that outline.
Only the chosen seven or thirty date buttons are mounted, and closing the popover removes them.

Account limits follow the grass as compact rows without individual card borders.
Each row is one line: a model's window under an account window (`└ Fable`) draws its reset countdown only where it differs from the account window's, and a name too long for the line is cut with an ellipsis and given whole on hover.
Each visible agent has 5 hours and 7 days rows with a countdown, short inline bar and percent; model-specific limits are indented below their weekly row.
Not-started windows say `Not started`, never 0%.
Expired, not-offered and individually unreadable windows have no popover row; a whole malformed response makes the agent unavailable.
Loading rows show `…`; unavailable rows show `Unavailable`, with a sign-in command only for a signed-out account, or the missing CLI for an uninstalled agent.
Network and timeout detail stays in diagnostics.
The header's settings icon, named `Choose sidebar items`, opens Settings > Usage.
No usage state becomes a banner, toast or alert.
The countdown advances once a minute only while the popover or Usage tab is open; the redesign adds no polling or data collection.
With no history there is no grass section; available account rows remain, and with no visible account chips the footer's chart button opens the available history.

Full history opens Overview's global Usage tab, not a per-project ledger, on the core's machine when the Overview stood on a device reached over SSH or WSL alone, whose sidebar footer draws no usage ([Device rail](devices.md#device-rail)).
The table starts at the most recent thirty days, with seven-day, ninety-day and retained-year choices and an agent filter.
The retained year is the existing core projection's bound; Full history does not claim to expose an unlimited lifetime ledger.
Each recorded date has a summary row, followed by agent rows when expanded; today starts expanded.
While more than one machine is counted, an expanded date of the all-agents range lists one row per machine above its agent rows, the scope line names All devices, and the dim line of each machine whose numbers are not current sits under the status line.
Under the agent rows an expanded date has a `Hide AI` row with the same columns, itself expandable into one row per feature (agent summaries, Memory, Factory, issues and worktrees, other) with its call count and the providers that served it, and a `Calls with no reported usage` row that has a count and no amount.
The agent filter has a `Hide AI` choice that lists only the days Hide AI was counted on, with the feature rows directly under each date (no second Hide AI row); a date of only unknown calls is still a date, and its popover line reads `Calls with no reported usage` instead of an amount.
A footnote under the table says the amounts are lower bounds when any unknown call is in the period, and names the day Hide AI is counted from, since earlier days are not backfilled.
Choosing one agent hides Hide AI, which belongs to the all-agents range only.
The headline shows the selected period's estimated API cost, new tokens and separate cache reads above stacked daily new-token bars.
Only real agent and Hide AI contributions form each stack; there is no minimum fabricated usage height.
Left and Right move by day and Home and End reach the visible range's ends; selecting a day narrows the totals and detail, and Show full period clears it.
Changing period clears the selected day, while changing agent or daily/model view keeps a selected day still in range.
Columns are Date / Agent, estimated cost, new tokens, input, output, cache write, cache read and all tokens, with a leading selected-period total and an exact-number toggle.
The model view groups actual recorded date, agent, model and session-or-Hide-AI reports, never an allocation inferred from an agent total.
An absent model says Model not reported; an older history without model dimensions says those details are unavailable.
The newest 4,096 model records are retained in deterministic order with a visible limited marker when truncated; daily totals remain complete and model subtotals may then be incomplete.
Model shares use known new tokens, and Hide AI model reports may outnumber the backend attempts counted by its headline.
Year-view dates include the year, and changing the filter or page clears expanded rows.
At most thirty recorded dates are mounted per page, with agent rows only for expanded dates; an empty filter says there is no usage for the chosen agent and period.
The table scrolls sideways within its own region at narrow widths and large Interface text, never the whole page.
Account limits and agents without limit readings remain available in a collapsed Account limits section below the table.
Pi and omp show recorded provider provenance using known display names, account wording only for a recorded account provider, and no line for an unknown provider.
A bounded or partly unreadable source has the small limited marker in its own row and range.

The page sends `usage_window_visible` on every live connection and visibility change, and `usage_popover_open` while the popover or Usage tab is open.
Opening it requests a refresh only for reads older than one minute, subject to the existing backoff.
The core keeps one value of each hint, so with several pages open the last page to report decides.
The phone draws the pins as rings at the head of its 에이전트 list, by the same tones ([phone-app/list.md](phone-app/list.md#the-lists-head)).
A connected phone that shows usage counts as a window on screen for these reads (`phone_viewing` with `usage`), so they go on at the same pace with no window open, once for both, and stop when the last such phone disconnects.
