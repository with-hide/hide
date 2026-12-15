# Ask with a hotkey: the small window's page and the hotkey conversation

- Code: `web/src/ask/`, `web/src/main.tsx`, `web/src/i18n/resources/ask.ts`, `web/src/components/desk/glance-connections.tsx`, `web/src/components/desk/desk-composer.tsx`, `web/src/mobile/BotsScreen.tsx`, `web/src/ws.ts`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/desk/thread_store.rs`, `hided/src/desk_thread_call.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

The press, the pick and how the small window opens are the desktop host's ([Ask with a hotkey: the press, the pick and the small window](ask-hotkey.md)); this piece is what the page in that window does and where its conversation lives (mission-156, decisions E1 to E4; Doop page 단축키로 묻기, frames ①, ③, ⑤ and ⑨).

## The small window

Rule: the page the host loads with `?ask=1` (`mountAsk` in `web/src/ask/mount.tsx`) is the shell's page with no room of its own: its own connection to this machine's Hide (`connectShell`, which opens no thread a `window_call` names), the box and the conversation, and the host only through `window.hideAsk` (`web/src/hostAsk.ts`).
The box is Desk's composer (`DeskComposer`) with the keyboard from the first key of each press, the pick as a chip on its files' row (`target`): `<앱> · 창` for a window, `<앱> · 고른 영역` for a dragged region, or `<앱> · <종류>` / `<앱> · <종류> · <짧은 이름>` (e.g. `버튼 · 보내기`, `문단`, `글`) for a picked element, then `읽는 중`, what was read (a quoted snippet of the element's text when an element was picked, else `그림 · 글 n줄`, or `글 n줄` with no picture), or why nothing was (`손쉬운 사용 권한이 있어야 읽어요`, `읽지 못했어요`, or `다시 골라 주세요` when the element pointed at left its window's list before it was picked, and then nothing of a pick goes with the question), and a `✕` that leaves the pick out.
A new press brings a new chip and leaves the words typed before it in the box.
Under the box stand its keys as keycaps: `Enter 여기서 답`, `⌘ Enter Hide에서 열기` (`Ctrl Enter` on Windows and Linux) and `Esc 숨기기`.

