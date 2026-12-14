# Ask with a hotkey: the small window's page and the hotkey conversation

- Code: `web/src/ask/`, `desktop/src/main/ask/physical/`, `desktop/src/main/ask/mini/`, `desktop/src/preload/mini.ts`, `web/src/main.tsx`, `web/src/i18n/resources/ask.ts`, `web/src/components/desk/glance-connections.tsx`, `web/src/components/desk/desk-composer.tsx`, `web/src/mobile/BotsScreen.tsx`, `web/src/ws.ts`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/desk/thread_store.rs`, `hided/src/desk_thread_call.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

The press, the pick and how the small window opens are the desktop host's ([Ask with a hotkey: the press, the pick and the small window](ask-hotkey.md)); this piece is what the page in that window does and where its conversation lives (mission-156, decisions E1 to E4; Doop page 단축키로 묻기, frames ①, ③, ⑤ and ⑨).

## The small window

Rule: the page the host loads with `?ask=1` (`mountAsk` in `web/src/ask/mount.tsx`) is the shell's page with no room of its own: its own connection to this machine's Hide (`connectShell`, which opens no thread a `window_call` names), the box and the conversation, and the host only through `window.hideAsk` (`web/src/hostAsk.ts`).
The box is Desk's composer in its one-line form (`DeskComposer` `inline`, Doop page 단축키로 묻기 리디자인 ②): one line of words with send at its end, lime once there is something to send, the keyboard from the first key of each press, and the pick as a one-line chip over the words (`target`): the pick's mark, `<앱> · 창` for a window, `<앱> · 고른 영역` for a dragged region, or `<앱> · <종류>` / `<앱> · <종류> · <짧은 이름>` (e.g. `버튼 · 보내기`, `문단`, `글`) for a picked element, then `읽는 중` with a spinner, what was read (a quoted snippet of the element's text when an element was picked, else `그림 · 글 n줄`, or `글 n줄` with no picture), or with a warning mark `읽지 못했어요`, or `다시 골라 주세요` when the element pointed at left its window's list before it was picked (and then nothing of a pick goes with the question), and a `✕` that leaves the pick out.
When nothing could be read for want of Accessibility, `손쉬운 사용 권한이 있어야 읽어요` stands in the warning colour under the words inside the box, where `다 읽으면 보내요` and a refusal stand too.
A new press brings a new chip and leaves the words typed before it in the box.
Under the box stand its keys as keycaps for the first five presses only (`keyHintsFor`, counted in the page's own storage): `Enter 여기서 답`, `⌘ Enter Hide에서 열기` (`Ctrl Enter` on Windows and Linux) and `Esc 숨기기`.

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

Check: `web/src/ask/AskApp.test.tsx` (empty Enter, Enter, ⌘Enter and Ctrl+Enter, Esc, `✕`, a send while reading), `web/src/ask/ask.test.ts` (the chip's words, the keys shown five times), `web/src/ws.test.ts` (`window_call` naming a thread), and the gallery's `scene=desk&state=ask-window`.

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
In the bot's 개요 the part that listed its outside connections is `다른 곳에서 온 대화 n`, one row per place talk comes from ([external-connections.md](external-connections.md#a-bots-다른-곳에서-온-대화-part)): the hotkey's first, `단축키` with the keyboard in a small tile in the icon's column, its last move at the right followed by one dot while an answer waits to be read, and the conversation's title under it, a press opening the conversation at the room's right (Doop ④).
In the sidebar it is one row of the 태스크 list as any thread is, standing in 읽을 것 once a finished answer waits, until it is read.
Opening the bot opens the conversation used last (E4): a hotkey send moves the bot's kept side (`desk.lane.bot_sides`) to its conversation, as a window naming its room does ([room.md](hide-bot/room.md#the-room)).
On the phone a bot's room has a part over its list, held there while the list scrolls (Doop ⑥), `다른 곳에서 온 대화 n` with 개요's own row at the phone's size (`SourceRow` `size="phone"`), which opens the conversation; the computer sends the row with its `source` and keeps it before the list's rows in the frame's budget, and the bot carries the conversation's number (`PhoneBot::sources`), so a row the budget still left out stands by its place and opens by its number; a phone before it lists the conversation as any thread.

Why: a hotkey used many times a day would bury the threads the operator started in the room; the conversation still has one place to be found on every screen.

Check: `web/src/components/desk/glance-connections.test.tsx`, `web/src/mobile/botsTab.test.tsx` (`keeps a bot's hotkey conversation off its room's list…`), and the core tests above.

## Acting inside another app (`hide app`)

Rule: an agent in a hotkey conversation (or any Hide pane) reads and acts inside another desktop app only through `hide app` (`read`, `fill`, `click`, `scroll`, `type`, `press`, `submit`), never by calling `agent-desktop` directly.
The CLI sends the command to `hided`, which posts it as one host call on the desktop host's loopback gateway (`POST /app-act`, with the control token) to `desktop/src/main/ask/act/` (`ActHost`), running the app's own serial `agent-desktop` runner and returning one structured result (`ok`, `needs_physical`, or `refused` with stable codes).

The target, refused rather than guessed, since a wrong window is where a send would land:

- By default, the window the conversation was last asked over with the hotkey: the small window sends it with the message (`picked`, from the bundle), the core keeps it per conversation (`Runtime::desk_caller_picked`, the newest 32 conversations, never stored), and `hided` puts it in each act's frame.
  A pick ended with Esc, a message sent without the chip and another conversation's pick change nothing; a pane outside a hotkey conversation has no default (`no_target`).
  When that window is closed, or its number now belongs to another app, the act is refused `window_not_found`; another window of the same app is never taken instead.
- `--app <name>` takes the app whose name is exactly that (case and outer spaces ignored), and its front window; no match is refused `app_not_found` with the open apps' names, and two apps of that name, or several windows of it while macOS's window order could not be read, are refused `ambiguous_target` with the windows' ids for `--window <id>`.
- `--window <id>` names one window.

Element refs are agent-desktop's (`@<snapshot>:eN`, a new snapshot id each read), valid only for the latest read of the same conversation; an older ref, another conversation's or a window mismatch is refused `stale_ref`.

Background-first ladders run in order through one step runner: each step gets the act's time left, then the window is read again whatever the step answered (bounded polling up to 3 s) and judged by the act's own test; a step that reports success while the read stays unchanged counts as failed and moves down the ladder:

| Action | Judged by | Background ladder | Fallback |
| --- | --- | --- | --- |
| `fill` | the field, still there, holds exactly the text (a one-line field that dropped the text's line breaks counts, and the answer says it keeps one line) | Accessibility `set-value` (or `clear` for empty) → on Windows, MSAA `accValue` at the field's place in the latest read | `needs_physical` (`fill` with point and text) |
| `click` | the element (gone, its state or value), the container it sits in, the focus, the window's title or address, a sheet or popup | Headless accessibility press (`click`); the send control is refused `use_submit` | `needs_physical` (`click` with point and label) |
| `scroll` | with `@ref`, the element in view inside its list; with a direction, the list itself moved | `scroll-to` (with `@ref`) → that list's `scroll` → that list's scroll bar `set-value` → on Windows, background `WM_MOUSEWHEEL`/`WM_MOUSEHWHEEL`; with `@ref`, each rung repeats while the list moves, up to 6 times | `needs_physical` (`scroll` with point, direction and amount) |
| `type` | the field changed and holds the text | Headless `type` → `set-value` of the field's text now plus the text, only when the field is untouched → on Windows, MSAA `accValue`; one line only (`use_fill`) | `needs_physical` (`type` with point and text) |
| `press` | as `click`, on the ref or the focused element | Headless `press` (refuses Return/Enter, whatever the modifiers and spaces, with `use_submit`) | `needs_physical` (`press` with key) |
| `submit` | what a sent message leaves: the text left the box it was written in (or the box closed); with no box holding text, the window's title or address, a sheet, or the send control and its container; never a focus change | One `click <send button ref>`, or `press return` into the message box while it has the focus (no ref, or the box's ref; a box without the focus is refused `use_send_button`); never repeated; logged with `conversation_id` | refused by the system: `needs_physical`; ran with no send read: refused `unconfirmed` |

A change elsewhere in the window (a browser's tab strip, a new chat message, a typing line) is never taken for an act's effect.
Every `needs_physical` point and ref come from the latest read; an element no longer there is refused `element_not_found`.
The message box for `type` and `submit` without a ref is found in the whole read tree (the focused writable box, else the lowest one shown), not only among the elements an agent is shown, which stop at their cap.
A directional scroll in a browser moves the list in the page (a web area on macOS, a document on Windows) before any other scrolling part.

Time and size: one act has 14 s from when the desktop host takes it, its wait behind earlier acts included; one that waited past it does nothing (`timed_out`), and one whose step ran but whose read after did not fit is refused `unconfirmed` (it may have taken effect: read before acting again).
A send whose answer `hided` did not get in its 18 s is refused `unconfirmed` the same way.
Each step's child gets the act's time left (`--timeout-ms` on the verbs that take it; agent-desktop's `press` takes none and is bounded by its child's deadline alone), and the Windows helpers reach PowerShell as `-EncodedCommand`, so no command line quoting touches their script.
Text for `fill` and `type` is at most 16,000 UTF-8 bytes and holds no control character but line breaks and tabs; a read is cut to 256 KiB of JSON, lines that did not show first, then the oldest, and says so (`dropped.bytes`, and a `read cut:` line in the text answer with the lists read only in part).

"써줘" vs "보내줘": `hide app fill` stops at the input box; `hide app press` refuses Return/Enter and `hide app click` the send control (`use_submit`); sending goes only through `hide app submit`, which Hide logs with the conversation id and which the agent-neutral hotkey prompt (`with_context` in `hide-core/src/runtime/desk.rs`, `hide-desk/src/instructions.md`) limits to when the operator's latest message explicitly asks to send.

Check: `desktop/src/main/ask/act/contract.test.ts`, `desktop/src/main/ask/act/actHost.test.ts`, `desktop/src/main/browserCdp.test.ts` (a host call), `hided/src/app_cli.rs`, `hided/src/browser_control.rs` (`host_call`), `hide-core/src/runtime/desk/thread_call.rs` (`hotkey_prompt_carries_agent_neutral_app_act_guidance`, `a_hotkey_message_s_picked_window_is_its_conversation_s_until_the_next`), `web/src/ask/ask.test.ts` (the message carries its window).

## Using the screen when a step needs a real mouse

Rule: when a `hide app` step comes back `needs_physical`, Hide asks the operator before anything moves (mission-156 takeover, T1-T2; Doop ③).
The desktop host (`desktop/src/main/ask/physical/takeover.ts`, `Takeover`, wrapping `ActHost` in the `POST /app-act` host call) opens a screen request with an id and one line of what the step will do in the operator's language (`screenLine`), shows the mini, and answers with `takeover: {id, line}`; for a caller in a Hide Bot thread `hided` raises the same request as that thread's own question (`desk_thread_screen_ask`, a `DeskItem::Ask` carrying `screen`: `화면 잠깐 써도 될까요? <한 줄>`, choices `허락` and `직접 할게요`), so it stands in 내 차례 and on the phone as any question of the thread does, and tells the host where it was asked (`POST /app-screen`, `asked`: `thread`, also when the card is saved but not yet indexed; `mini` for a pane's agent or a caller with no Hide Bot seat now; or `failed` when the thread could not be asked for another reason). A request asked nowhere, or one the host has not heard about in 60 s (`hided` taken as gone), ends `failed` with nothing moved: no screen decides in the thread's place, and when `hided` hears the host no longer holds a request, or could not ask its thread, it takes that request's question down by its id.
A step whose text holds a line break (`\n`, `\r`, U+2028 or U+2029, the act contract's `hasLineBreak`) is refused before anything is asked (`invalid_request`), since the real keyboard would type it as Return and could send; a send (`submit`), and typing into a field the read does not hold (no `valueMark`), are never asked for at all: they stay `needs_physical`, and the agent is told to ask the operator to do them themselves (Conductor decision, letter-64402): the real keyboard's Return or a click on send goes out whatever the draft or the conversation became while the operator was asked, and what it did cannot be read back, so it could send twice or to the wrong conversation; this widens once a send can be confirmed by reading again. With four questions already waiting a new step is refused `busy` rather than one dropped.

The request lives in the host alone, and its answer has one authority: a thread's request is answered on its card, which the mini, Needs You and the phone all press, and the core hands the answer back once it is on disk (`Core::on_screen_answer`, then `POST /app-screen` with `answer`); a request only the mini asks is answered in the mini.
Only `허락` pressed on the card runs the step (from the card, Needs You, the phone or the mini); `직접 할게요`, words typed in the box, an outside connection's reply, the agent asking something else first and the conversation being deleted drop it. One thread in `hided` (`hided/src/screen_notes.rs`) carries every note to the host in order, off the core's owner thread and the `hide app` call, and tries a note again every second until the host answers it or the host holding the request no longer runs; it keeps one note per request, the newest (an answer takes the place of where it was asked), so what waits is bounded by the requests running hosts hold and nothing a host still holds is dropped; an answer the host already took changes nothing.
When a step's turn comes in the act host's queue, its own `화면 쓰는 중 · 멈추기` must stand (the page says it drew that request's `using` view) within 2 s, else the step fails `mini_unavailable` with nothing moved; a request allowed on the phone while another step runs waits for its own turn and its own mini.
`hided` marks each question with the desktop host instance that holds its request (its process id and start); when a host registers or releases, the same notes thread reads which host instances run and takes down the questions asked before that read whose host instance no longer runs (`desk_withdraw_screen_asks`), so none stays answerable with nothing to run, a host that registered meanwhile keeps its own, and a new host on a reused process id keeps none of an old one's; an answer that still comes for a request the host no longer holds reaches the conversation as `expired`.
A thread's agent is told to end its turn and wait for the answer, which comes as its next message; any other agent is told the answer comes in the mini and to read again; neither is ever told to retry.
Every `hide app` result of the conversation says where its step stands (`screen step: asking`, `running`), and once how it ended (`done`, `unconfirmed`, `stopped`, `failed`, `declined`, `expired`), with what was done in counts, never the typed words; it keeps the last outcome of at most 32 conversations, the oldest dropped with a log line. `done` is said only for typing whose whole text was read back in the field; a click, scroll or key and typing not read back whole are `unconfirmed`, for the agent to read, and a step 멈추기 cut off in the middle of a click says it may have gone.

| State | The mini shows | What moves |
| --- | --- | --- |
| Asking | `화면 잠깐 써도 될까요?`, the line, `허락` and `직접 할게요` (pressable once `hided` said where it was asked and, for a thread, once its card is read), and the expand arrow | Nothing, until an answer; it stays until one comes |
| Declined anywhere | Nothing | Nothing |
| Allowed anywhere | `화면 쓰는 중`, the conversation's title, `멈추기` | The step, through the act host's one queue (`ActHost.exclusive`), so one screen user at a time for the whole app and no background step beside it; a second allowed step waits and its conversation reads `running` |
| Done, stopped or failed | What Hide did (`‘검색’ 눌렀어요`, `글자 n개 입력했어요`, `입력한 글을 다시 확인하지 못했어요`, `멈췄어요`, `하지 못했어요`) and the title, dimmed from 2.5 s, gone at 3 s | The window that was in front comes back and the pointer goes back where it was |

The mini is one line where the system's notices appear, near the top right on macOS and just above the taskbar at the bottom right on Windows, 12 DIPs in (`miniBounds`), on the display the pointer was on when its request first showed, moving to the other edge when the step's target lies under it; it never takes the keyboard (a non-activating panel on macOS, a window that cannot be focused on Windows), shows one request at a time (the step running first, then the oldest question), and is kept out of a pick's pictures.
Its page is the shell's own with `?mini=1` (`web/src/ask/MiniApp.tsx`), on a connection of its own: for a thread's request it reads that thread's card by `screen` and presses the card's own choice (`send` with `ask` and `way: "choice"`), and a refused send gives the buttons back; the host hears from the page only `shown` (the request is drawn), `settle` (for a request only the mini asks), `stop` and `expand`; a mini window that closed or crashed stops a running step (`window.hideMini`, `desktop/src/preload/mini.ts`).
It is the notice table's `screen_mini` surface ([row-presentation.md](../status-model/row-presentation.md#the-notice-table)).

The step itself (`runScreenStep`, `desktop/src/main/ask/physical/step.ts`) runs `agent-desktop --headed` (`focus-window`, `mouse-click`, `mouse-wheel`, `type`, `press`, `mouse-move`) from a child of its own (`headed.ts`): it records the window in front and the pointer, brings the target forward, checks its window title, whole, is still the one asked over (`target_changed`), reads the window again and finds the step's element by its label at or near the asked point (within `TARGET_DRIFT`), failing `target_moved` when it is gone and `target_ambiguous` when two stand there, then clicks or scrolls at its center (a scroll with no list found, marked `whole`, at the window's center where it stands now; a list that is gone fails `target_moved`), presses a key only when the element asked for holds the keyboard, and for `fill` and `type` clicks the field near the point, checks the keyboard is in it and that it still holds what it held when the step was asked (the request carries a mark of that value, `valueMark`; a draft changed meanwhile, or another conversation's field, takes nothing), selects all for `fill` (and erases for an empty one), types in parts of 24 characters, checking before each part that the field holds exactly what was there and what was typed so far, and reads the field's value back; agent-desktop leaves an empty field's value out, so a field with none reads as empty until something was typed, and one that still reads none after its first part cannot be read back, and the step stops there (`value_unreadable`).
Text with a line break is never typed with the real keyboard (`line_break`); failures carry a code, never free text.
Before each part it reads the windows again: if the operator's own mouse or keys brought another window forward, it brings the target back, clicks the field again and goes on (operator decision B), failing only after four tries.
`멈추기` ends the command in flight at once and nothing after it runs; every way out puts the front window and the pointer back, which a later `멈추기` no longer cuts, and says it restored them only when both read back as they were; a quit opens no new request, runs none waiting, stops a running one and is logged.
On Windows the step runs in the app's own console session, as every agent-desktop call does.

Why: some controls have no accessibility press (KakaoTalk's search button on macOS, Slack's emoji button), and using the operator's screen without asking would take their mouse from under them.

Check: `desktop/src/main/ask/physical/step.test.ts`, `takeover.test.ts`, `headed.test.ts`, `desktop/src/main/ask/mini/placement.test.ts`, `desktop/src/main/ask/act/actHost.test.ts` (`runs a screen step alone in its queue`), `web/src/ask/MiniApp.test.tsx`, `hided/src/app_cli.rs` (`a_screen_request_is_asked_on_the_thread_and_the_agent_waits`), `hide-core/src/runtime/desk/ask.rs` (`a_screen_question_waits_as_the_threads_question_with_its_request`, `a_screen_question_tells_the_host_how_it_settled`, `a_screen_question_goes_when_its_host_went`), and the gallery's `scene=screen-mini`.
