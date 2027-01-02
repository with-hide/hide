# Hide Bot's threads

- Code: `web/src/deskThreads.ts`, `web/src/deskBots.ts`, `web/src/components/sidebar-bots.tsx`, `web/src/components/desk/bot-settings.tsx`, `web/src/BotWindows.tsx`, `web/src/bots.ts`, `web/src/deskThreadCall.ts`, `web/src/components/desk/thread-lines.tsx`, `web/src/components/desk/thread-child-work.tsx`, `web/src/threadChildWork.ts`, `web/src/components/desk/desk-thread-panel.tsx`, `web/src/components/desk/desk-chat.tsx`, `web/src/components/desk/desk-room.tsx`, `web/src/components/desk/glance-panel.tsx`, `hide-core/src/runtime/desk/opens.rs`, `web/src/components/desk/post-menu.tsx`, `web/src/components/desk/composer-menus.tsx`, `web/src/components/conversation/rule-line.tsx`, `web/src/components/bot-mark.tsx`, `web/src/deskRoom.ts`, `web/src/deskSides.ts`, `web/src/components/desk/bot-ask-card.tsx`, `hide-core/src/runtime/desk/ask.rs`, `hide-core/src/runtime/desk/parent.rs`, `web/src/sentPictures.ts`, `web/src/components/sidebar-desk-ask-row.tsx`, `web/src/ownAsks.ts`, `web/src/agentNotices.ts`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/runtime/desk/thread_end.rs`, `hide-core/src/desk/thread_store.rs`, `web/src/components/desk/thread-row-menu.tsx`, `web/src/components/row-time-slot.tsx`, `web/src/components/desk/thread-asks.tsx`, `web/src/escapeStops.ts`, `hide-core/src/runtime/session_thread/find.rs`, `web/src/components/desk/context-meter.tsx`, `hide-desk/src/context.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

This guide is kept as pieces under [docs/ui-behavior/hide-bot/](hide-bot/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/ui-behavior/hide-bot.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Bots, settings and notices](hide-bot/bots-and-notices.md) | `web/src/deskBots.ts`, `web/src/components/sidebar-bots.tsx`, `web/src/components/desk/bot-settings.tsx`, `web/src/components/bot-mark.tsx`, `web/src/components/sidebar-desk-ask-row.tsx`, `web/src/components/desk/thread-tray.ts`, `web/src/components/desk/thread-asks.tsx`, `web/src/ownAsks.ts`, `web/src/agentNotices.ts`, `hide-core/src/runtime/desk/ask.rs`, `web/src/BotWindows.tsx`, `web/src/bots.ts`, `web/src/components/row-time-slot.tsx` |
| [The bot room and finding](hide-bot/room.md) | `web/src/DeskScreen.tsx`, `web/src/DeskConversation.tsx`, `web/src/DeskTalk.tsx`, `web/src/talkLines.ts`, `web/src/talkSend.ts`, `web/src/sentParts.ts`, `web/src/deskFront.ts`, `web/src/deskBoxes.ts`, `web/src/keptThreads.ts`, `web/src/components/desk/thread-lines.tsx`, `web/src/deskThreads.ts`, `web/src/deskRoom.ts`, `web/src/deskSides.ts`, `web/src/components/desk/desk-room.tsx`, `web/src/components/desk/thread-lines.tsx`, `web/src/components/desk/thread-child-work.tsx`, `web/src/threadChildWork.ts`, `web/src/components/desk/glance-panel.tsx`, `web/src/deskNow.ts`, `web/src/components/desk/glance-now.tsx`, `hide-core/src/runtime/desk/bots.rs`, `web/src/components/desk/post-menu.tsx`, `hide-core/src/runtime/desk/opens.rs`, `hide-core/src/runtime/session_thread/find.rs`, `web/src/components/conversation/rule-line.tsx`, `web/src/sentPictures.ts`, `web/src/escapeStops.ts` |
| [A bot called into a room](hide-bot/called.md) | `web/src/calledAnswers.ts`, `web/src/components/desk/called-answer.tsx`, `web/src/components/desk/thread-lines.tsx`, `web/src/components/desk/desk-chat.tsx`, `web/src/DeskConversation.tsx`, `web/src/mobile/BotRoom.tsx`, `hide-core/src/runtime/desk/in_room.rs`, `hide-core/src/runtime/desk/round.rs`, `hide-core/src/desk/thread_store/in_room.rs`, `hide-core/src/runtime/desk/results.rs` |
| [What waits over a bot's main box](hide-bot/waiting.md) | `web/src/checks.ts`, `web/src/components/desk/checks-tray.tsx`, `web/src/mobile/botChecks.tsx`, `web/src/components/open-asks.tsx`, `web/src/deskLimit.ts`, `hide-core/src/runtime/desk/checks.rs`, `hide-core/src/runtime/desk/limit.rs` |
| [A bot thread and thread mentions](hide-bot/threads.md) | `web/src/deskThreadCall.ts`, `web/src/mobile/botThreads.ts`, `web/src/mobile/BotBox.tsx`, `web/src/components/desk/desk-thread-panel.tsx`, `web/src/components/desk/desk-chat.tsx`, `web/src/components/desk/bot-ask-card.tsx`, `web/src/components/desk/thread-row-menu.tsx`, `web/src/components/desk/composer-menus.tsx`, `web/src/mobile/BotThread.tsx`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/runtime/desk/thread_end.rs`, `hide-core/src/desk/thread_store.rs`, `hide-core/src/runtime/desk/parent.rs`, `hide-desk/src/context.rs`, `web/src/components/desk/context-meter.tsx`, `web/src/escapeStops.ts` |

## The name and the face

Moved to [Bots, settings and notices](hide-bot/bots-and-notices.md#the-name-and-the-face).

## The sidebar's bots and 내 차례

Moved to [Bots, settings and notices](hide-bot/bots-and-notices.md#the-sidebars-bots-and-내-차례).

### The bot settings

Moved to [Bots, settings and notices](hide-bot/bots-and-notices.md#the-bot-settings).

## The room

Moved to [The bot room and finding](hide-bot/room.md#the-room).

## Finding

Moved to [The bot room and finding](hide-bot/room.md#finding).

## A thread at the right

Moved to [A bot thread and thread mentions](hide-bot/threads.md#a-thread-at-the-right).

### The thread's list

Moved to [A bot thread and thread mentions](hide-bot/threads.md#the-threads-list).

### Pi live notices

Moved to [A bot thread and thread mentions](hide-bot/threads.md#pi-live-notices).

## Threads in the box's `@` menu

Moved to [A bot thread and thread mentions](hide-bot/threads.md#threads-in-the-boxs--menu).

## Settings

Moved to [Bots, settings and notices](hide-bot/bots-and-notices.md#settings).
