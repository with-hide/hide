# Bot connections

- Code: `web/src/settings/ConnectDialog.tsx`, `web/src/settings/BotsTab.tsx`, `web/src/settings/deviceWays.css`, `web/src/externalTools.ts`, `web/src/accessCall.ts`, `web/src/components/desk/glance-connections.tsx`, `web/src/components/desk/post-author.tsx`, `web/src/components/sidebar-bots.tsx`, `web/src/mobile/BotsScreen.tsx`, `web/src/mobile/BotThread.tsx`, `web/src/mobile/botDesk.ts`, `hide-core/src/runtime/access.rs`, `hide-core/src/agent_state/tally/phone/bot_thread.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

An outside program can join one bot to hand it work and read its conversation and threads.
It can reply only in threads it opened.
A program on the same computer can also run Hide directly as the operator.
The core keeps bot connections and waiting codes in its `access` section.
Only this computer's own window can make or copy a code or disconnect a program.
Another computer's view shows the bot's connections without those controls.
The phone shows who wrote a post and leaves connection management to the computer.

## A bot's 외부 대화

`바깥에서 온 대화` is a part of the bot's 개요 (contract B17, drawing 18; mission-168, Doop frame 17, design.md settled 4; `OutsideSources` in `web/src/components/desk/glance-connections.tsx`): one row per place the bot's talk from outside came from, `Hide & Peek` first ([ask-window.md](ask-window.md#where-it-shows)), then each connection, each program of this computer by its name and `터미널`, the one that moved last first, as the core lists them (`desk_threads.bots[].outside`, the 32 that moved last and every connection that stands), a connection that has not talked yet among them.
A row is the place's face, its name, what it is (`단축키로 물은 것`, `연결됨` or `끊김`, `이 컴퓨터의 프로그램`), how many threads came from it, `새 답` while one of them the window holds has an answer not read, when it last talked, and under it its newest talk, the title of its newest thread as its row shows it (`last_words`, the core's; the newest row the window holds of it from an older core).
`모두 n ›` at the part's head, `n` every thread that came from outside, `n+` once the core left places out past those it lists (`outside_more`), and a row's press list that talk in the 스레드 tab, every place's or that place's alone, under `‹ 스레드 › 외부 대화` or `‹ 스레드 › <place>`, whose `‹` gives the list back to the room's threads (`OutsideTalks`, `DeskRoomWindow.outside`); what comes from outside stands in the bot's lasting conversation and in the room's threads nowhere, and what of it needs the operator stands in 개요's `지금` too.
There the threads stand grouped by where they came from, each group under that name with how many came, `Hide & Peek` first with its many conversations ([ask-window.md](ask-window.md#where-it-shows)), each group's four that moved last and then `N개 더 보기`, a place past those the core lists standing once a thread of it was read, its number once all were; a thread is the row 개요 draws everywhere ([room.md](hide-bot/room.md#now)) with how long ago it last moved at its end, read 50 at a time, the newest activity first, and its press opens it.
On hover or keyboard focus, a live connection's row shows `⋯` in place of its time, and the same menu opens on a right-click on the row, with just `끊기` in the destructive colour, in 개요 and in the 스레드 tab's group.
This disconnects immediately; the place stays while it has a thread, and goes with its last one.
`다른 곳과 연결하기` stands under the rows, left out by a core that keeps no connections and in another computer's window; with no place and no waiting code it stands alone.
Deleting the bot says in its confirmation that its connections will close too, `외부 연결 N개도 끊겨요`.

## Making a bot connection

`＋ 연결하기` opens a dialog headed by the bot's face and `<bot> 봇을 밖에 연결하기`.
The picture shows an outside AI handing the bot work and getting its answer.
It has a text alternative and plays only while on screen.
Reduced motion keeps the first scene.
A sentence and a warning explain what the AI can do.
The name starts with an ASCII letter or digit and can contain up to 64 ASCII letters, digits, dots, underscores and hyphens.
The make button stays off until the name matches this format.
If the core refuses a name, the field shows the reason in the destructive colour and a screen reader announces it.
The name may already be in use or reserved by an operating system, or the computer may already have 16 connections or four waiting codes.
On success, the dialog shows a sentence with `복사` and `닫기`.
The sentence names the bot, says the program may run it on any computer, includes the one-line install commands for macOS/Linux (`curl -fsSL https://withhide.dev/cli | sh`) and Windows PowerShell (`irm https://withhide.dev/cli.ps1 | iex`), and asks it to run `hide bot join <code>` and then follow `hide guide bots`.

A waiting code shows `연결 기다리는 중 · N분 남음`, `문장 복사` and `취소` over `다른 곳과 연결하기` in 개요's `바깥에서 온 대화`.
Copy reads the live code again from the core.
A code works once, for ten minutes, and is lost on restart.
After expiry, `코드 만료` and `새 코드` replace the wait and copy controls.
The new code opens in a fresh sentence.

## Who wrote a post

The thread list, the thread body, waiting messages and the phone share the same author labels.
The operator's own post is a bubble at the right with no name; where a list names its writer, it reads `나`.
When a local program uses `--from Muse` with send or reply, the bubble keeps a caption over it, `나` and a muted ` · Muse에서`, without a chip.
A missing source reads as a plain post of the operator's, including on older screens that do not read the field.
The program's messages count as the operator's in input history.
Changing source starts a new group, including a change between a local program and a plain operator post.
An automation has its own name, the `자동화` chip and the repeat face.
A bot connection keeps its name at the time of writing, its letter face and the `외부 연결` chip even after disconnection.
When a program answers a question, the answered line shows the answer, who sent it and when.
The phone reads the optional `from` and `connection` fields on rows and messages.

## Approvals stay in Hide

While a bot connection can read a thread, an approval card says `허락은 Hide에서만 할 수 있어요. 바깥 AI는 답하지 못해요` under its reason with a lock.
Only the operator can give approval.

## Settings › 봇

Settings › 봇 holds the shared switch, task location and conversation cap.
When the switch is off the sidebar's bot section and its connection lists disappear.
To disconnect, turn bots on and use 개요's `바깥에서 온 대화`, or run `hide bot leave` from the connected program.

## The Beta chip

The sidebar's bot head carries a `Beta` chip right after `봇`, grey words in a thin outline, the same word in every language (B45, D-44; beta-chip.html candidate A).
It sits inside the head's fold button, as beta-chip.html candidate A draws it, and has no action of its own: a press anywhere on `봇 Beta ▾` folds the section, so the head has no dead spot, and the chip stays while the section is folded.
Hovered it says `베타: 바뀌거나 빠질 수 있어요`, and a screen reader hears that line in place of the word.
The phone's bot tab and Settings › 봇 carry no chip.

## The first post's program

A bot's first post to an agent whose connecting program Hide has not fetched yet says, as its notice, `<agent> 연결 프로그램을 받는 중 · 처음 한 번만`, and the post is kept while it waits (B44).
A fetch that failed says `<agent> 연결 프로그램을 받지 못했어요 · <reason>` with `다시 받기`, and the post is still kept.

## Keyboard and languages

Every press here is a button reachable by Tab, every picture has a text name, and every warning is said in words, never by colour alone (B41).
Every line is in English, Korean, Simplified Chinese and Japanese (`web/src/i18n/resources/externalTools.ts`, `desk.ts`, `deskBots.ts`).
