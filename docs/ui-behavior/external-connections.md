# Outside connections

- Code: `web/src/settings/ExternalToolsTab.tsx`, `web/src/settings/ConnectDialog.tsx`, `web/src/settings/BotsTab.tsx`, `web/src/settings/deviceWays.css`, `web/src/externalTools.ts`, `web/src/accessCall.ts`, `web/src/components/desk/glance-connections.tsx`, `web/src/components/desk/post-author.tsx`, `web/src/components/sidebar-bots.tsx`, `web/src/mobile/BotsScreen.tsx`, `web/src/mobile/BotThread.tsx`, `hide-core/src/runtime/access.rs`, `hide-core/src/agent_state/tally/phone/bot_thread.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

An outside connection is a program or an AI outside Hide's panes that reaches Hide under a name (PRD external-connections).
A bot connection talks to one Hide bot as a person in its room would; a full connection runs every command the operator can, but adding or removing a device.
The core owns every connection, request and waiting code in its `access` section; every screen here draws that section, and every press is one `access_*` event or, for a code, one `access_call` (`web/src/accessCall.ts`).
Only this machine's own window makes, approves, copies or disconnects (B38): another machine's view lists the same connections under the same names and offers none of those presses.
The phone lists no connections yet; it names a connection only as the writer of its posts ([What each system supports](../install/systems.md#what-each-system-supports)).

## Settings › 외부 연결

The page lists every way a program outside Hide reaches it (B20, B26, B27, B30; final3.html ⑤).
One line on top says that anyone who can talk to a connected AI can move Hide with it.
While Hide Bot is off, a second line says bot connections wait for it, `봇을 켜야 봇 연결을 쓸 수 있어요`, with `봇 설정 열기`, which opens Settings › 봇 (B30).

`연결 요청` stands first, and only while a request waits.
Each request a program put up itself (`hide bot request`) is one row on the warning tint: the letter face it will get, its name, `→` and the bot's face and name for a bot connection or the `전체 연결` pill for a full one, and one line in the warning colour that says what it asks for, `강의준비 봇과 대화하려고 해요. 봇은 Hide에서 모든 일을 할 수 있어요` or `나처럼 모든 명령을 쓰려고 해요`, then when it asked (D-28).
The row offers `거절` and `승인` and nothing to choose: the program said what it wants, and the operator only answers.
A request the operator pressed that changed before the answer reached the core says `요청이 바뀌었어요` (B23, `pressOutcome`): on the new request a program put up under the same name, or where the requests stand when the request was gone and the approval made nothing.
While a request waits it also stands as one line of the desktop's 내 차례, whose press opens this page, and its arrival is one notice in the corner ([A connection request](workspace.md#a-connection-request)).

`전체 연결` lists the full connections and the codes made for one, with `＋ 전체 연결 만들기` at its head.
Each row is the letter face, the name, and one line, `에이전트 N · 미션 N · <when> 사용`, each piece kept whole when the line wraps.
A connection that started agents or missions also says, in a warning note, that what it started stays the operator's once it is disconnected (B27).
`끊기`, in the destructive colour, disconnects at once with no confirmation; its accessible name is `<name> 끊기`.

`봇 연결` lists the bot connections and the codes made for one.
Each row reads `Hermes → 강의준비` with the bot's face, `글 N개 · <when>` under it, `봇 개요 ›`, which closes Settings on that bot's room while Hide Bot is on, and `끊기`, which stays while Hide Bot is off.
A bot connection is made from the bot's overview, so an empty list says so: `봇 연결이 없어요. 봇 개요에서 연결해요`.

A code that waits for its AI is a row with the face dimmed, `연결 기다리는 중 · N분 남음` and `문장 복사` and `취소`; once the code ran out it says `코드 만료` with `새 코드`, which opens the sentence with a new code and ten more minutes (B3, B24).
`문장 복사` reads the live code again from the core.
A code is single-use and lives ten minutes; the codes live in the daemon's memory only, so a restart drops them.

## The make dialogs

Both kinds are made in one short dialog (B2, B3, B4, D-43; final3.html ②): a picture, one line, one warning line in the warning colour, and the name.
The bot connection's dialog is titled with the bot's face and `<bot> 봇을 밖에 연결하기`; the full connection's is `전체 연결 만들기`.
The picture is the device cards' drawing (`deviceWays.css`): Hide's outside on the left, Hide on the right, and two scenes taking turns on the wire between, `일을 맡겨요` then `답이 와요` for a bot, `명령해요` then `바로 실행돼요` with Hide's agents, missions and panes lighting for a full connection.
It is one image to a reader, named by what both scenes say, and it plays only while on screen; a reduced-motion setting keeps the first scene.
The name takes letters, digits, `.`, `_` and `-`, 64 at most, and the make button is off until the name is one the core takes.
A name the core refuses says why under the field, in the destructive colour and read out at once: the name taken, the 16 connections full, four codes already waiting, or a name no system can use; nothing is made.
Made, the dialog gives way to the sentence for the AI or program that will use the connection, `Hide의 <bot> 봇과 연결해 주세요. <machine>에서 \`hide bot join <code>\` 명령을 실행하고, 연결되면 \`hide guide bots\`를 읽고 그대로 따라 주세요.`, with `복사` and `닫기`.

