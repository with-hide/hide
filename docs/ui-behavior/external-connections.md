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

## A bot's 다른 곳에서 온 대화 part

In the bot's overview, `다른 곳에서 온 대화` comes first after the top line, over projects and automations, so a new answer there is seen (Doop page 단축키로 묻기 리디자인 ④): one row per place talk comes from (mission-156, E3, Doop frame ⑤).
Its heading has a conversation icon, a muted count of its rows, and `＋ 연결하기` on the right, which a core that keeps no connections leaves out.
An empty section reads `밖의 AI가 이 봇에게 말을 걸어요`.
The bot's hotkey conversation comes first, as [ask-window.md](ask-window.md#where-it-shows) says; a press opens it at the room's right.
Each connection's row shows its letter face, its name in bold, its last use on the right and `글 N개` below.
Pressing the row leaves the overview open.
On hover or keyboard focus, `⋯` takes the place of the time.
It opens the same menu as a right-click on the row, with just `끊기` in the destructive colour.
This disconnects immediately.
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

A waiting code shows `연결 기다리는 중 · N분 남음`, `문장 복사` and `취소` in the overview.
Copy reads the live code again from the core.
A code works once, for ten minutes, and is lost on restart.
After expiry, `코드 만료` and `새 코드` replace the wait and copy controls.
The new code opens in a fresh sentence.

## Who wrote a post

The thread list, the thread body, waiting messages and the phone share the same author labels.
The operator's own post reads `나`.
When a local program uses `--from Muse` with send or reply, the operator's face and name stay and a muted ` · Muse에서` follows without a chip.
A missing source reads as plain `나`, including on older screens that do not read the field.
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
To disconnect, turn bots on and use the overview, or run `hide bot leave` from the connected program.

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
