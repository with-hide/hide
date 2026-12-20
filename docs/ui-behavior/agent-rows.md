# Agent rows: Hide AI work, bots, subagents, closing and lineage

- Code: `web/src/AgentMark.tsx`, `web/src/AgentRowMark.tsx`, `web/src/agentRow.ts`, `web/src/bots.ts`, `web/src/components/bot-mark.tsx`, `web/src/drawnDisplay.ts`, `web/src/components/subagent-row.tsx`, `web/src/close.ts`, `hide-core/src/runtime/tree_close.rs`, `web/src/PaneRelations.tsx`, `web/src/lineage.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

### Work Hide AI does for a home

Hide AI starts agents for the operator by itself (today a suggestion's `문서 고치기` or `이슈로 남기기` in the Hide AI tool's 제안 tab, a ready branch's `PR 올리기` or `다시 맞추기`, and a Memory batch's `N개 문서에 반영`), and the work belongs to a screen, its home, not to the operator's agent lists (PRD hide-ai-work-home).
The 제안 tab's row being applied is the home of that work: it shows the progress, the branch or the pull request, the failure and the agent link, and it is where the work is read and acted on (PRD hide-ai-suggestions B11).
A fix's agent commits on its branch and stops; its pane stays open until the operator decides the branch, so `에이전트 ↗` still reaches it, and a merge, a discard, `PR 올리기` or `다시 맞추기` ends it (PRD hide-ai-branch-first-apply; the PRD's technical structure closed the pane when the branch was ready, and this was changed so the operator can still ask the agent about its branch).
The fact that Hide AI started an agent comes only from the coordination record of the spawn (`docs/delivery.md`), never from a branch or worktree name: a checkout the operator made by hand on a branch called `hide-memory-m9` is an ordinary checkout.
The work is named in words, `제안 반영하기 · s12` for a suggestion and `Memory 반영하기 · m72` for a promotion that was under way, and never by an icon of its own, because Hide AI will start other work, each kind with its own home.
`docs/status-model.md`, Work Hide AI does for a home, owns the ownership value, the group rule and the turn table; this section owns what the screen draws.

While the agent works, finishes or rests, the work is in no list: not the sidebar's tree or Working, not the 태스크 list's 작업 중, 끝남 or 쉬는 중, not the phone's list, not Overview's requests and graph, and it moves no badge, rail count, checkout count, desktop notification or push.
The agent is still found by ⌘K, the recent panel, the tab strip and `hide agent list`, and its pane header keeps the owl; only the lists that enumerate the operator's work leave it out.
The sidebar tree has no `Hide AI` head, and a checkout Hide AI made is drawn as an ordinary checkout only while it is the front checkout or an agent the operator started works in it; the Hide AI agent's own row is never in a tree.
The same rule applies inside the Checkouts fold, so a fold's count is of the checkouts it draws; the cleanup fold lists every cleanup candidate, because reviewing them is its job, and that is where a worktree kept after its pull request settled is found.

The operator is called out in two cases, and both are one row in the sidebar's Needs You and the 태스크 list's Needs You with the owl beside the status mark, the task name and its project on the row's third line, the whole place naming the task where the branch would stand (`herdr-ide › Memory 반영하기 · m72`) in its hover and accessible name.
The agent asks: a question, an approval or a block, with the same read rules as an operator's row, so an AI-inferred question leaves once read and a block or native question stays until answered.
The home has a turn: the agent committed on its branch and stopped, so the second line is `바뀐 것 보기` until the operator decides it (PRD hide-ai-branch-first-apply B3); the attempt's pull request is open, ready, passing or unchecked and nobody asked for changes, so the second line is `PR #924 리뷰` and the row stays after it is read until the pull request is merged, closed, made a draft, or gets a requested change or a failed check; or checks failed and the agent is no longer working, so the second line is `CI 실패` until the agent works again.
A draft, running checks and a requested change are the author's turn and draw nothing.
A row has one line, and its second line is the agent's ask or its block's cause, then `CI 실패`, then `PR #n 리뷰`; the core decides the turn and the screen only words it.
The row's accessible name carries `Hide AI`, the task and the turn (`Hide AI · Memory 반영하기 · m72 · PR #924 리뷰`).
An attempt with no live agent (a failure with no pull request, an open pull request after the operator closed the pane) never has a row; the 제안 tab alone shows it.

Choosing the row, by click, by its digit or from its desktop notification, does not go to the pane: it opens the lane on the Hide AI tool's 제안 tab of the row's Project with that row open, and the `에이전트 ↗` link there opens the pane.
A Hide AI agent that asks the operator something is the exception: its answer goes into the session, so choosing its row opens the pane as any agent's row does, and the 제안 tab opens only for a decision the screen takes, such as a ready branch.
A row whose Project the core has not yet named opens the pane as any row does.
The phone's Needs You row opens the agent's detail.
The digits that number agent rows follow the drawn order, so a Hide AI row is numbered with the Needs You rows above the tree and no checkout of its own takes a digit.