## A bot's 외부 연결 part

A bot's overview has `외부 연결 N` right under its automations, drawn by the parts every overview part uses (B1, B5; final3.html ①, Doop final ⑧; operator 2026-12-06): the plug in the icon's column, the name in the body's ink with its count dim, `외부 연결` alone with none.
`＋ 연결하기` is always at its head, where the automations part has `＋ 새 자동화`, and opens the bot connection's dialog with that bot.
With no connection the part says one quiet line, `밖의 AI가 이 봇에게 말을 걸어요`, its words on the name's.
Each connection is a row: its letter face in the icon's column, its name in bold with its last use at the right, and `글 N개` under it.
A press on the row opens Settings › 외부 연결; on hover or focus its `⋯` takes the place of the time, and a right-click on the row opens the same menu at the pointer: `설정에서 보기` and, in red, `끊기`, which says when the connection's work stays the operator's.
A code made for the bot that waits for its AI is the settings row in the part's size.
A connection is listed in both places at once: the bot's part and Settings › 외부 연결 read the same section.
Deleting the bot says in its confirm that its connections are disconnected too, `외부 연결 N개도 끊겨요` (B29).

## Who wrote a post

A post in a bot's room says who wrote it, the same in the thread list's row, the thread's body, a post waiting in its line and on the phone (B11, D-25, D-29, D-34; `web/src/components/desk/post-author.tsx`).
The operator's post is `나` with the operator's face.
An automation's is its name with the `자동화` chip and the repeat face.
A connection's is the name it had when it wrote, with the `외부 연결` chip and its letter face, a dashed tile drawn in the automation's face slot; a later disconnect leaves the name as it was, and no connection's post ever reads `나`.
Two posts of the same writer in a row join one message, and two writers never do.
A question an outside connection answered reads as the connection's words, its name and when, `답함 · "응 보내줘" · Hermes 13:14`, where the operator's answered line reads the question.
The phone draws the same with the same parts: a row of the bots list leads with the writer's face and name, and an automation's or a connection's post in a thread names it above the words with its chip, from the core's `connection` field on the row and on each post.

## Approvals stay in Hide

While an outside connection can read a bot's threads (one of that bot's bot connections, or any full connection), an approval card in that bot's thread says `허락은 Hide에서만 할 수 있어요. 바깥 AI는 답하지 못해요` under its reason, with a lock (B12, B13).
The connection reads the card's question and waits; only the operator answers it.

## Settings › 봇

Settings › 봇 holds what every Hide bot shares (B43): one line, `Hide의 봇이 함께 쓰는 설정이에요. 봇마다의 설정은 그 봇 화면 위쪽의 ⚙에 있어요.`, then `봇 사용`, on from the start, `일 위치` and `동시 대화 상한`, with no heading (mission-135); each bot's agent is its ⚙'s.
Off, the sidebar's bot section goes and bot connections rest, which the switch's line says.
Labs is gone: every way in that opened it opens 봇.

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
