# Ask with a hotkey: the small window's page and the hotkey conversation

- Code: `web/src/ask/`, `web/src/appearance.ts`, `desktop/src/main/ask/notes/`, `desktop/src/main/ask/physical/`, `desktop/src/main/ask/mini/`, `desktop/src/preload/mini.ts`, `web/src/main.tsx`, `web/src/i18n/resources/ask.ts`, `web/src/components/desk/glance-connections.tsx`, `web/src/components/desk/desk-composer.tsx`, `web/src/mobile/BotThreadList.tsx`, `web/src/ws.ts`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/desk/thread_store.rs`, `hided/src/desk_thread_call.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

The press, the pick and how the small window opens are the desktop host's ([Ask with a hotkey: the press, the pick and the small window](ask-hotkey.md)); this piece is what the page in that window does and where its conversation lives (mission-156, decisions E1 to E4; Doop page 단축키로 묻기, frames ①, ③, ⑤ and ⑨).

This guide is kept as pieces under [docs/ui-behavior/ask-window/](ask-window/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/ui-behavior/ask-window.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Ask with a hotkey: the small window's page and its conversation](ask-window/page.md) | `web/src/ask/`, `web/src/appearance.ts`, `web/src/main.tsx`, `web/src/i18n/resources/ask.ts`, `web/src/components/desk/glance-connections.tsx`, `web/src/components/desk/desk-composer.tsx`, `web/src/mobile/BotsScreen.tsx`, `web/src/ws.ts`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/desk/thread_store.rs`, `hided/src/desk_thread_call.rs` |
| [Ask with a hotkey: acting inside another app](ask-window/app-act.md) | `desktop/src/main/ask/act/`, `desktop/src/main/ask/notes/`, `hided/src/app_cli.rs` |
| [Ask with a hotkey: the real mouse, asked for](ask-window/screen-step.md) | `desktop/src/main/ask/physical/`, `desktop/src/main/ask/mini/`, `desktop/src/preload/mini.ts`, `web/src/ask/MiniApp.tsx`, `hided/src/screen_notes.rs` |

## The small window

Moved to [Ask with a hotkey: the small window's page and its conversation](ask-window/page.md#the-small-window).

## One hotkey conversation per bot

Moved to [Ask with a hotkey: the small window's page and its conversation](ask-window/page.md#one-hotkey-conversation-per-bot).

## Where it shows

Moved to [Ask with a hotkey: the small window's page and its conversation](ask-window/page.md#where-it-shows).

## Acting inside another app (`hide app`)

Moved to [Ask with a hotkey: acting inside another app](ask-window/app-act.md#acting-inside-another-app-hide-app).

## What Hide learns about each app

Moved to [Ask with a hotkey: acting inside another app](ask-window/app-act.md#what-hide-learns-about-each-app).

## Using the screen when a step needs a real mouse

Moved to [Ask with a hotkey: the real mouse, asked for](ask-window/screen-step.md#using-the-screen-when-a-step-needs-a-real-mouse).
