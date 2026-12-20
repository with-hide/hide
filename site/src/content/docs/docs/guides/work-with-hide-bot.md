---
title: Work with Hide Bot
description: Talk to a bot in plain words. It checks things every morning, tells you when CI ends, calls you at a set time, and does long research in a thread.
features: [hide-bot]
---

**Use when** you want to hand work to an agent in words and come back only when it has something for you.

![Hide's room: the conversation at the left, a thread's line under the message that started it, and Overview at the right](/assets/docs/hide-bot/room.webp)

A bot is an agent you talk to in its own room. Each bot keeps one lasting conversation, so you never start over. Long work goes into a thread under the message that asked for it, and the conversation stays short. With `Use Auto memory` on, it keeps what it learned in past talks.

Open a bot from the sidebar's `Bots` section. `Hide` is the first bot and is always there. Press `+` to make another one with its own name, agent and start folder.

## A morning check

**The situation.** Every morning you look for questions you have not answered and for new issues. Most days there is nothing new.

**Type this:**

```text
Every weekday at 9, tell me about questions I have not answered and new issues
```

![The bot's reply with its automation card: When, Task, Check, Notify and Until](/assets/docs/hide-bot/morning.webp)

**What you see.** The bot answers with an automation card under its reply. `When` says `Weekdays 09:00`, `Check` says how it looks, and `Notify` is `Tell me when there is something`. Press `Try once now` to see a run at once.

- Each run works in the automation's own thread, the same one every time.
- When a run finds something, the bot says it in the conversation, with the automation's thread line under its message.
- A quiet run stays in its thread. Hide counts it on the card and says nothing.
- If your words leave something open, such as the time, the card comes as a `Draft`. Pick what is missing, then press `Register`.
- To change it, say so: "Look at weekends too." The bot answers with the changed card, and the old card folds.

## Tell me when a PR's CI ends

**The situation.** You pushed a fix and do not want to keep reloading the checks.

**Type this:**

```text
Tell me when the CI on #4139 ends
```

![The card waits on the checks of #4139: when reads "if #4139 CI passes · once"](/assets/docs/hide-bot/ci.webp)

**What you see.** The card's `When` is a wait, not a time: `if #4139 CI passes · once`. It has no next time. When the checks end, the automation's thread wakes and the bot tells you how they ended, failed checks included. A wait that runs once then ends.

- The bot looks the pull request up in its start folder's project. Set one under `Start folder` in the bot's settings, or say which project in your message.
- The same works for "when #4139 is merged" and "when this branch lands in the default branch".

## A reminder

**The situation.** You have to do something at a set time, and you want to be called, not just told.

**Type this:**

```text
Call me tomorrow at 9 to send the tax papers
```

![At 09:00 a ring card stands at the foot of the conversation with Done and Again in 30 minutes](/assets/docs/hide-bot/reminder.webp)

**What you see.** The card runs once, at `09:00`, and its `Notify` is `Ring every time`. At that time a ring card stands at the foot of the conversation, in the sidebar's `Needs You`, as a desktop notice and on your phone.

- Press `Done` and it stops.
- Press `Again in 30 minutes` and it rings again half an hour later.
- If the card's `Notify` is not `Ring every time`, press `Change` and pick it.

## A long research job in a thread

**The situation.** You want a comparison that takes an hour of reading. You do not want it to fill the conversation.

**Type this:**

```text
Compare how three note apps handle offline sync and write me a short report
```

![A thread open at the right with the bot's report and a table, its line under the message at the left](/assets/docs/hide-bot/thread.webp)

**What you see.** The bot opens a thread for the work. Its line hangs under the message: its state, `#12`, its replies and when it last moved. Press the line to open the thread at the right, under `Threads`. The thread starts knowing the conversation up to that message. A green dot means a reply you have not read.

- You can start a thread yourself. Hover a message and press `Open a thread`, or send with `⌘↵` (`Ctrl+Enter` on Windows and Linux) to send your words as a new thread.
- A thread can start agents in panes, or run a mission. Their work hangs under the thread's line.
- Reply in the thread's own box to go on with it.

## Talk to it by voice

**The situation.** Your hands are busy, or it is faster to say it than to type it.

**Dictate.** Press `🎤` in the box, or `⇧⌘S` (`Alt+Shift+S` on Windows and Linux). Speak. The words fill the box as you go. Press `Done` or `↵`, read the words, then send them yourself.

![Dictation in the box: the words heard so far, Cancel and Done](/assets/docs/hide-bot/dictate.webp)

**Talk mode.** Press the waveform button beside send, or press the chord twice. Each time you pause, Hide sends what you said as a message marked `🎤`. The bot's answer is read aloud with your computer's voice. Speak over it to stop the reading. Press `End talk` or `esc` to end.

![Talk mode: the words being spoken at the foot of the conversation, Listening and End talk](/assets/docs/hide-bot/talk.webp)

- The first time, Hide downloads a speech model once.
- Your voice turns into text on your own computer. Hide keeps none of it.
- Hide & Peek, the small window you open with a hotkey, also takes dictation and talk mode. It is a Labs feature: turn it on in Settings › Labs.

## Answering the bot

When a thread needs you, it asks with a question card. Press a choice, or press `Answer in my own words` and type.

![A question card in a thread with two choices, and the thread's line under its message in orange](/assets/docs/hide-bot/asks.webp)

- The question also stands in the sidebar's `Needs You`, with the bot's face, and on your phone. The bot's tile gets an orange dot.
- The thread's line under its message turns orange and shows the question.
- When the bot's agent asks before it runs a command or changes a file, the approval comes the same way.
- An automation's question stands at the foot of the conversation, like the reminder's ring card. Answering there or in its thread answers the same question.

## Where your automations are

Open a bot's room and press `Automations` at the top of the right side, beside `Overview`, `Threads` and `Files`.

![The Automations tab: Something to tell, Watching, Planned and Ended](/assets/docs/hide-bot/automations.webp)

- **Something to tell.** A run found something, or the automation asks you, or it stopped and needs you.
- **Watching.** Repeating ones that have run and have nothing new to tell.
- **Planned.** A once time, a wait, or one that has not run yet.
- **Ended.** Folded behind its count.

Press a row to open its card. `Overview` shows the next automation and how much the bot spent in the last 7 days. There is no button to make an automation: ask the bot in words.

## If it goes wrong

- **The bot asks you to pick an agent first.** No agent is set for the bot. Pick one in the box's agent menu, or turn an agent on in Settings › Agents.
- **A card says it stopped after three runs could not check.** The thread could not look, for example because a sign-in ran out. Fix that, then press `Turn on again` on the card at the foot of the conversation.
- **The bots are gone from the sidebar.** `Use bots` is off in Settings › Bots. While it is off, bot automations rest.

## Read more

- [Hide Bot](/docs/features/hide-bot/) explains the room, threads, automations and the bot's settings.
- Previous guide: [Run a mission](/docs/guides/run-a-mission/).
