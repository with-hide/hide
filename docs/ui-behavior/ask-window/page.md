# Ask with a hotkey: the small window's page and its conversation

- Code: `web/src/ask/`, `web/src/appearance.ts`, `web/src/main.tsx`, `web/src/i18n/resources/ask.ts`, `web/src/components/desk/glance-connections.tsx`, `web/src/components/desk/desk-composer.tsx`, `web/src/mobile/BotsScreen.tsx`, `web/src/ws.ts`, `hide-core/src/runtime/desk/thread_call.rs`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/desk/thread_store.rs`, `hided/src/desk_thread_call.rs`
- Index: [ask-window.md](../ask-window.md)

## The small window

Rule: the page the host loads with `?ask=1` (`mountAsk` in `web/src/ask/mount.tsx`) is the shell's page with no room of its own: its own connection to this machine's Hide (`connectShell`, which opens no thread a `window_call` names), the box and the conversation, and the host only through `window.hideAsk` (`web/src/hostAsk.ts`).
It draws one card in a see-through window (`WindowCard`, which the screen mini draws too, and `seeThrough`): Windows 11's smaller corners (`--radius-md`) and the darker `--input` edge on Windows, `--radius-lg` and `--border` on macOS, and one shadow in both themes.
The card follows the appearance Hide keeps (theme, color theme, accent, interface size) as the main window does, while it changes too (`useAppearance`, which the screen mini's page reads as well), and shows once Hide told it, so no other theme flashes first.
The box is the bot room's own (`DeskComposer`, operator decision of 2026-12-16): the words, the pick over them (`target`), and under them the room's agent bar (`DeskAgentBar`, `AskAgentBar`) with send at its end, the keyboard from the first key of each press; it takes no files and no mentions, which the room's box offers by options the small window leaves out.
At the press the card is folded (`AskUpdate.folded`): the box has the keyboard and nothing of the card shows, while the overlay draws Hide's face; the first typing tells the host (`typed`), which picks what the overlay outlines and unfolds the card there, and a click or a drag unfolds it too ([ask-hotkey.md](../ask-hotkey.md#the-press-and-the-pick)).
The box is the same element folded and open, so a syllable composed across the unfolding stays whole, and the caret is in it as the card opens.
The pick shows as the picture the press took of it (`PickedPicture`, operator decision of 2026-12-15): the window, the dragged region or the element in its own shape, 168 px wide, its foot cut past 112 px and fading out, with the `✕` that leaves the pick out on its corner; no picture is taken for it beyond the press's own.
Under the picture stand the app's icon, when the system gave one (on Windows with the window's picture, on macOS asked for by itself once picked), the pick's name (`<앱> · 창 전체`, `<앱> · 고른 영역`, or `<앱> · <종류>` / `<앱> · <종류> · <짧은 이름>` for a picked element, such as `버튼 · 보내기`, `문단`, `글`) and what was read: a quoted snippet of the element's text, else `글 n줄`.
While its text is read the picture is there already, with `읽는 중` and its turning ring beside it.
A pick with no picture, or one that could not be read (`읽지 못했어요` with a warning mark, or `다시 골라 주세요` when the element pointed at left its window's list before it was picked), is its name and those words on one line with no room kept for a picture, and nothing of an unread pick goes with the question.
When nothing could be read, the reason stands in the warning colour under the words inside the box, with what the operator can do about it: `손쉬운 사용 권한이 있어야 읽어요 · 설정 열기`, whose press ends the pick and opens macOS's settings, or `이 앱은 글을 주지 않아요 · 영역을 끌어 그림으로`, which names the drag the overlay already takes; `다 읽으면 보내요` and a refusal stand there too.
A send that waits or is on its way dims the words and holds send.
A new press brings a new chip and an empty talk, and leaves the words typed before it in the box; the box reads `무엇이든 물어보세요` until a conversation stands over it, then `이어서 말하기`.
The card's top is a handle (`AskHead`): held, the window follows the pointer and opens where it was let go from then on ([ask-hotkey.md](../ask-hotkey.md#the-small-window)); at its right stand `↗`, which does what ⌘Enter does and stands dim while that would do nothing, and `–`, which does what Esc does.
No keys stand under the box: they are said on hover, send's `↵`, `↗`'s `Hide에서 열기 ⌘↵` (`Ctrl↵` on Windows and Linux), `–`'s `숨기기 Esc`, and while the overlay is up the pick's name says `다시 누르거나 끌면 바꾸기 · ⌘클릭은 창 전체` (`Ctrl클릭` off macOS).
The agent bar is the room's over the default bot's pick (`desk_select`), so a choice made here is the room's next post's too and stays for the next questions; the hotkey conversation follows it from the turn of the next message sent with it ([below](#one-hotkey-conversation-per-bot)).
The page tells the host whether the conversation works (a turn under way, or waiting for a seat an agent can take) and the newest card it asks with of its own, a step hard to undo, the screen or its agent's question (`activity`, `hotkeyActivity`); while the operator hid the window the host's pill follows the first, and the second brings the window back ([ask-hotkey.md](../ask-hotkey.md#the-small-window)).

| The operator | What happens |
| --- | --- |
| Presses Enter with no words | Nothing is sent and nothing moves |
| Presses Enter while the card is folded (words kept from an earlier press) | Nothing is sent: the card unfolds over what is outlined, so the words are seen before they go |
| Presses Enter with words and nothing picked (`choosing`) | Nothing is sent; `물어볼 곳을 골라 주세요` stands under the box, and a click or a drag picks |
| Presses ⌘Enter (Ctrl+Enter) with no words | Nothing is sent; with a conversation drawn in the window, the core takes its number (`desk_thread_call` `open`, which moves the bot's kept side to it), Hide's windows come forward on it (`window_call`, `openHide`) and the small window hides; a refusal (it left) keeps the window and says why |
| Presses Enter | The words go to the default bot's hotkey conversation, with the pick unless its `✕` was pressed; the overlay ends (`endPicking`), the window stays and the conversation from the first message this window sent reads above the box, the answer being written included (`DeskChat`) |
| Presses ⌘Enter (Ctrl+Enter) | The same send with `open`: once it is taken, every window of this machine that opens bot rooms comes forward on the conversation (`window_call` `desk_thread`), and the small window hides |
| Presses Esc or `–` | The window hides (`close`); the words stay for the next press and the conversation goes on, a pill standing for it while it works |
| Presses `↗` | What ⌘Enter does, the same send or the same open |
| Picks another agent in the bar | The default bot's pick changes, as in its room; the next message sent goes to that agent at its own turn, after the messages sent before it |
| Presses Enter while the pick is read | The send waits (`다 읽으면 보내요`) and goes once that read ends, read or failed; any new pick (a new press, another target, the same one picked again; every click is a pick of its own, `AskUpdate.pick`), another drag beginning, the chip's `✕` or the window hiding drops it |
| Presses the chip's `✕` | The pick goes with nothing, and the bot's last answer in the hotkey conversation stands over the box, for the words to go on from (`Shown.since` null); a later picture or read of that same pick does not bring it back, and a new click or drag while the pick is up does, with the words kept |
| Clicks or drags again before sending | The chip and its picture become the new pick's and the words stay; a send that waited on the old pick is dropped |
| Sends again in the same press | The pick went with the first message, so the chip is gone and the words continue the conversation with nothing attached |

Nothing leaves the window before a send: the host's reads stay in the page until Enter or ⌘Enter.
The card takes the height of all it holds up to the host's cap for the display it stands on (`AskUpdate.maxHeight`, at most `ASK_WINDOW.maxHeight`), whatever height the window has at the moment, and the page asks the host for that height each time it changes, so the window grows with an answer and the conversation scrolls only past the cap.
A send is fixed when it is pressed (its words, its pick, whether Hide opens), keyed by its words and its pick so a send asked again after a lost answer makes nothing twice, Enter or ⌘Enter (`resendKey`); its answer clears the box only while the box still holds those words and takes its pick out of the box, also when the window hid meanwhile, so `↗` or Enter from the window the pill brings back sends nothing twice; an answer that comes after a new press or another read touches nothing of what is in front.
A refusal says why under the box in the room box's words (`deskSendRefusal`) and keeps the words.
The conversation drawn there starts at the first message this press sent into it, by the item the send's answer names, and starts again when a new conversation took the place of the one shown; a message that waits for the turn before it stands there too, after everything else.
After the chip's `✕` it starts at the bot's last answer, or at the first card that answer asked with, a question or an approval, which stands before it in the page and is drawn inside it (`lastAnswerStart`).
What follows the start is read by its place in the page, since an item's number names it and never orders it (`talkFrom`); a page read before that item was made draws nothing yet, and one the item has left by its front is drawn whole.
It is the thread's own conversation drawn for the window (`DeskChat` `size="window"`, `windowRows`): the operator's message is a bubble at the right with no name or time, the picture that went with it over it at the box's size with the pick's name under it (`<앱> · 고른 영역`), or that name alone when the pick had no picture; an answer is one line, the bot's face, its name and `방금` while it is written or the time once it was, over its words (a notice or a card has no time), with a block in the working colour after the last word while it is written; and until it has words of its own, three dots and `생각하는 중`, or its place in line, only while the core says a turn is on (`threadTurnLine`), so a stopped one shows none.
The steps an answer took (calls, letters, sessions it started), the count of replies and lines about the model are left to Hide's own window; the bot's question, an approval and a notice are drawn where they came.
While its page holds that message in a visible small window, the window reports it as the thread it shows (`window_thread`), so an answer read there is read, as one read in a room is ([status-model.md](../../status-model.md#hide-owns-the-read-axis-at-pane-level)).
The bot's question is answered there as in its thread, and anything else a press would open (a session, a mission, a chip) brings Hide's window forward on the conversation and hides the small one.

Why: the operator asks about what is on screen without leaving the app they are in, and decides with one key whether the answer is read there or in Hide.

Check: `web/src/ask/AskApp.test.tsx` (empty Enter, Enter, ⌘Enter and Ctrl+Enter, Esc, `✕`, a send while reading, the theme, the talk a press starts with and what the `✕` brings back, the bubble and the answer's line, the settings, the handle, `↗` and `–`, the room's box and bar, what it tells the host the conversation does), `web/src/components/desk/desk-turns.test.ts` (`windowRows`), `desktop/src/main/ask/askWindow.test.ts` (where the card stands), `desktop/src/main/ask/askHost.test.ts` and `web/src/ask/WindowCard.test.tsx` (whose the mouse is beside the card), `web/e2e/ask-window.spec.ts`, `web/src/ask/ask.test.ts` (the chip's words, `hotkeyActivity`), `web/src/ws.test.ts` (`window_call` naming a thread), and the gallery's `scene=desk&state=ask-window` and `ask-window-windows`, the eight states of the design in its own words with the head and the bar.

## One hotkey conversation per bot

Rule: a send with `source: "hotkey"` and no thread (`DeskThreadSend::source`) joins its bot's one hotkey conversation, the thread whose index line says `source: hotkey` (`ThreadLine::source`, `Threads::by_source`), and the first such send makes it; a send naming a thread and a source is refused `invalid_request`.
Its words are the message the conversation draws; the pick's picture is the message's file, kept with the conversation as every post's files are; the bundle's lines (`askBundleText`) are `context`, which reaches the agent after the words, inside `<asked-over>`, and is never drawn (`with_context` in `hide-core/src/runtime/desk.rs`, at most `DESK_CONTEXT_BYTES`, refused `message_size` past it).
The conversation runs on the bot's settings as any of its threads (agent, model, effort, profile), and replies, compaction and the seat line work as they do in every bot thread.
Every hotkey message, the first included, goes on what the small window's bar shows, the bot room's box pick (`desk_hotkey_pick`): it is checked on that agent and profile and carries that pick in its line (`DeskHotkeyAsk::pick`).
The conversation moves to a message's pick only when that message's own turn starts (`desk_hotkey_switch`), as no other thread does (D-10): messages sent before the pick changed still go where they were sent, the answer under way ends where it started, and a refused message moves nothing.
Another agent or profile drops the session the way a thread's profile switch does: the next process opens a new session that carries the conversation, and a line says `에이전트 <이름> · 다음 말부터 지금까지의 대화를 이어서 답해요`, which the small window draws with the message it came with (`talkFrom`); another model or effort alone is the thread's model line.
With the picked agent or profile unable to take a message the send is refused as a post would be.
A send keyed with `intent` and sent again answers the message the first made and adds nothing.
The thread cap never sweeps a source conversation, which is one per bot and place (`Threads::sweep`).

Why: the operator's questions from other apps read as one continuous talk with the bot, not one new thread per press.

Check: `hotkey_messages_join_one_source_conversation_off_the_center_list`, `a_hotkey_message_names_no_thread_and_its_retry_converges` and `a_hotkey_conversation_moves_to_the_agent_its_bot_picks_from_its_next_message` (`hide-core/src/runtime/desk/thread_call.rs`), `web/src/components/desk/desk-turns.test.ts` (the line drawn in the window), `past_the_thread_cap_a_source_conversation_stays` (`hide-core/src/runtime/desk/threads.rs`), `an_open_send_that_was_taken_calls_the_windows_to_its_thread` (`hided/src/desk_thread_call.rs`).

## Where it shows

Rule: the bot's conversation and its `모든 스레드` keep only the threads a person started in Hide: a source conversation is in none of `desk_threads.rows`, `live_rows`, a `list` page or a `threads` page, in none of the room's project parts and not in the room's find; it rides in `desk_threads.sources`, which every reader of a thread by its number also searches (`threadRow` in `web/src/deskThreads.ts`), and it counts in its bot's dot and in 내 차례 as any thread does, in the bot's other groups never.
In the bot's 개요 it stands in [외부 대화](../external-connections.md#a-bots-외부-대화), the first group, `단축키`, its one row the thread's dot, the conversation's title over its one line and how long ago it last moved, a press opening it at the room's right; while it asks it also stands in 개요's 내 차례, and while it holds an answer to read the 외부 대화 line says `· 새 답`.
In the sidebar it is one row of the 태스크 list as any thread is, standing in 읽을 것 once a finished answer waits, until it is read.
Plain Enter leaves the bot's kept side alone.
A hotkey send with `open: true` (Hide에서 열기) moves the bot's kept side (`desk.lane.bot_sides`) to its conversation, as a window naming its room does ([room.md](../hide-bot/room.md#the-room)).
On the phone the conversation is `단축키` under 외부 대화 in the bot's threads ([phone-app.md](../phone-app.md)); the computer sends the row with its `source` and keeps it before the list's rows in the frame's budget, and the bot carries the conversation's number (`PhoneBot::sources`), so a row the budget still left out stands by its place and opens by its number; a phone before it lists the conversation as any thread.

Why: a hotkey used many times a day would bury the threads the operator started in the room; the conversation still has one place to be found on every screen.

Check: `web/src/components/desk/glance-connections.test.tsx`, `web/src/mobile/botsTab.test.tsx` (`keeps a bot's hotkey conversation off its room's list…`), and the core tests above.
