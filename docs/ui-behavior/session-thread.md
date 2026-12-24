# The session thread and its waiting line

- Code: `web/src/sessionThread.ts`, `web/src/threadView.ts`, `web/src/components/conversation/`, `web/src/sessionInput.ts`, `web/src/sentPictures.ts`, `hide-core/src/runtime/session_thread.rs`, `hide-session/src/thread/`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

This guide is kept as pieces under [docs/ui-behavior/session-thread/](session-thread/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/ui-behavior/session-thread.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [The session thread, its trays and its lines](session-thread/thread.md) | `web/src/sessionThread.ts`, `web/src/threadView.ts`, `web/src/components/conversation/`, `web/src/components/desk/thread-panel.tsx`, `web/src/components/desk/thread-view.tsx`, `web/src/components/desk/thread-asks.tsx`, `web/src/components/desk/running-work.ts`, `web/src/sentPictures.ts`, `hide-core/src/runtime/session_thread.rs`, `hide-core/src/runtime/desk/record.rs`, `hide-session/src/thread/` |
| [Words left in the terminal's input and the waiting line](session-thread/waiting-line.md) | `web/src/sessionInput.ts`, `web/src/sessionDrafts.ts`, `web/src/deskQuote.ts`, `web/src/answeredHere.ts`, `web/src/threadChoice.ts`, `web/src/components/desk/leftover-strip.tsx`, `hide-core/src/input_queue.rs`, `hide-core/src/runtime/input_queue.rs` |

## Session thread

Moved to [The session thread, its trays and its lines](session-thread/thread.md#session-thread).

#### Words left in the terminal's input

Moved to [Words left in the terminal's input and the waiting line](session-thread/waiting-line.md#words-left-in-the-terminals-input).

#### The waiting line

Moved to [Words left in the terminal's input and the waiting line](session-thread/waiting-line.md#the-waiting-line).
