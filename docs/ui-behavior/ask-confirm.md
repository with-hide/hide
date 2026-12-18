# Ask with a hotkey: a step that is hard to undo

- Code: `desktop/src/main/ask/act/final.ts`, `desktop/src/main/ask/act/finalWords.ts`, `desktop/src/main/ask/act/press.ts`, `desktop/src/main/ask/act/actHost.ts`, `desktop/src/main/ask/physical/takeover.ts`, `desktop/src/main/ask/physical/journal.ts`, `desktop/src/main/ask/physical/index.ts`, `web/src/ask/MiniApp.tsx`, `web/src/components/desk/bot-ask-card.tsx`, `hide-core/src/runtime/desk.rs`, `hide-core/src/runtime/desk/ask.rs`, `hided/src/app_cli.rs`, `hide-desk/src/instructions.md`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

A step in another app that sends, submits, deletes or pays is confirmed by the person once and pressed exactly once (operator decision of 2026-12-15); whether it went is the agent's to tell from the window, not Hide's to prove (operator decision of 2026-12-17).
Every other step is made without asking.
How an agent reads and acts in another app, and what `hide app` answers, is [Acting inside another app](ask-window.md#acting-inside-another-app-hide-app).

## Which steps are asked about

Rule: one place decides it for every click and key, from what the press would do in the read right before it (`finalOf`); the agent needs no special command and asks nothing itself.

| Pressed | Asked about |
| --- | --- |
| Anything called by an act of sending, submitting (등록 too), deleting or paying, in Korean, English, Japanese or Chinese, by its name or its description, or anything drawn in one (`메시지 삭제`, `결제 10,000원`, `Pay $10`) | Yes, whatever is written |
| Anything that only mentions one and leads somewhere (`결제 내역`, `게시판 목록`, `삭제된 항목`, `Payment history`) | No; told by where the act stands, last in Korean, Japanese and Chinese and first or last in English (so `Post list` is asked about), by one rule for a button, a link, a row and whatever else a reader calls it (`namedAct`) |
| A control with no name (an arrow sign or a shortcut such as `Ctrl+Enter` is none), or one whose name could mean anything (`확인`, `완료`, `OK`, `답장`; `tellsItself`), that reaches words still to be sent | Yes; with nothing written beside it, no |
| The yes of a dialog whose own words speak of such an act or say an amount of money, or of a window that is only such a question | Yes |
| Return or Enter in a box with a draft, whatever the modifiers | Yes, as what the send, submit or pay button beside the box does; a plain Return or Enter beside one such button, not disabled, that sends this box and no other, is that button's press, asked and made as one with the same card, since the key reached neither a front window nor one behind others on macOS and Windows (it ended `unconfirmed` with nothing sent) while the button's own press does; with a modifier (Shift+Enter adds a line in most boxes), with none or several such buttons, with one disabled, or with one that would send another box too or instead (a message being edited above a composer that holds a draft), the key itself is pressed, and every agent is told to press the button |
| Space alone or Return on a control | As a press on that control |
| Delete or Backspace on an item, with no box in the focus | Yes |
| Any other shortcut, even beside a draft | No |
| A control whose name says something else (굵게, 파일 첨부, 이모지, 취소, 임시저장), a menu button, a control that has a menu or whose part is open, a name that ends in an ellipsis, a box, a setting, a tab | No |
| A search: its button, Return in its box or in a browser's address bar | No |
| Opening an entry of a list (a chat, a file, a mail, a channel): a press on the row, its cells, or what it holds that takes no press of its own (its words, a box that only shows them), whatever those words say | No: an entry says by its role that a press opens it, and a name made of the words it holds beside more of them (a chat's name over its latest line) is never read as an act; an entry that holds only its own name ("Delete issue" in a command list, "결제하기" in a list of choices) is called by it and asked once, and a control in the row (a delete button, a sign with no name beside a draft) is told by its own label and role |
| Anything the agent marks with `--final` | Yes; the mark only adds the question |

What a press reaches is told by the parts of the window, as `reachOf` in `desktop/src/main/ask/act/reach.ts` has it: the part sent alone with it first (a form, a dialog), then what the read shows apart.
Words are a box's words, a box Hide wrote into in a turn under way, or a box or a part that could not be read.
No reader tells which button a form or a dialog takes as its default one, nor what a link's script does.
So a link or a button whose script sends the form around it and whose name says something else is pressed without asking unless the agent adds `--final`, and every agent is told to add it when a press would reach other people or is hard to undo and its name does not say so.

Check: `desktop/src/main/ask/act/final.test.ts`.

## The card

Rule: the step is the thread's own question, so the small ask window, the conversation, 내 차례 and the phone show the one card and any of them answers it, as for [a step that needs the real mouse](ask-window.md#using-the-screen-when-a-step-needs-a-real-mouse); the mini shows it as a taller card beside them, and alone for a pane's agent.

- It says what will happen and where, the app and the room or document as its window names it (`카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?`).
- Whom or what the window's title does not name (a heading that names the room, a labelled recipient or a list of them, the lines at the head of the page before its first list or box) stands on a line of its own; where they are longer than 300 characters the card says that not all is on it. A heading that titles a list in a part with no box, or stands in a navigation, search or side part (ChatGPT's sidebar `Pinned · Projects · Recents`), names no one the words go to and is not on the card (operator, 2026-12-17), while the step is still held to it; so a window with neither, as ChatGPT is, shows its words alone under its question.
- Under that stand the words that go with it exactly as they are in the boxes, each box by its name when there are several, spaces and line breaks kept; a long text scrolls in its own box, which says there is more below. For a delete it is what the row, the dialog or the part around the button says, and for a payment the part around it that says how much.
- What could not be read is said on the card, never left out unsaid: words not read whole, words past 16,000 characters on the whole card, a password box, a message with no words, a payment with no amount, a delete with nothing that says of what (`무엇인지 읽지 못했어요. 화면에서 확인해 주세요.`).
- A phone and an outside connection are never sent the path in a project's token (`@project(...)`), so where the words hold one the card says on every screen that a phone shows them without it.
- Two buttons: the act's own word (보내기, 제출, 삭제, 결제, 누르기), with the key only when the key itself is pressed (`Return 키로 보내기`, Enter on Windows), never for a Return made by its button, and 직접 할게요.
  The question, both buttons and the note about hidden paths use the same interface language, the one Hide used when it wrote the question.
  Neither is the default.

Only the first button, pressed on the card by the operator, allows it.
직접 할게요, a message in the thread, the agent asking something else, the conversation deleted, Ask with a hotkey turned off and a quit press nothing, and so do ten minutes with no answer, after which the question leaves every screen.
The same step asked for again while its card waits is the same question.
The card's words stay in the conversation like any other of its messages; no log line, no answer the agent reads and no file of the desktop app holds them.

Check: `web/src/components/desk/bot-ask-card.test.tsx`, `web/src/ask/MiniApp.test.tsx`, `hide-core/src/runtime/desk/ask.rs` (`a_hard_to_undo_step_is_asked_with_its_whole_text_and_its_own_word`), `hided/src/app_cli.rs` (`a_hard_to_undo_step_is_asked_with_its_words_and_the_agent_waits`); the gallery's `scene=screen-mini` and `scene=desk&state=s3`.

## Making it, once

Rule: allowed, the step waits its turn in the act host's one queue, and right before the press the window is read again and held against what the card showed (`changedFact`).

| Read again | What it holds |
| --- | --- |
| The window | Its number and its app's process |
| The room or document | The window's title, its page's address, its headings, its recipients and every line at its head, and the entries picked in its lists |
| The text | Every box that goes with it, character for character |
| The control | Who it is, found again where it stood, that it is not disabled, and what in it takes a press of its own, since a click by place lands on that |
| What is around it, for a delete, a payment or a step with no words | All that shows of the row, the dialog or the page it is in |

Any difference presses nothing, and neither does Ask with a hotkey turned off or a quit in between, and one line says which (`방이나 문서가 바뀌어서 보내지 않았어요`); a new message in the same room is none.
The last such read is made in the same turn of the reader's line as the press, the windows listed and the whole window read again, and the press goes by that read, so every box and every way a box says its words is held to the card.
Then the start is written to `ask-final.json` in the app's profile, on the disk before the press (a step whose start could not be written is not made), and the control is pressed once, in the background.
From then on nothing makes it again: not a second answer from another screen, not an answer that was lost, not a step that showed nothing, and not a restart, after which its conversation is told that it is not known.
Only a way the app refused, which did nothing, lets the next one go (the click posted to a window of a measured kind on Windows), after the same check in its own turn.
A step told to stop stays stopped, whatever the switch says after.
A control only the real mouse or keyboard reaches is the person's: `마지막은 직접 눌러 주세요`.
When the app asks something of its own right then, in the same window, Hide answers it as part of the same step only when it holds words and answers alone (확인, 취소 and the like), names the very thing the card was about (`정말 ‘사진 2’를 삭제할까요?`) and otherwise only asks again (`yesOf`): by its one yes, once, while the room, the dialog and its words are still those it first showed, in the turn of the press.
A question that names nothing, another thing or more than the one, one with anything else to press, tick or fill in (a check box, a link, an entry of a list), one with no one yes, and every question after a payment, whose amount may be another, is left unanswered, and its yes is a step of its own with a new card; a card for a question that does not say of what says that it could not be read.

## After the press

Rule: once the press went, Hide lets the window settle for 400 ms, so a question the app draws for it a moment later has finished drawing, reads it once, waits for no proof of its effect and ends the step: `done` (`보내기를 눌렀어요`) when the press's answer came back, `unconfirmed` (`보냈는지 확인해 주세요`) when it may have run (its answer was lost, or the window could not be read after it); nothing is pressed again either way.
That one read only tells whether the app put up a question of its own (above), and whether nothing around the control changed, which the app's notes count as a press that showed no effect.
The agent gets the outcome in the `screen step` line of its next `hide app` answer, whose read is the window as it is then (`hide app screenshot` adds a picture), and is told that `done` means pressed once, not that it went: it tells the operator what it sees there, such as the new message at the bottom, and asks them to look when it does not show or the line says `unconfirmed`; a question the app asks about it later is answered by its yes with `--final`, a card of its own.

Through an app's own command or a connection Hide holds no press, so the hotkey prompt tells every agent to ask the operator once in the conversation before anything hard to undo there (`with_context` in `hide-core/src/runtime/desk.rs`, `hide-desk/src/instructions.md`).

Check: `desktop/src/main/ask/act/actHost.test.ts` (`a step the operator confirmed`), `desktop/src/main/ask/act/final.test.ts`, `desktop/src/main/ask/physical/takeover.test.ts` (`a step that is hard to undo is confirmed once`), `hide-core/src/runtime/desk/ask.rs` (`the_hotkey_prompt_says_how_a_hard_to_undo_step_goes`).
