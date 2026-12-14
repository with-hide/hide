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

Rule: an agent in a hotkey conversation (or any Hide pane) reads and acts inside another desktop app only through `hide app` (`read`, `fill`, `click`, `scroll`, `type`, `press`, `submit`), never by calling `agent-desktop` directly.
The CLI sends the command to `hided`, which posts it as one host call on the desktop host's loopback gateway (`POST /app-act`, with the control token) to `desktop/src/main/ask/act/` (`ActHost`), running the app's own serial `agent-desktop` runner and returning one structured result (`ok`, `needs_physical`, or `refused` with stable codes).
By default the target is the window picked with the hotkey; `--app <name>` (including Korean/English system app aliases such as `캘린더`/`Calendar`) resolves to that app's frontmost window, and `--window <id>` names one window.
Element refs are agent-desktop's (`@<snapshot>:eN`, a new snapshot id each read), valid only for the latest read; any older ref or window mismatch is refused `stale_ref`.

Background-first ladders run in order and verify every step by re-reading the window (bounded polling up to 3 s); a step that reports success while the re-read stays unchanged counts as failed and moves down the ladder:

| Action | Background ladder | Fallback |
| --- | --- | --- |
| `fill` | Accessibility `set-value` (or `clear` for empty) → on Windows, MSAA `accValue` matching the editable control's bounds | `needs_physical` (`fill` with point and text) |
| `click` | Headless accessibility press (`click`) | `needs_physical` (`click` with point and label) |
| `scroll` | `scroll-to` (when given `@ref`) → directional container `scroll` → `scrollbar` `set-value` → on Windows, background `WM_MOUSEWHEEL`/`WM_MOUSEHWHEEL` | `needs_physical` (`scroll` with point, direction and amount) |
| `type` | Headless `type` → `set-value` append → on Windows, MSAA `accValue` | `needs_physical` (`type` with point and text) |
| `press` | Headless `press` (refuses Return/Enter with `use_submit`) | `needs_physical` (`press` with key) |
| `submit` | Single-shot `click <ref>` or `press return` (never auto-retried; logged with `conversation_id`) | `needs_physical` (`submit` with method, point/key) |

"써줘" vs "보내줘": `hide app fill` stops at the input box; `hide app press` refuses Return/Enter (`use_submit`); sending goes only through `hide app submit`, which Hide logs with the conversation id and which the agent-neutral hotkey prompt (`with_context` in `hide-core/src/runtime/desk.rs`, `hide-desk/src/instructions.md`) limits to when the operator's latest message explicitly asks to send.

Check: `desktop/src/main/ask/act/contract.test.ts`, `desktop/src/main/ask/act/actHost.test.ts`, `desktop/src/main/browserCdp.test.ts` (a host call), `hided/src/app_cli.rs`, `hided/src/browser_control.rs` (`host_call`), `hide-core/src/runtime/desk/thread_call.rs` (`hotkey_prompt_carries_agent_neutral_app_act_guidance`).