When GitHub reports the attempt's pull request merged or closed, the row leaves Needs You, the agent ends and its pane closes, and the worktree is removed when its tree is clean and no other agent or running program is in it; the branch is always kept, and a pull request reopened later does not revive the attempt.
A worktree that is dirty or in use stays and is named in the diagnostic log, and it appears in the disk cleanup review; nothing is removed while GitHub's answer is missing, and an attempt already merged or closed before an upgrade is retired the same way on the next start.
A kind of Hide AI task this build does not know, or a record with no task, shows its agent as an operator's row naming its task (`Hide AI` alone for none) and leaves the rest of the ledger alone.
A feature that makes Hide AI start a new kind of agent names the kind's home in code, and chooses what its turn and cleanup are, before it has a row.
A connected device's agents follow the same rules, and they hold across a restart of hided because the ledger is persisted.
Web owners: `web/src/hideAiOrigin.ts` (the words, the place line, the turn line, whether a tree draws a checkout, where a row opens), `web/src/AgentMark.tsx` (the owl, the badge and the pane header's mark), `web/src/AgentRowMark.tsx` (the row's mark by view mode), `web/src/sidebar.tsx` and `web/src/components/sidebar-agent-row.tsx` (the rows), `web/src/TaskLens.tsx` (the 태스크 row) and `openListedAgent` in `web/src/actions.ts`; core owners: `hide-core/src/coordination/started.rs`, `hide-core/src/agent_state/axes.rs` and `hide-core/src/runtime/memory_promotion.rs`.

### Work an external tool keeps

Work started by a program on the same computer belongs to the operator in every list, count and notice.
The rail has no separate tile or cell for it.
`docs/status-model.md`, Work an external tool keeps, owns the mark; this section owns what the screen draws.

An agent started before the change keeps its recorded starter (mission-87 c3).
Its logo wears, as a corner badge, the animal face the connection's name gives (`botLook`), where Hide AI's owl sits on an agent Hide AI started, in 내 차례, the sidebar's rows, the pane head and the Agent tab; with logos hidden the face stands alone in the logo's place.
Its hint and accessible name end with `<name>(봇)이 띄움` (`Started by <name> (bot)`).
The connection's name is drawn as muted words where the project stands on the row's third line in the sidebar's rows and the Overview's `나를 기다리는 것` card and graph node (`ToolLabel`), and leads the line under the title on the Overview's card and node, `nightly · 어느 순서로 할까요` (`ToolLed`); a mission its agent conducts names it on the mission screen's row and its map head (`ToolMark`).
Once the connection is disconnected the name stays, as where the work came from.
A post a connection wrote in a bot's room names it instead ([Outside connections](external-connections.md#who-wrote-a-post)).
Web owners: `BotFace` in `web/src/components/bot-mark.tsx`, `BotBadge` in `web/src/AgentMark.tsx`, `botStarter` in `web/src/bots.ts`, `agentWithProfile` in `web/src/agentRow.ts` and `ToolMark`, `ToolLabel` and `ToolLed` in `web/src/components/tool-mark.tsx`; core owners: `hide-core/src/coordination/started.rs` and `hide-core/src/runtime/access.rs`.

### Agent logo view mode

