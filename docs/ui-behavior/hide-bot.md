# Hide Bot's threads

- Code: `web/src/deskThreads.ts`, `web/src/deskThreadCall.ts`, `web/src/components/desk/desk-thread-list.tsx`, `web/src/components/desk/desk-thread-panel.tsx`, `web/src/components/desk/desk-chat.tsx`, `web/src/components/desk/bot-ask-card.tsx`, `hide-core/src/runtime/desk/ask.rs`, `hide-core/src/runtime/desk/parent.rs`, `web/src/sentPictures.ts`, `web/src/components/sidebar-desk-ask-row.tsx`, `web/src/ownAsks.ts`, `web/src/agentNotices.ts`, `web/src/settings/ExternalToolsTab.tsx`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/desk/thread_store.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## The name and the face

What the code still calls Desk is Hide Bot on every screen: the sidebar, the room, Settings › Labs, the command palette, the shortcut help and the notices, in every language the catalogs carry.
Hide Bot's face is the blinking Hide icon (`design/brand/hide-icon-blinking.svg`, `HideBotFace` in `web/src/AgentMark.tsx`), drawn wherever Hide Bot is: its sidebar row, the room's head, a thread's replies, its 내 차례 rows, the `@` menu's threads and Settings › Bots; Hide AI keeps its own mark (`HideMark`).
The rest of the room (the session beside it, its desk, 한눈에, the composer's menus and the conversation's parts) is [Desk and the Hide AI tool](desk.md#desk), read with Hide Bot for Desk.

## The sidebar row and 내 차례

While Settings › Labs › Hide Bot is on, the sidebar's Hide Bot row stands between the Overview row and the `미션` row with Hide Bot's face and name, and nothing else while no thread holds an unread reply; on a device reached over SSH or WSL alone it is dimmed with its reason ([Device rail](devices.md#device-rail)).
A thread that holds a reply no window has read puts one dot on the row (`desk_threads.unread`); a thread that asks is never marked there, since it stands in 내 차례 of its own.
A thread that asks the operator is its own 내 차례 line (`SidebarDeskAskRow`), in the 프로젝트 list's Needs You and in the 태스크 list's 내 차례, ordered among the other lines by when it began to wait: the Needs You mark and Hide Bot's face, the thread's first post on one line with how long it has waited, and a warning line of what it asks.
A waiting card's line names what it asks leave for (`명령 실행을 허락해 주세요`, `파일 수정을 허락해 주세요`, `파일 읽기를 허락해 주세요`, `작업을 허락해 주세요`), and stays until the card is answered or closed; a reply Hide AI read as a question is that question, and leaves once the thread's replies are read.
The thread's agent's own question (`hide thread ask`, its question card in the replies) is that question's first line, and stays until the operator answers it, across restarts, whatever a stop cut between the two files that hold it ([ADR 0066](../adr/0066-hide-bot-threads.md)); it comes before any other line of the thread's (PRD Hide Bot 2 B18).
A session the thread started never has a line of its own: when it asks and the thread cannot take it up (stopped or signed out), rests with the question still open, or waits on a sign-in or a permission, the thread's line is `<session> · <what it asks>`, and it leaves once the session no longer asks or the thread's turn takes it up (B17, B19, B45).
The core names the lines (`agent_scope.desk_asks`) and holds their words (`desk_threads.asks`); the 내 차례 count and the app icon count each line once, and the phone shows none.
Pressing a line, from any screen, opens Hide Bot with that thread's replies tab at the right, a thread older than the newest fifty too.
A line that appears is one desktop notice under the Needs You switch, its first post as the title and `Hide Bot · <what it asks>` as the body; a line that goes takes its notice back, and a click opens the thread as the line does.

## The room

The room's head is Hide Bot's face and name, the agent a new post goes to (`새 글은 Claude Code`), and two counts while they are not zero: `작업 중 n` (threads thinking, waiting for a seat or with a session working) and `물음 n` (threads that ask).
Each press of a count opens the next of its threads at the right, oldest first and the oldest again after the newest (`nextThread`).
The center is the list of posts in the order they were posted, oldest at the top, under a caption for each day (`오늘` for today); a post never moves when its thread works.
A row is who wrote it and when, the post's words on one line, the files the post carried, a second line shaped as a sidebar task row (the thread's status mark, the mark of the agent that answered, then Hide Bot's last reply on one line), and a footer of its counts; other writers, such as an automation, will write posts here later, so who wrote it always shows.
The files are the conversation's sent-file tiles at the composer tray's size, a picture as its thumbnail and any other file as its name, the first three and `+n` past them; a picture this window holds no thumbnail of is read back from the core's machine, where Hide Bot keeps the files, only while its row is on screen and behind the open conversation's pictures (a picture a row still waits to read gives way when its row leaves the screen, and moves ahead when the conversation asks for it), and a press opens it large as in the conversation.
At the bound of pictures kept a row's pictures are let go of before the conversation's, so a row that loses one, or reads none, shows that file as its name.
A file that is not a picture opens nothing, as in the conversation (`docs/ui-behavior/session-thread.md`), so a press on its tile in the row opens the thread as a press anywhere else on the row does.
The reply line is Hide AI's one line about that reply, the same read that decides whether it asks (`desk_threads.rows[].summary`), so it costs no second call; before the read lands, with Hide AI off or failing, it is the reply's first line without Markdown marks, and a reply that started a session or handed a letter names that session or its receiver.
The status mark is the sidebar's (`StatusMark`) and the core picks it from the thread's state (`desk_threads.rows[].mark` and `mark_read`): the operator's turn while the thread's ask stands in 내 차례 (a card that waits, a session it started asking from there with a native question or an approval, both until answered, or a question Hide AI read that the operator has not read), the same mark dimmed once a question Hide AI read has left 내 차례, the working dot while it thinks or a session works, the working grey's ring while it waits for a seat, and the resting ring otherwise; the mark never says unread.
A post with no reply yet has the same line with the state's word in place of the reply (`대기 중 · 2번째`); a done or stopped one with no reply has none.
The footer is `답글 n · 세션 n` in muted words with a zero count left out, after a red `멈춤` for a stopped thread; no other state is a word on the row, and no row dims as a whole.
A thread with a reply no window has read has a mark at the row's left edge, the operator's turn for a thread that asks and the unread dot otherwise, and its words bold; no row has a fill of its own in any state.
The reply line is one type step under the words and muted, read or not, and stays stronger than the bottom line's counts at caption size.
Reading its replies tab takes the dot and the bold away in every window, always, even while an approval or a native question of the thread still waits in 내 차례, whose turn mark stays bright (a question Hide AI read leaves 내 차례 in the same moment and its mark dims); the question stays until the thread's next turn, which keeps the last reply's line on the row while it runs.
A post waiting for a seat carries `취소`, which takes the post back into the center box with its files.
While older threads exist, `이전 스레드 더 보기` at the top reads the next fifty older ones (`desk_thread_call` `list`).
The center box posts a new thread; while a thread or a session is open at the right the right side stays, and the new post shows `생각 중` in the list; with only 한눈에 at the right, the new thread opens there.

## A thread at the right

A press on a row opens its thread at the right, drawn as the room's right side is: the thread's first post, two lines, which a press unfolds with its chips, its files under it at the tray's size whether it is unfolded or not, `나 · <time> · <agent>` under it, and `✕`, which goes back to 한눈에.
Escape steps back once: from a session tab to the thread's replies, and from the replies to 한눈에.
Under it a strip of tabs: `답글 n`, then one tab per session the thread started, in the order it started them, a finished session's tab dimmed; tabs past the strip's width fold into `+n`, and a tab picked there comes into the strip in place of the last one shown (`fitTabs`).
A session the thread starts adds its tab with a dot and the replies tab stays in front; a press on a session's card in the replies goes to its tab.
A session tab draws that session as the session beside Hide Bot does, its head one line with no way back of its own.
In Hide Bot's room a sidebar row or a 내 차례 row of a session a thread started opens it as that thread's tab; any other session opens at the right with no tab strip.
The replies tab is the thread's conversation after its first post, drawn as Hide Bot's conversation always was, the reply being written under it.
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

The `@` menu of both boxes lists threads beside sessions and projects, each its number, its title and its state; a picked thread is a chip, and a sent chip opens its thread, one older than the newest fifty too.
A title with brackets or line breaks is cut to one plain line for its chip.

## Settings

Settings › Labs › Hide Bot keeps the session cap, `동시 실행 상한` (1 to 8), and under it the conversation cap, `동시 대화 상한` (1 to 8, 8 by default), the threads Hide Bot answers at once.
Settings › Bots opens with Hide Bot's own row above the connected bots: its face, `Hide Bot` and `내장`, on or off as Labs has it, where it runs and the threads in progress; it is never counted in the bots' `n / 16`, and a press opens Settings › Labs.