| The operator | What happens |
| --- | --- |
| Presses Enter with no words | Nothing is sent and nothing moves |
| Presses ⌘Enter (Ctrl+Enter) with no words | Nothing is sent; with a conversation drawn in the window, the core takes its number (`desk_thread_call` `open`, which moves the bot's kept side to it), Hide's windows come forward on it (`window_call`, `openHide`) and the small window hides; a refusal (it left) keeps the window and says why |
| Presses Enter | The words go to the default bot's hotkey conversation, with the pick unless its `✕` was pressed; the overlay ends (`endPicking`), the window stays and the conversation from the first message this window sent reads above the box, the answer being written included (`DeskChat`) |
| Presses ⌘Enter (Ctrl+Enter) | The same send with `open`: once it is taken, every window of this machine that opens bot rooms comes forward on the conversation (`window_call` `desk_thread`), and the small window hides |
| Presses Esc | The window hides (`close`); the words stay for the next press and the conversation stays where it is |
| Presses Enter while the pick is read | The send waits (`다 읽으면 보내요`) and goes once that read ends, read or failed; any new read (a new press, another target, the same window picked again), the chip's `✕` or the window hiding drops it |
| Sends again in the same press | The pick went with the first message, so the chip is gone and the words continue the conversation with nothing attached |

Nothing leaves the window before a send: the host's reads stay in the page until Enter or ⌘Enter.
The window asks the host for the height its page needs, the conversation taken whole (`askHeight`), so it grows with an answer up to `ASK_WINDOW.maxHeight` and scrolls past it.
A send is fixed when it is pressed (its words, its pick, whether Hide opens), keyed by its words and its pick so a send asked again after a lost answer makes nothing twice, Enter or ⌘Enter (`resendKey`); its answer clears the box only while the box still holds those words, and an answer that comes after the window hid, a new press or another read touches nothing of what is in front.
A refusal says why under the box in the room box's words (`deskSendRefusal`) and keeps the words.
The conversation drawn there starts at the first message this window sent into it, by the item the send's answer names, and starts again when a new conversation took the place of the one shown.
While its page holds that message in a visible small window, the window reports it as the thread it shows (`window_thread`), so an answer read there is read, as one read in a room is ([status-model.md](../status-model.md#hide-owns-the-read-axis-at-pane-level)).
The window is round 1's plain form, built from Desk's parts: the bot's question is answered there as in its thread, and anything else a press would open (a session, a mission, a chip) brings Hide's window forward on the conversation and hides the small one; a session's start line is left to Hide's window.

Why: the operator asks about what is on screen without leaving the app they are in, and decides with one key whether the answer is read there or in Hide.

Check: `web/src/ask/AskApp.test.tsx` (empty Enter, Enter, ⌘Enter and Ctrl+Enter, Esc, `✕`, a send while reading), `web/src/ask/ask.test.ts`, `web/src/ws.test.ts` (`window_call` naming a thread).

## One hotkey conversation per bot

Rule: a send with `source: "hotkey"` and no thread (`DeskThreadSend::source`) joins its bot's one hotkey conversation, the thread whose index line says `source: hotkey` (`ThreadLine::source`, `Threads::by_source`), and the first such send makes it; a send naming a thread and a source is refused `invalid_request`.
Its words are the message the conversation draws; the pick's picture is the message's file, kept with the conversation as every post's files are; the bundle's lines (`askBundleText`) are `context`, which reaches the agent after the words, inside `<asked-over>`, and is never drawn (`with_context` in `hide-core/src/runtime/desk.rs`, at most `DESK_CONTEXT_BYTES`, refused `message_size` past it).
The conversation runs on the bot's settings as any of its threads (agent, model, effort, profile), and replies, compaction and the seat line work as they do in every bot thread.
A send keyed with `intent` and sent again answers the message the first made and adds nothing.
The thread cap never sweeps a source conversation, which is one per bot and place (`Threads::sweep`).

Why: the operator's questions from other apps read as one continuous talk with the bot, not one new thread per press.

Check: `hotkey_messages_join_one_source_conversation_off_the_center_list` and `a_hotkey_message_names_no_thread_and_its_retry_converges` (`hide-core/src/runtime/desk/thread_call.rs`), `past_the_thread_cap_a_source_conversation_stays` (`hide-core/src/runtime/desk/threads.rs`), `an_open_send_that_was_taken_calls_the_windows_to_its_thread` (`hided/src/desk_thread_call.rs`).

## Where it shows

Rule: the room's center list keeps only the threads a person started in Hide: a source conversation is in none of `desk_threads.rows`, `live_rows` or a `list` page, in none of the room's project parts and not in the room's find; it rides in `desk_threads.sources`, which every reader of a thread by its number also searches (`threadRow` in `web/src/deskThreads.ts`), and it counts in its bot's dot, 내 차례 and 작업 중 as any thread does.
In the bot's 개요 the part that listed its outside connections is `다른 곳에서 온 대화 n`, one row per place talk comes from ([external-connections.md](external-connections.md#a-bots-다른-곳에서-온-대화-part)): the hotkey's first, `단축키` with the keyboard in the icon's column, its last move at the right and the conversation's title under it with `· 새 답` while an answer waits to be read, a press opening the conversation at the room's right.
In the sidebar it is one row of the 태스크 list as any thread is, standing in 읽을 것 once a finished answer waits, until it is read.
Opening the bot opens the conversation used last (E4): a hotkey send moves the bot's kept side (`desk.lane.bot_sides`) to its conversation, as a window naming its room does ([room.md](hide-bot/room.md#the-room)).
On the phone a bot's room has a part over its list, `다른 곳에서 온 대화 n` with 개요's own row at the phone's size (`SourceRow` `size="phone"`), which opens the conversation; the computer sends the row with its `source` and keeps it before the list's rows in the frame's budget, and the bot carries the conversation's number (`PhoneBot::sources`), so a row the budget still left out stands by its place and opens by its number; a phone before it lists the conversation as any thread.

Why: a hotkey used many times a day would bury the threads the operator started in the room; the conversation still has one place to be found on every screen.

Check: `web/src/components/desk/glance-connections.test.tsx`, `web/src/mobile/botsTab.test.tsx` (`keeps a bot's hotkey conversation off its room's list…`), and the core tests above.

## Acting inside another app (`hide app`)

Rule: an agent in a hotkey conversation (or any Hide pane) reads and acts inside another desktop app only through `hide app` (`read`, `fill`, `click`, `scroll`, `type`, `press`), never by calling `agent-desktop` directly.
The CLI sends the command to `hided`, which posts it as one host call on the desktop host's loopback gateway (`POST /app-act`, with the control token) to `desktop/src/main/ask/act/` (`ActHost`), running the app's own serial `agent-desktop` runner and returning one structured result (`ok`, `needs_physical`, or `refused` with stable codes).

The target, refused rather than guessed, since a wrong window is where a send would land:

- By default, the window the conversation was last asked over with the hotkey: the small window sends it with the message (`picked`, from the bundle), the core keeps it per conversation (`Runtime::desk_caller_picked`, the newest 32 conversations, never stored), and `hided` puts it in each act's frame.
  The window goes with the hotkey message itself while it waits in its thread's line (`DeskQueuedMessage::hotkey`), and becomes the conversation's when that message's own turn starts, so a turn under way keeps its own window; a hotkey message sent without a window leaves the conversation with none (`no_target`), never an earlier message's.
  A pick ended with Esc, a message sent without the chip and another conversation's pick change nothing; a pane outside a hotkey conversation has no default (`no_target`).
  When that window is closed, or its number now belongs to another app, the act is refused `window_not_found`; another window of the same app is never taken instead.
- `--app <name>` takes the app whose name is exactly that (case and outer spaces ignored), and its front window; no match is refused `app_not_found` with the open apps' names, and two apps of that name, or several windows of it while macOS's window order could not be read, are refused `ambiguous_target` with the windows' ids for `--window <id>`.
- `--window <id>` names one window.

Element refs are agent-desktop's (`@<snapshot>:eN`, a new snapshot id each read), valid only for the latest read of the same conversation; an older ref, another conversation's or a window mismatch is refused `stale_ref`.

Background-first ladders run in order through one step runner: each step gets the act's time left, then the window is read again whatever the step answered (bounded polling up to 3 s) and judged by the act's own test; a step that reports success while the read stays unchanged counts as failed and moves down the ladder:

| Action | Judged by | Background ladder | Fallback |
| --- | --- | --- | --- |
| `fill` | the field, still there, holds exactly the text (a one-line field that dropped the text's line breaks counts, and the answer says it keeps one line) | Accessibility `set-value` (or `clear` for empty) → on Windows, MSAA `accValue` at the field's place in the latest read | `needs_physical` (`fill` with point and text) |
| `click` | the element (gone, its state or value), the container it sits in, the focus, the window's title or address, a sheet or popup (a top-level part added or taken, not a label changing); a box that has the focus after it is done with nothing changed | Headless accessibility press (`click`); a control whose name or description speaks of sending (send, submit, post, reply, 보내, 전송, 게시, 제출, 답장) is refused `send_by_user`, an unclear one included | `needs_physical` (`click` with point and label) |
| `scroll` | with `@ref`, the element in view inside its list; with a direction, the list itself moved | `scroll-to` (with `@ref`) → that list's `scroll` → that list's scroll bar `set-value` → on Windows, background `WM_MOUSEWHEEL`/`WM_MOUSEHWHEEL`; with `@ref`, each rung repeats while the list moves, up to 6 times | `needs_physical` (`scroll` with point, direction and amount) |
| `type` | the field changed and holds the text | Headless `type` → `set-value` of the field's text now plus the text, only when the field is untouched → on Windows, MSAA `accValue`; one line only (`use_fill`) | `needs_physical` (`type` with point and text) |
| `press` | as `click`, on the element that has the focus | Headless `press` to the window's focus, read just before: the key's receiver is the focused element whatever a ref names (a ref that is not it is refused `not_focused`); Return/Enter, whatever the modifiers and spaces, and Space on a focused send control are refused `send_by_user` | `needs_physical` (`press` with key) |

A change elsewhere in the window (a browser's tab strip, a new chat message, a typing line) is never taken for an act's effect.
An element acted on is the same element in a later read only as the one node of its role, name and description that covers the same place (a click checks the words of that node, read right before it, for sending) (half the smaller one at least); every write after the first, every Return into a box and every `needs_physical` point and ref go only to it, and an element that left, moved away, or whose place another element took, is refused `element_not_found`; a scroll by ref fixes the list the element sits in before its first step and stops (`element_not_found`) once that list left the window (a list a scroll moved is found again by its role, name and description alone, since a list in a scrolling page moves with each scroll; place only tells twins apart), never moving another list or pointing at the window's middle; an element in no list is scrolled by scroll-to-visible alone, and refused unmoved when that fails; only a directional scroll in a window with no list scrolls it whole.
A write over the whole field (`type`'s fallbacks) goes only while the field still holds what that write was built on; a field the operator changed meanwhile ends `unconfirmed`.
The message box for `type` without a ref is found in the whole read tree (the focused writable box, else the lowest one shown), not only among the elements an agent is shown, which stop at their cap.
A directional scroll in a browser moves the list in the page (a web area on macOS, a document on Windows) before any other scrolling part.

Time and size: one act has 14 s from when the desktop host takes it, its wait behind earlier acts included; each child gets only what is left of that when its turn comes in the reader's line (behind a pick's reads too), and one whose time ran out there never starts; an act that did nothing in time is `timed_out`, and one whose step ran but whose read after did not fit is refused `unconfirmed` (it may have taken effect: read before acting again).
An act whose answer `hided` did not get in its 18 s, or whose command line lost its connection, is told the same: `unconfirmed`, read first, never run again blind.
Each step's child gets the act's time left (`--timeout-ms` on the verbs that take it; agent-desktop's `press` takes none and is bounded by its child's deadline alone), and the Windows helpers reach PowerShell as `-EncodedCommand`, so no command line quoting touches their script.
Text for `fill` and `type` is at most 16,000 UTF-8 bytes and holds no control character but line breaks and tabs; a read is cut to 256 KiB of JSON, lines that did not show first, then the oldest, and says so (`dropped.bytes`, and a `read cut:` line in the text answer with the lists read only in part).

"써줘" vs "보내줘": writing stops at the input box (`hide app fill`), and this round sending is the operator's own (the operator's decision of 2026-12-15; sending by the agent is the third round's): there is no send command, and a click on a control whose name or description speaks of sending, Return or Enter whatever the modifiers, and Space while a send control has the focus are refused `send_by_user`; the agent-neutral hotkey prompt (`with_context` in `hide-core/src/runtime/desk.rs`, `hide-desk/src/instructions.md`) tells the agent to say the text is in the box and ask the operator to press send.
What could send is judged by the window as it is, not by a label or a record: right before a click or a key, the window is read again, and while any writable box in it holds text, whoever wrote it (in a window that shows a page, a browser's or a web app's, only the page's boxes count: the browser's own address bar holds an address, not a message), or that cannot be told (the read stopped short or cut a part at its depth limit, or a box's value cannot be read), nothing is pressed there (`draft_pending`), so an unlabelled send button, Space or an app's shortcut cannot send it; a read that fails stops the act before it runs. This also refuses pressing a form's own submit button after filling it: this round, submitting is the operator's too. A box's words are read as a bundle reads a node's (`ownText` in `desktop/src/main/ask/roles.ts`, one reading for both): its value when that holds words, else its text runs joined as written, spaces and all (a value of spaces or a line break alone says nothing until the runs are read); a box with no words and no value of its own counts as unread, except a page's box with nothing at all inside it, which is empty (a page hands each box's words as its value or its text runs: an empty HTML input reads with neither). A page shows a box's value written from outside only once that box has the page's focus (Chromium stays one write behind for seconds), so a write into a page's box that the read does not show yet is read again after Hide focuses that box: the write is judged by what the box holds, and a draft it left stops the next press. What Hide cannot know: a draft that is only an attachment (no words in the box) behind a send button with no name or description; a click there is not refused. The third round's send model owns that. A key whose receiver cannot be read (no focus read) is refused before it runs (`not_focused`).
A hotkey message its agent never took (a refused sign-in) goes back in line with its window.

Check: `desktop/src/main/ask/act/contract.test.ts`, `desktop/src/main/ask/act/actHost.test.ts`, `desktop/src/main/browserCdp.test.ts` (a host call), `hided/src/app_cli.rs`, `hided/src/browser_control.rs` (`host_call`), `hide-core/src/runtime/desk/thread_call.rs` (`hotkey_prompt_carries_agent_neutral_app_act_guidance`, `a_hotkey_message_s_window_is_its_conversation_s_from_its_own_turn`), `web/src/ask/ask.test.ts` (the message carries its window).