The View menu, Help and Settings stand together, in that order: stacked at the foot of the device rail, their hints and menus opening to the right, or, while the rail is hidden, at the sidebar footer's right edge after the usage chips, opening upwards.
The View menu is an eye button whose hint and accessible name are `보기` (`View`).
It opens beside its button with the label `에이전트 로고`, two choices, `행 왼쪽에 표시` and `숨기기`, with a check on the current one, a separator, and a muted line that is not a choice: `⌥ 누르고 있으면 잠깐 보기` (`Alt` on Windows and Linux).
Arrow keys move through the choices, Enter chooses, and Escape or a click outside closes the menu without changing anything and returns focus to the button.
Choosing the checked choice only closes the menu.
While the daemon is not connected both choices are disabled and the check stays on the last value received.
A browser has no Agents hold, so its menu has no key line and no peek.
The choice is a core preference, `ui_state.agent_logo_mode` (`shown` or `hidden`, `hidden` when never chosen), changed only by `agent_logo_mode_set`; `ui_state_update` never changes it, the check always reads the core's value, every window of one daemon changes at once, and it survives a restart.
A mode the core refuses leaves the check and the screens as they were and records a diagnostic, with no alert; a change the core accepts but cannot save is drawn as chosen until the next start and records `ui_state.save_failed`, as the theme does.
Hidden is the default and draws the screens as before.
Shown draws the agent's 16-pixel logo after the status mark and before the title in the sidebar's agent rows (a sleeping row after its moon), in 태스크 rows and child rows, and in the Agent tabs; the lines under a row's title start past it on the title's column in every list (`SessionRowBody`), and a kind with no logo draws the neutral `>_`.
A row Hide AI started wears the owl as a badge on the logo, and a profile agent's row its profile badge, which stays after the status mark while hidden.
Search, overlays, Overview, a Project's conversation list, the graph, Task boards and the phone never follow the mode, and the pane header, the usage chips and the Usage pages draw their logos in both modes.
Another computer's screen shown in this window draws with this window's mode, not that computer's ([Device rail](devices.md#device-rail), Another computer's screen).
While hidden, holding the Agents key (⌥, or Alt) draws the same logos for as long as the number keycaps show: the peek is the existing hold state, with its 0.15 second delay, its end on any other key, on a window that loses focus and while a layer is open, and it adds no key listener.
Shown, the same hold shows only the keycaps.
Changing the mode or peeking never changes a row's height, the scroll position or the selection.
Web owners: `web/src/components/view-menu.tsx`, `web/src/agentLogoMode.ts` (the one rule), `web/src/drawnDisplay.ts` (whose choice a screen draws: its core's, or the showing window's), `web/src/AgentRowMark.tsx`, `web/src/TabBar.tsx`, `web/src/TaskLens.tsx`, `web/src/components/sidebar-agent-row.tsx` and `web/src/components/sleeping-session-row.tsx`; core owner: `hide-core/src/runtime/events.rs`.

### Pane turn row mode

