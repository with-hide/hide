# Hide Bot's threads

- Code: `web/src/deskThreads.ts`, `web/src/deskBots.ts`, `web/src/components/sidebar-bots.tsx`, `web/src/components/desk/bot-settings.tsx`, `web/src/BotWindows.tsx`, `web/src/bots.ts`, `web/src/deskThreadCall.ts`, `web/src/components/desk/desk-thread-list.tsx`, `web/src/components/desk/desk-thread-panel.tsx`, `web/src/components/desk/desk-chat.tsx`, `web/src/components/desk/bot-ask-card.tsx`, `hide-core/src/runtime/desk/ask.rs`, `hide-core/src/runtime/desk/parent.rs`, `web/src/sentPictures.ts`, `web/src/components/sidebar-desk-ask-row.tsx`, `web/src/ownAsks.ts`, `web/src/agentNotices.ts`, `web/src/settings/ExternalToolsTab.tsx`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/desk/thread_store.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## The name and the face

What the code still calls Desk is Hide Bot on every screen: the sidebar, the room, Settings › Labs, the command palette, the shortcut help and the notices, in every language the catalogs carry.
Hide's face is the Hide icon at rest, never blinking (`design/brand/hide-icon.svg`, `HideBotFace` in `web/src/components/bot-mark.tsx`) and every other bot's is its animal on its tile colour or its picture (`BotFace`, PRD Hide Bot 2 D-19), drawn wherever the bot is: its sidebar tile, the room's head, a thread's replies, its 내 차례 rows, the `@` menu's threads and Settings › Bots; Hide AI keeps its own mark (`HideMark`).
The rest of the room (the session beside it, its desk, 개요, the composer's menus and the conversation's parts) is [Desk and the Hide AI tool](desk.md#desk), read with Hide Bot for Desk.

## The sidebar's bots and 내 차례

While Settings › Labs › Hide Bot is on, the sidebar's bot section stands under the tool rows and over the 프로젝트 | 태스크 | PR switch (PRD Hide Bot 2 D-07, B1): a `봇 ⌄` head and a `+`, then a square tile per bot of the device in front, Hide first, its face over its name, at least `--size-bot-tile-min` wide and `--size-bot-tile` tall, as many columns as the sidebar's width holds (`SidebarBots` in `web/src/components/sidebar-bots.tsx`).
A long name folds by words to two lines and ends in `…` past them, the whole name in the tile's hint, and every tile keeps the same height (B5).
A tile carries no state words: a blue dot while one of its threads holds a reply no window has read, orange while a line of its threads stands in 내 차례 (`desk_threads.bots[].unread`, `turn`, B2).
A press opens that bot's room, and the tile stays selected while its room is in front; pressed again it leaves Hide Bot for the place before it, as the hint says (B7; PRD desk-2-ui D-32).
The head folds the section to its first row and unfolds it, which the core keeps (`desk.lane.bots_folded`), the same in every window and after a restart; a folded bot's asks still come to 내 차례 (B3).
A thread that asks stands in 내 차례 as one line wearing its bot's face, the thread's first post over the bot's name and what it asks (`배포 점검 · 서명 키를 새로 만들까요?`), the same on the overview's map (`useAskBot` in `web/src/components/sidebar-desk-ask-row.tsx`, B18); on a core before many bots it is Hide Bot's line as before.
The `+` opens the bot settings window, and a right-click on a tile opens `열기`, `봇 설정`, `이름 바꾸기`, `모두 읽음으로 표시` and `봇 지우기…`, the last dimmed on Hide with `기본 봇은 지울 수 없어요` (B12, B29).
On a device reached over SSH or WSL alone the section is dimmed with its reason and its presses do nothing ([Device rail](devices.md#device-rail)); a paired device's screen is its own shell, so its bots are its own (B7).

### The bot settings window

`봇 설정` and the `+` open one window (`BotSettingsDialog` in `web/src/components/desk/bot-settings.tsx`, drawing ⑤): the name with its `n / 24` count, the face (the animal picked from seven and the tile colour from seven, a picture from a file made into a 256 px square before it leaves the page, or `이름에서 다시 정하기`, the face the name gives), the agent, model and effort a new post takes, the default project (this machine's registered projects, or none; one no longer registered is said under it), the words always added and the Auto memory switch (B4, B6, B8, B9).
Hide keeps Hide's own icon and offers no face to pick.
A save sends one `bot_create` or `bot_edit` with the fields that changed, and the window stays until the core takes it, saying a refusal under the fields (an empty or long name, 32 bots on the device, a picture past 1 MB); a made bot's room comes forward.
`봇 지우기…` asks once (`BotDeleteDialog`): the thread count and the bot's memory go and cannot come back, and while sessions it started still run, that they keep running as the operator's own (B28).
A thread that asks the operator is its own 내 차례 line (`SidebarDeskAskRow`), in the 프로젝트 list's Needs You and in the 태스크 list's 내 차례, ordered among the other lines by when it began to wait: the Needs You mark and Hide Bot's face, the thread's first post on one line with how long it has waited, and a warning line of what it asks.
A waiting card's line names what it asks leave for (`명령 실행을 허락해 주세요`, `파일 수정을 허락해 주세요`, `파일 읽기를 허락해 주세요`, `작업을 허락해 주세요`), and stays until the card is answered or closed; a reply Hide AI read as a question is that question, and leaves once the thread's replies are read.
The thread's agent's own question (`hide thread ask`, its question card in the replies) is that question's first line, and stays until the operator answers it, across restarts, whatever a stop cut between the two files that hold it ([ADR 0066](../adr/0066-hide-bot-threads.md)); it comes before any other line of the thread's (PRD Hide Bot 2 B18).
A session the thread started never has a line of its own: when it asks and the thread cannot take it up (stopped or signed out), rests with the question still open, or waits on a sign-in or a permission, the thread's line is `<session> · <what it asks>`, and it leaves once the session no longer asks or the thread's turn takes it up (B17, B19, B45).
The core names the lines (`agent_scope.desk_asks`) and holds their words (`desk_threads.asks`); the 내 차례 count and the app icon count each line once, and the phone shows none.
Pressing a line, from any screen, opens Hide Bot with that thread's replies tab at the right, a thread older than the newest fifty too.
A line that appears is one desktop notice under the Needs You switch, its first post as the title and `Hide Bot · <what it asks>` as the body; a line that goes takes its notice back, and a click opens the thread as the line does.

## The room

Each bot has its own room, which lists that bot's threads alone (PRD Hide Bot 2 D-06, B7); a core before many bots has Hide's one room.
The room's head is the bot's face and name, the agent a new post goes to (`새 글은 Claude Code`), the project filter, and two counts while they are not zero: `작업 중 n` (threads thinking, waiting for a seat or with a session working) and `물음 n` (threads that ask).
Each press of a count opens the next of the room's threads it counts at the right, oldest first and the oldest again after the newest (`nextThread`).
The filter (`모든 프로젝트 ▾`) lists each registered project the room's threads went to with its thread count, then `프로젝트 없음`; a pick shows that project's threads alone, kept per bot by the core (`desk.lane.bot_filters`, dropped with its bot), and a filter that leaves no thread says so with `모든 프로젝트 보기` (B11).
The center is the list of posts in the order they were posted, oldest at the top, under a caption for each day (`오늘` for today); a post never moves when its thread works.
A row is who wrote it and when, the post's words on one line, the files the post carried, a second line shaped as a sidebar task row (the thread's status mark, the mark of the agent that answered, then Hide Bot's last reply on one line), and a footer of its counts; other writers, such as an automation, will write posts here later, so who wrote it always shows.
The files are the conversation's sent-file tiles at the composer tray's size, a picture as its thumbnail and any other file as its name, the first three and `+n` past them; a picture this window holds no thumbnail of is read back from the core's machine, where Hide Bot keeps the files, only while its row is on screen and behind the open conversation's pictures (a picture a row still waits to read gives way when its row leaves the screen, and moves ahead when the conversation asks for it), and a press opens it large as in the conversation.
At the bound of pictures kept a row's pictures are let go of before the conversation's, so a row that loses one, or reads none, shows that file as its name.
A file that is not a picture opens nothing, as in the conversation (`docs/ui-behavior/session-thread.md`), so a press on its tile in the row opens the thread as a press anywhere else on the row does.
The reply line is Hide AI's one line about that reply, the same read that decides whether it asks (`desk_threads.rows[].summary`), so it costs no second call; before the read lands, with Hide AI off or failing, it is the reply's first line without Markdown marks, and a reply that started a session or handed a letter names that session or its receiver.
The status mark is the sidebar's (`StatusMark`) and the core picks it from the thread's state (`desk_threads.rows[].mark` and `mark_read`): the operator's turn while the thread's ask stands in 내 차례 (a card that waits, a session it started asking from there with a native question or an approval, both until answered, or a question Hide AI read that the operator has not read), the same mark dimmed once a question Hide AI read has left 내 차례, the working dot while it thinks or a session works, the working-colour ring while it waits for a seat, and the resting ring otherwise; the mark never says unread.
A post with no reply yet has the same line with the state's word in place of the reply (`대기 중 · 2번째`); a done or stopped one with no reply has none.
The footer is `답글 n · 세션 n` in muted words with a zero count left out, after a red `멈춤` for a stopped thread, then the first registered project the thread's sessions went to with `+n` for the rest (`desk_threads.rows[].projects`), none drawn for a thread with none; a press on that project filters the room by it (B10, B11); no other state is a word on the row, and no row dims as a whole.
A row's right-click holds `스레드 열기 ↵`, `안 읽음으로 표시`, `대화창에 @로 넣기`, `첫 글 복사`, `멈추기` and `대기 취소`, one that cannot apply dimmed with its reason (`답글이 아직 없어요`, `답하는 중 아님`, `기다리는 중 아님`); nothing there deletes (B12, drawing ③).
`대화창에 @로 넣기` puts the thread's chip at the end of the Hide Bot box written in last, a room's new-post box or a thread's reply box, else the room's new-post box, and brings that box's room forward (B13).
A thread with a reply no window has read has a mark at the row's left edge, the operator's turn for a thread that asks and the unread dot otherwise, and its words bold; no row has a fill of its own in any state.
The reply line is one type step under the words and muted, read or not, and stays stronger than the bottom line's counts at caption size.
Reading its replies tab takes the dot and the bold away in every window, always, even while an approval or a native question of the thread still waits in 내 차례, whose turn mark stays bright (a question Hide AI read leaves 내 차례 in the same moment and its mark dims); the question stays until the thread's next turn, which keeps the last reply's line on the row while it runs.
A post waiting for a seat carries `취소`, which takes the post back into the center box with its files.
While older threads exist, `이전 스레드 더 보기` at the top reads the next fifty older ones (`desk_thread_call` `list`).
The center box posts a new thread; while a thread or a session is open at the right the right side stays, and the new post shows `생각 중` in the list; with only 개요 at the right, the new thread opens there.

## A thread at the right

A press on a row opens its thread at the right, drawn as the room's right side is: the thread's first post, two lines, which a press unfolds with its chips, its files under it at the tray's size whether it is unfolded or not, `나 · <time> · <agent>` under it, and `✕`, which goes back to 개요.
A session chip in the thread's replies opens that session's tab when the thread started it, and otherwise as a quick view (D-28, B23; drawing ④): the session beside the room under `‹ #9 <thread title>`, `잠깐 보기` and `↗ 탭으로`, the last going to the session's own tab (`QuickViewCrumb`, `web/src/components/desk/glance-panel.tsx`; the thread it came from is the window's `deskRoom.from`).
`‹` and Escape step back once (B24, `stepBack` in `web/src/deskRoom.ts`): from a quick view to the thread whose chip opened it, from a session tab to the thread's replies, and from the replies to 개요.
Under it a strip of tabs: `답글 n`, then one tab per session the thread started, in the order it started them, a finished session's tab dimmed and a Conductor's tab led by the mission mark in place of its agent's, its turn mark kept (PRD Hide Bot 2 D-44, B48); `답글 n` stays at the left, and past the strip's width the session tabs slide under it by two fingers or the wheel, with no scrollbar and a fade at an edge that hides more, never folding, the chosen tab sliding into sight by itself and the open replies or session staying as they are (D-37, B39; `ThreadTabStrip`, `web/src/components/desk/desk-thread-panel.tsx`).
Under the replies tab's head one line gathers what the thread's sessions made, as a session tab's line does for one session (D-43, B47; `ThreadShelfLine` in `web/src/DeskScreen.tsx`, `threadShelf` in `web/src/deskThreads.ts`): each mission its sessions lead as the one-line mission chip, then `뷰 N` over the Views every session opened and the ones the bot opened in this thread, and the pull requests of every session and its descendants, a mission's workers' among them, a lone one as its mark and several as `PR n`, each once; a chip opens as it would from its session's tab, and a thread that gathered nothing has no line.
A session the thread starts adds its tab with a dot and the replies tab stays in front; a press on a session's card in the replies goes to its tab.
A session tab draws that session as the session beside Hide Bot does, its head one line with no way back of its own.
In Hide Bot's room a 내 차례 row of a session a thread started opens it as that thread's tab, ⌘K opens any other session at the right with no tab strip, and a sidebar row goes to the session's own tab, the room leaving the front (B22).
The replies tab is the thread's conversation after its first post, drawn as Hide Bot's conversation always was, the reply being written under it.
A post's right-click there, the operator's or the bot's, holds `글 복사` and `인용해 답글`; on a file it adds `열기` (a picture large in the app, any other file in its default application on the machine Hide Bot keeps it on, dimmed with its reason elsewhere), the file manager's item and `경로 복사` (B12, drawing ⑥).
`인용해 답글` sets the post over the thread's box, `<who> · <time> 글에 답글` with its first line and `✕` to take it out; the next reply sends it ahead of its words as a Markdown quote whose head links the post (`> [배포 점검 · 13:24](#item-42)`), and the sent reply draws it as a quote block whose press brings the post into view and lights it once, while the post is among the conversation's read items (`web/src/deskQuote.ts`, D-29, B14).
A session tab's right-click holds `세션으로 가기`, `이 자리에서 터미널로 ⌘J`, `대화창에 @로 넣기` and `세션 이름 복사`, an ended session's tab offering its name alone (B12, B13).
A letter a session the thread started sent it is the conversation's letter band from that session (`←`, its chip, its kind and first line, opening to the whole letter), never the operator's bubble, and the reply that read it follows; what the thread's agent typed or pressed in one of its sessions' prompts is one muted line, `↳ <session> Hide Bot이 답함 · <what it sent>` (PRD Hide Bot 2 B16, B17).
The agent's question to the operator is its card on the ask surface, as an approval card is: `확인 · Hide Bot이 물어요` and the session's chip when it asked about one, the question, the agent's choices as `secondary` buttons, and under them `세션으로 가기` and `직접 답하기` as words; `직접 답하기` opens one line whose words go as a choice's do, and a question with no choices opens it at once (B18, B46).
An answer, from the card or from the box, is the thread's reply: it waits its turn as any reply does, the card folds to one dim line (`답함 · <question>`) and the thread's 내 차례 line leaves, and the agent reads the question with the answer and passes it on to its session.
A press on the card names the card, so a card a newer question replaced, or one answered from another window, answers nothing (`이미 답했거나 새 물음으로 바뀐 물음이에요`); its words are the answer whatever they look like, while an agent command typed in the box (`/compact`) runs as a command and leaves the card waiting.
A refused answer says why under the box and leaves the card to answer again.
The waiting card stays in the thread past the conversation's cap, and the line Needs You keeps is the one record of the question: an answer carries the question and its session to the agent from it, and a card that waits without that record (a restart between the two files' writes) folds as replaced once the thread is read.
The thread holds one question: when its agent asks again before the operator answered, the new card takes the 내 차례 line and the earlier one folds to one dim line (`바뀜 · <question>`), since what it asked no longer stands.
The thread's own box writes to the thread's agent, which the bar names and does not change; its model and effort can change; what is typed and attached stays with each thread while the operator moves between tabs and threads.
A reply sent while Hide Bot writes waits over the box as a dimmed bubble with `취소`, at most eight a thread; ■ pauses them as it pauses a session's line.
A thread whose agent is switched off, not installed or signed out is read only: its box says why in one line with a way to Settings › Agents.
The replies tab seen while the window holds the keyboard reads the thread's replies in every window (`desk_thread_seen`).
A thread the sweep deleted closes at the right, and a chip that names it is dimmed and does not open.

## Threads in the box's `@` menu

The `@` menu of both boxes lists the room's bot's threads beside sessions and projects, each with the bot's face, its number, its title and its state; numbers run across every bot (PRD Hide Bot 2 B15, D-18); a picked thread is a chip, and a sent chip opens its thread, one older than the newest fifty too.
A title with brackets or line breaks is cut to one plain line for its chip.

## Settings

Settings › Labs › Hide Bot keeps the session cap, `동시 실행 상한` (1 to 8), and under it the conversation cap, `동시 대화 상한` (1 to 8, 8 by default), the threads Hide Bot answers at once.
Settings › Bots opens with Hide Bot's own row above the connected bots: its face, `Hide Bot` and `내장`, on or off as Labs has it, where it runs and the threads in progress; it is never counted in the bots' `n / 16`, and a press opens Settings › Labs.