The View menu's second section, after the agent logo choices and their key line and a separator, is labeled `요청·진행 줄` (`Request and progress line`) and offers `한 줄` (`One line`, marked `기본`, `Default`), `두 줄` (`Two lines`) and `끔` (`Off`), with a check on the current one; the keyboard, Escape, a repeated choice and a disconnected daemon behave as for the logo choices.
It shapes the second row of every agent pane ([Agent panes and the Agents explorer](agent-panes.md#agent-panes-and-the-agents-explorer)) in every window of one daemon at once, and its name is how many rows the turn takes over the terminal: one, at most two, or none:

- One line keeps every turn on one line: the request at most two fifths of the row when an answer follows, the answer in the rest, each cut where it overflows, an ask as much as a quiet turn; the whole request stays on the turn card the turn opens.
- Two lines put the request (after the children button) on its own line and the arrow and answer on the line under it, each cut, so a turn takes at most two lines; a turn with only a request or only an answer takes one, and a parent with no turn to show keeps its children button alone on one.
- Off draws no row and no request, progress or result; a pane with live children keeps the children button on the head before its tools (`PaneHeadChildren`), whose warning border and tree carry a raised descendant's ask, and Working keeps its thin line.
  The pane's own approval, question, block or stop rides the head after the title as its verb in words, in the warning colour (a stop in the text colour) with no border, fill or wait, since the status mark before the title already says it is the operator's turn (`web/src/PaneHeaderBand.tsx`, `PaneAskMark`; operator decision 2026-11-21); a question with others waiting reads `확인할 것 N`, counting them all, so the head holds one mark; it is named by its verb and what is asked, opens the same turn card as the turn on the row does and dims once read as the row's ask does; an ask is never hidden by the mode.
  The questions the agent put to the operator that still wait are words in the question colour (`--open-ask`, the warning amber), `확인할 것 N`, with no border or fill, while the agent works too; a press opens the turn card, and a pane with none draws nothing.
  One line and Two lines end the second row's turn with them, `· 확인할 것 N` right after the answer, or after the request when no answer follows, as a row's line ends with `· 백그라운드 N`, so the head keeps its width for the title (operator decision 2026-11-21); beside the pane's own question, which is one of them, the tail counts the others, `· 외 N건`, right after the question's words, and the wait keeps the row's end; a pane with no request and no answer to show draws the row for `확인할 것 N` and the oldest question's words, cut; Off keeps them on the head after the title (`PaneOpenAsksMark`), unless the pane's own question rides there, whose mark then counts them all.
  No row of the 태스크 list, the project list or the sidebar counts them ([status-model.md](../status-model.md#a-question-still-waiting)).

The choice is a core preference, `ui_state.pane_turn_row_mode` (`one_line`, `two_lines` or `off`, `one_line` when never chosen), changed only by `pane_turn_row_mode_set`; `ui_state_update` never changes it, an unknown stored value opens one line with the `ui_state.pane_turn_row_mode_unknown` diagnostic, and it survives a restart.
The mode never changes the terminal's viewport or its PTY grid, because the row overlays the terminal.
Another computer's screen shown in this window draws with this window's mode, not that computer's ([Device rail](devices.md#device-rail), Another computer's screen).
Web owners: `web/src/components/view-menu.tsx`, `web/src/drawnDisplay.ts` and `web/src/PaneHeaderBand.tsx`; core owner: `hide-core/src/runtime/events.rs`.

### Subagents

An agent's own subagents, the ones it runs inside its session, are drawn where its children are, on the work map, and every list says when an agent rests on them, so a pane running six of them never looks like one working alone and a resting agent whose subagents still run never looks idle (operator decisions 2026-11-14, reversing issue #810, and 2026-11-15).
A subagent has no pane and no row of its own, so it is not a delegated child: nothing about it opens anything, and its mark, a small dot in the working grey (`SubagentMark`, `--size-subagent-dot`, the dot the work map circles a session with), stays smaller and lighter than a child's status mark and never moves, so it is not read as the working dot of a child beside it (operator decision 2026-12-02).

- The pane's children chip, at the left of its second row, or on its head while the turn row is off: one chip for everything working under the agent, the children part as before (the tree, the first child's mark and the count), then after `·` the subagent mark and how many subagents run, `≡ ● 2 · • 3 ⌄`; a pane with subagents and no children shows the chip with the subagent part alone, `≡ • 3 ⌄`.
  Its hint and name add `서브에이전트 N개 작업 중` to the children's counts, and only a child's ask colours its border, since a subagent asks the operator nothing (`PaneTreeButton`, `web/src/PaneHeaderBand.tsx`).
  The pane head has no subagent chip of its own (operator decision 2026-11-15: one chip, not two).
- The chip's popover, the child tree: after the children, a `서브에이전트 N` group lists the subagents the agent names, oldest first, each as one dimmed line, its mark, its kind, its task and how long it has run (`SubagentLine`, `web/src/components/subagent-row.tsx`); a kind or task the agent does not say is left out, and a line with neither reads `서브에이전트` and the time.
  The lines are disabled options: the keyboard passes over them and a press does nothing.
  Past the ones listed, one line says `외 N개`; an agent whose events name no subagent by id (Grok) lists none and says `서브에이전트 N개 작업 중` in that one line.
- A sidebar row (the project tree, the 태스크 list) draws no mark on itself for them: a working row with subagents looks like one without (operator decision 2026-11-14, after a title mark read as an ellipsis, a "more" menu or the unread dot).
  A row with subagents has a parent's chevron, and opened, lists them after its children on the same rails as the same dimmed lines with nothing to press and no hover, as many as a parent shows children (`navigator.siblings_shown`), then `외 N개`; folded, as rows are until opened, it draws none (`sidebarTreeLines`, `web/src/sidebarTree.ts`).
  They also reach a row through its line, when it rests on them or a finished turn left them running, below.
- The Overview work map: one small blue dot per running subagent, eight at most, slowly circling just outside the session's circle, which itself stays as it is (`SubagentOrbit`, `web/src/overviewGraphNodes.tsx`); a reduced-motion setting holds them still.
- The phone: the same lines as the desktop rows, and under a row the same list as an opened desktop row.
  The row's toggle counts both, `자식 2 ● 서브에이전트 3 ⌄`, the subagent mark setting the two counts apart, and a row with subagents and no children gets the toggle with that part alone; opened, the children come first, then up to five subagents as dimmed lines with nothing to tap, lighter than a child's row, then `외 N개`, or the one line `서브에이전트 N개 작업 중` for an agent that names none (`AgentItem`, `web/src/mobile/ListRows.tsx`; the core sends the count and the first five as `subagents` and `subagent_rows` on each row, `PhoneAgent` in `hide-core/src/agent_state/tally.rs`).
- Nothing is drawn for none, nor for a count Hide cannot read: an agent that declares none, a hook that is not in or switched off, a session older than the hook (the reasons the core keeps in `PaneChildren.instrumented`), each exactly as none.
  The done count is drawn nowhere.

A resting agent whose subagents still run waits on them, as one waits on its children ([status-model.md](../status-model.md#a-quiet-row-that-waits)): the still working dot, in Working, its line `서브에이전트 N개 기다림 · …`, and with children working too, `자식 1개 · 서브에이전트 2개 기다림`.
Every wait line counts what it waits on, `자식 N개 기다림`, `서브에이전트 N개 기다림`, `백그라운드 N개 기다림`, `답장 N개 기다림`, and running checks keep `CI 기다림 · PR #N`.
A turn the label read as finished is not hidden by the subagents it left, while the operator has not read it: the unread dot, the line ending `· 서브 N개 남음`, its hover `서브에이전트 N개 남음`; once read, the row waits on them again, and when the last one ends the row ends as background work does.

The count comes from each agent's hook.
Hide's hook keeps a `working` and a `done` count per pane and session and reports them to the core through hided; the core keeps them in `agent_hooks::facts`, lays them as `PaneHookTokens`, and reads the running count once for both the pane head (`PaneChildren.subagents`) and the row (`SidebarAgentSnapshot.subagents`, laid before the lineage by `Runtime::lay_subagents`, and for a device's rows from that device's tokens and kit), through `sidebar::running_subagents`.
docs/agent-hooks.md owns the hook.
`working` is how many subagents run now, and `done` is how many this session has finished; a new session in the pane starts both again from zero, so `done` is a running tally of the session.
Each count is separately knowable, and a count the core cannot read is `None`, never zero, in the core's facts; the screens above draw it exactly as none.
Claude Code, Codex, Grok, omp and Antigravity report a count, and Pi (it runs no subagents) and Cursor declare none; the declaration is `subagent_counts` in `hide-agent-adapter/src/declarations.rs`, and no agent reports a blocked subagent.
Codex's count follows its subagents past the main turn's end, as Claude Code's does: a subagent still running when the main agent's turn ends stays working until its own end, one the main agent stops itself leaves without being counted done, and a quit and resume of the session counts none of the subagents the quit cut off (docs/agent-hooks.md, Which subagents run).
With the count, the hook lists the running subagents its agent names by id, oldest first and at most 16 (`HookSubagent`, `report::SUBAGENTS_REPORTED`): the agent's own words for each one's kind and task, made one short line (64 and 120 characters), and when the hook first heard it run; the core keeps them with the count (`agent_hooks::facts`) and lays them on the row as `SidebarAgentSnapshot.subagent_rows`, never more than it counts, which the row's opened list and its conversation's `도는 중` tray draw ([session thread](session-thread/thread.md#session-thread)).
Each agent says what it says, and a line shows only that (docs/agent-hooks.md, What the hook keeps of each subagent):

| Agent | Kind | Task |
| --- | --- | --- |
| Claude Code | `agent_type` (`Explore`, `general-purpose`) | the `description` of the main agent's `Agent` call that started it |
| Codex | none: every one is `default` | the name the main agent gave the task (`docs fidelity`) |
| Grok | its events name no subagent by id, so none is listed, only counted | |
| omp | the agent definition the spawn named, unless the general `task` | none |
| Antigravity | none | the message its parent opened it with |
Settings > Agents lists no subagent count either: the kit's feature table has no `subagents` entry.

### Closing an agent that spawned others

Closing a pane or a tab asks about the agents spawned from it only when one of them runs outside what closes (PRD close-agent-subtree).
Those are the live descendants of every agent pane that closes, on this machine or a connected device, asleep or not, less the panes that close anyway; a device that is not connected contributes none.
With none, the close is the ordinary one: a quiet pane closes at once, a working or attention pane asks the Stop-work confirmation, and an unknown status shows the status notice.
A pane whose agent is still starting (`시작 중`) never shows the status notice: it closes at once, or asks the Stop-work confirmation when its start carried the operator's first prompt, which the close would otherwise drop ([status-model.md](../status-model.md#close-protection-is-separate-from-read-state)).
A target whose own status is unknown still shows only the status notice.
The Stop-work confirmation has one line under its title and lists every pane that closes, named as the sidebar names it, with its status mark; a working, asking or unknown pane adds its status word, and a quiet one is dimmed with its state in the mark's tooltip and its accessible name.
While it is open the list is live: a pane that settles stays listed and dims, one that starts working or asking brightens, and its title, line, buttons and focus stay as they opened.
While a listed pane's status is unknown, `Stop work and close` is disabled, `Keep open` takes the keyboard if the button held it, and a `Check status` in the confirmation reads the status again without closing it.
`Stop work and close` sends the close the confirmation shows at the press.
Otherwise one sheet opens in place of the Stop-work confirmation, titled `이 에이전트와 자식 에이전트 N개를 닫을까요?` (a tab: `이 탭과 자식 에이전트 N개를 닫을까요?`), N counting only the descendants outside.
It has no sentence under the title, and lists the target first and then its descendants in tree order, indented by depth, each with the sidebar's status mark and name and a device chip when it runs on another device than the target; the list scrolls inside the sheet when it is long.
Closing a tab lists every agent in the tab as a target, each followed by its own descendants, so a working agent beside the parent is shown before it closes.
A line above the list counts, with the sidebar's marks and neutral text, the descendants waiting for an answer to a question, approval or block (`답 대기`), working (`작업 중`), holding an unread result their row marks with a dot (`확인 안 한 결과`; a delegated child's finished turn is its parent's news, so it reads quiet here as on its row, status-marks B24) and unreadable (`상태 모름`), leaving out a kind with none; those rows are bright and add their status word in neutral text, and a quiet one (idle, read, asleep) is dimmed with no word, its state in its mark's tooltip.
A list longer than the ten rows it shows whole folds its quiet descendants that have nothing below them needing the operator: when two or more do, the list shows the targets, the rows that need the operator and the quiet ancestors on their path, then one line `끝난 자식 N명` (en `N finished children`) with a chevron, which opens the folded rows below it in tree order and closes them again.
Each row is focusable, and its accessible name is its name, its device when it differs, and its status word.
`이것만 닫기`'s tooltip and accessible description say what it leaves: the children keep running and come up into the operator's own list.
Colour in both sheets is the status marks' and the one destructive button's (`모두 닫기`, `Stop work and close`); `취소`, `Keep open` and `이것만 닫기` are neutral.
Its buttons are `취소`, `이것만 닫기` and `모두 닫기`, and `모두 닫기` holds the keyboard when it opens, so Enter closes the whole subtree; Escape or `취소` sends nothing and gives focus back.
While a descendant's status is unknown, `모두 닫기` is disabled, `취소` holds the keyboard, and a `상태 확인` in the sheet reads the status again without closing it; while a target's own status is unknown, `이것만 닫기` is disabled too.
A descendant whose pane's terminal failed to restore runs nothing and is listed as a finished child, never as unknown, so it never disables `모두 닫기` ([status-model.md](../status-model.md#where-each-axis-comes-from)).
`이것만 닫기` closes the target alone as the ordinary close, with no second question; its direct children become the operator's roots and their own children stay under them.
While the sheet is open its list is live, as in the removal dialogs: a descendant that appears shows up, one that goes drops out, and the title's N and the count line follow.
`모두 닫기` sends one event naming the target and exactly the descendants the sheet shows at the press: one that appears after the press is not closed, and one already gone counts as closed.
The core checks each listed pane again as it arrives; if one now needs a status check, an earlier close of one is still unresolved, more than 64 are listed, four closes with children already run, or every close slot is taken, nothing closes and the notice says which and what to do.
A tree of any listed size is otherwise admitted: its panes take the close slots it holds a few at a time instead of all at once.
A pane whose earlier close was refused is simply closed again, since asking again is the retry.
If every descendant goes while the sheet is open, it turns in place into the target's Stop-work confirmation, a quiet target dimmed, whose `Stop work and close` closes the target alone; a descendant that appears under an open Stop-work confirmation turns it into this sheet the same way.
Either one closes by itself only when its target pane or tab is gone or its device disconnects; otherwise it waits for the operator's answer and runs nothing on its own.
A sheet that turns into the other leaves the keyboard on the sheet itself, never on a close button an Enter meant for the old one would press.
The core closes the deepest descendants first, each pane only after every descendant below it is gone, and the target last, so no descendant ever surfaces as a root on the way; each row reads `closing…` until it goes, and the target's row counts the panes closed so far over every pane the close takes, the target included (`닫는 중 12/34…`).
A descendant whose close is refused, times out, or loses its device keeps itself and its ancestors, the target included, open while the other branches finish; the close failure notice shows and the detail goes to the diagnostic log.
Closing the same target again lists only what is left.
The local panes and tabs closed this way are one Reopen closed tab entry, named after the target: one ⇧⌘T brings the target back first and then every descendant closed with it, each under the parent it was closed under, grandchildren included, and the keyboard stays on the target.
Each agent comes back as itself: its conversation resumes, and its letters, the watch on it and its parent relationship continue in the new pane; a descendant left open is drawn under its reopened parent again.
A member that fails to come back stays in the entry together with every member under it, which is not started, so no child reopens without its parent; the other branches still come back, the notice says how many did not, and the next ⇧⌘T retries what is left.
While the tree is still closing, ⇧⌘T waits with `The latest close is still being confirmed.` rather than reopening an older item.
A device's close leaves no entry, as before.
Every entry to a pane or tab close uses this: ⌘W or ⌥W, ⌘⇧W or ⌥⇧W, the desktop menu's commands, a tab's ×, the tab menu's `Close tab…`, the pane header's ×, the pane menu's `Close pane`, and a session row menu's `Close session` (the agent row's and the 태스크 list's); closing a View, the phone app and the Overview are unchanged.
Web owner: `web/src/close.ts` (which sheet, which panes and descendants, and their states), `web/src/Overlays.tsx` (both sheets), `web/src/components/subtree-list.tsx` (the list both the sheet and the removal dialogs draw); core owner: `hide-core/src/runtime/tree_close.rs`.

## Pane header lineage and ownership

Web owner: `web/src/PaneRelations.tsx`, `web/src/lineage.ts`, `web/src/relationAnswer.ts`, and the [Agent panes and the Agents explorer](agent-panes.md#agent-panes-and-the-agents-explorer) subsection of Web Workspace above; the [agent workflow contract](../../design/agent-workflow-review.md) is the authoritative lineage/ownership document.

The header identity, the second row, the body's notices and shared badge follow [Agent panes and the Agents explorer](agent-panes.md#agent-panes-and-the-agents-explorer).
A relationship Open, ancestor step, fork mark or a child popover row whose pane is on screen (any other opens beside, [views.md](views.md#a-session-as-a-view)) publishes one request-scoped pending state on the control that asked; repeats are ignored until the core's receipt names that request, which is taken the moment it arrives because the next focus from any page replaces that one receipt.
A focus that landed leaves nothing, and the child popover it was asked from closes.
Target retirement, refusal, timeout or remote failure preserves pane geometry and topology and is said once as an info corner notice with the core's scoped reason, which leaves on its own and, when the core says it can be retried, offers Retry, asking again as a new request; a new ask takes the notice away, as does the core landing a move it was said to have not answered in time, and nothing above the panes or on the control says the failure.
The shell never infers success from an old layout, sends a rollback focus or attributes an unrelated global error to the control.
A root has no Return control; a child on another device carries that device's real name in the popover.
Ordinary delegated rows stay subdued, while a child raised by the core receives operator attention under [status-model.md](../status-model.md#task-identity).
A descendant change still turns its ancestors unread without changing their own group.
A pane whose native session Hide does not hear wears a small, muted broken-link icon in its header (`web/src/PaneConnection.tsx`), named `Hide integration limited` (`Hide 연동 제한`) on hover and keyboard focus.
A detected process that has not reported a native session yet carries no connection judgement or icon, just as a connected pane, a pane the core has nothing to judge for, a sleeping agent and a plain shell draw none.
The icon uses the existing ghost icon button and Hint, with no warning triangle, text badge or banner, and remains distinct from the agent's work-state mark.
The one exception is a copy too old for Hide (`update_agent`): the header wears a small ghost "Update needed" (`업데이트 필요`) badge with a warning dot instead of the icon, because the operator can fix it only outside Hide and needs to know which pane runs it; its popover reads "Not connected to Hide" (`Hide와 연결되지 않았어요`), says status, letters and Memory are off for that agent and version and the version it needs, and shows the one update command with Copy (or the agent's install page), Not now and no Reopen; nothing else on the screen says it.
Click, Enter or Space opens its existing popover; Esc closes it and returns focus to the icon without opening another hint over the popover.
A Codex on the shared server reads "Hide can't follow this Codex" with its reason, Reopen with Hide, Not now, and the existing confirmed shared-server action; a session with no hook report reads "Reconnect this session to Hide", says chatting can continue and offers Reopen and Not now without claiming when the hook was installed; a setup problem names the cause and offers no Reopen, since a Reopen would change nothing; a session Hide cannot reopen (an agent other than Claude Code and Codex, or one on another device) that started before its piece went in, as after an update, says to restart the agent to connect it.
A session Hide cannot read (`session_unreadable`, any agent whose read reports turns) wears the same icon and reads "Hide can't read this session" (`Hide가 이 세션을 읽지 못해요`): letters and mission answers to the agent wait until Hide can read it again, a new session can be read, and a letter goes now with `--force`; it offers no Reopen, which resumes the same session.
A pane whose agent moved its conversation to its own background session (`in_background`, Claude Code's `/bg` or `←`) wears the same icon and reads "Conversation moved to the background" (`대화가 백그라운드로 옮겨졌어요`): letters from other agents cannot reach it, and resuming the session in the pane brings it back; it offers no Reopen ([delivery.md](../delivery/commands.md#an-agent-in-its-background)).
An answer on the mission banner that waits on such a Conductor session shows the answer with a warning mark and "Waiting · Hide can't read the Conductor's session" (`기다리는 중 · Hide가 Conductor 세션을 읽지 못해요`) in place of the wait for its turn.
An answer that waits otherwise says what it waits for in place of `보냄 · 차례 기다림`: `보냄 · Conductor가 작업 중` while the Conductor works, `보냄 · 입력창에 입력이 있어요` while something is typed in its input, `보냄 · 조금 전까지 작업이 있었어요` through the quiet period after the Conductor's work or the last input, `보냄 · Conductor가 선택을 기다려요` at a menu of its own; every other wait keeps `보냄 · 차례 기다림`.
The first three of these (not the menu) end with a ghost `지금 보내기` button on the line, which types the answer past the Conductor's work and a draft the screen reads empty, never over text someone may have typed there (an omp Conductor's guess at its next prompt, while nothing reached its pane since its last prompt, is not such text, [Forced letters](../delivery/intake.md#forced-letters)); after the press the line reads `지금 보내는 중`, and it goes back to its reason when the input holds text (`web/src/missionAnswer.ts`, `MissionDecision.tsx`; [delivery.md](../delivery.md#delivering-a-held-letter-now)). The phone's mission page shows the plain wait and no button.
Reopen is hidden where the core says the pane cannot be reopened (a pane on another device).
Not now closes the popover only and the chip stays; Settings has no Reopen button.
Reopen sends one `pane_reopen` however often it is pressed before the core answers, shows the core's pending state as a busy button, and on a refusal known before the agent was touched leaves one line from the refusal code (the agent is working, no saved conversation, the folder is gone, the agent would not stop) while the pane stays as it was; a session that reconnects loses its chip and closes the popover with it.
A start refused after the agent was ended leaves a pane with no agent and so no chip to carry a line, and it is the one Reopen failure that is a notice rather than only a diagnostic (design principle 13): the operator can act on it, because the agent is gone from the pane and its conversation is kept, so they start it again.
The shell turns `last_error` kinds `terminal.input_hold_failed` (a new tab, split or fork exceeded its input hold bound), `terminal.input_discarded` (typed keys a pane's hold, a stopped device link, a guest's node, its unconnected tap or a holder whose terminal refused input did not send), `terminal.input_overflow` (keys a connected pane's writer, or its holder's input queue, had no room for), `terminal.input_unconfirmed` (keys sent just before a connection dropped, which may not have arrived) and `pane_reopen.not_restarted` into an important notice (`web/src/errorNotice.ts`), worded by kind (`web/src/coreError.ts`); a linked node's own daemon sends the same key kinds in an `error` frame's `kind`, and the page words them the same way (`frameKeysNotice`), and the notice stays until dismissed or until the front device changes, because the core clears `last_error` at its next event of any kind; every other failure of Reopen stays on the chip.
The link opens a confirmation before anything changes, in the device-removal pattern with no button focused (PRD codex-daemon-apply B1, B2).
It names the machine's Codex shared server, says autostart goes off and the server running now stops, that every Codex attached to it disconnects and continues in its pane with `codex resume`, and that Codex Hide started keeps running; it shows no count of Codex, since Codex reports none.
Its buttons are "Leave it running" and "Turn off and stop", and Escape, a click outside or "Leave it running" changes nothing.
The confirmation closes by itself whenever the popover stops offering the link, and the popover stays open behind it to show the answer.
"Turn off and stop" sends one `codex_daemon_disable` for the pane's machine and shows the answer the kit reads back: turning off, done, or the failure code's line (B3).
A failure before autostart went off leaves the setting unchanged; when autostart went off but the running server did not stop, the line says so and the link stays to try again, which then only stops it (B7, B8).
A finished answer is shown only to the operator who asked in that popover.
`PaneChildren.connection` carries the reason, whether Reopen is offered, and a Reopen's pending or refused state as a code, and `docs/status-model.md`, Not connected and what fixes it, owns what each one means; `web/src/paneConnectionRules.ts` names what each code asks of the operator.
An Overview agent row reuses the same agent identity and state presentation as the sidebar and shared child popover; a missing row means the current live projection has no agent there.
Only the pane that owns input stays unveiled with a foreground header title and visible head controls, its head lighter while other panes share the screen, and ringed once when the operator arrives at it from elsewhere ([areas.md](areas.md)); outside [Focus mode](areas.md#focus-mode), every other pane wears the translucent `--pane-veil`, and moving input into another surface veils the pane while it remains selected.
Keys typed right after New tab or a split go to the new pane once the engine names it and its shell reads keys itself, in the order typed, so its line editor takes them: they are not echoed on a line above the first prompt, and a Backspace over a character typed in several bytes (a Hangul syllable) erases the whole character; a shell that does not read keys within 2 seconds of the first key, or a pane the engine makes later than that, gets them as they were typed. Outside a fork holder, keys typed while a pane's terminal is still opening reach it once it opens; nothing typed is dropped unless more than 64 KiB waits, which discards what waited and shows a dismissible notice asking the operator to type again, the pane can take a key only more than 3 seconds after it was typed, which discards that key because it is no longer what the operator means to run, or the keys have no pane to go to: the creation is refused or makes no pane, the new pane opens in the background, or the pane closes, is released or its terminal fails before it opens (`docs/ARCHITECTURE.md` names every reason).
Keyboard focus follows the core's answer, not the drawing, so a second ⌘D pressed before the engine confirms the first splits the original pane again.
Keys typed after a click go to the pane clicked last, whatever order snapshots arrive in: the header may briefly follow an older snapshot, but keyboard focus does not leave the last-clicked pane until the core has answered that click, and a focus move the core makes afterwards (a refused click, a split's new pane, the keyboard leaving a closing pane) is followed; the engine's own pane focus never moves it.
Opening a pane from a sidebar row, a 태스크 row, a list, a link or a View's opener mark takes the keyboard to its terminal even when that pane is already the focused one, so the control pressed never keeps the keys and the unveiled pane shows which terminal has them.
Unread weight is never reused to mean parent, child, delegated, or selected.
