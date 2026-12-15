# Ask with a hotkey: a step that is hard to undo

- Code: `desktop/src/main/ask/act/final.ts`, `desktop/src/main/ask/act/finalWords.ts`, `desktop/src/main/ask/act/receipt.ts`, `desktop/src/main/ask/act/press.ts`, `desktop/src/main/ask/act/actHost.ts`, `desktop/src/main/ask/physical/takeover.ts`, `desktop/src/main/ask/physical/journal.ts`, `desktop/src/main/ask/physical/index.ts`, `web/src/ask/MiniApp.tsx`, `web/src/components/desk/bot-ask-card.tsx`, `hide-core/src/runtime/desk/ask.rs`, `hided/src/app_cli.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

A step in another app that sends, submits, deletes or pays is confirmed by the person once, made exactly once, and called done only when the screen shows it (operator decision of 2026-12-15).
Every other step is made without asking.
How an agent reads and acts in another app, and what `hide app` answers, is [Acting inside another app](ask-window.md#acting-inside-another-app-hide-app).

## Which steps are asked about

Rule: one place decides it for every click and key, from what the press would do in the read right before it (`finalOf`); the agent needs no special command and asks nothing itself.

| Pressed | Asked about |
| --- | --- |
| A button or a menu's item whose name or description speaks of sending, submitting (등록 too), deleting or paying, in Korean, English, Japanese or Chinese, or anything drawn in one | Yes, whatever is written |
| Anything else that takes a press (a link, a row, whatever kind the reader gives it) whose whole name is the act (`삭제`, `메시지 보내기`) | Yes; one that only mentions it (`결제 내역`, `삭제된 항목`) goes somewhere and is pressed |
| A control with no name (an arrow sign is none), or one whose name could mean anything (`확인`, `완료`, `OK`, `답장`), that reaches words still to be sent | Yes; with nothing written beside it, no |
| The yes of a dialog whose own words speak of such an act | Yes |
| Return in a box, whatever the modifiers; Space or Return on a control | As the button that sends that box, which is pressed in its place, since a key sent to a window behind others may go nowhere; or as a press on that control |
| Delete or Backspace on an item, with no box in the focus | Yes |
| A shortcut with Ctrl, Alt or the Command key that is no editing, saving or finding one | Only while the window holds words still to be sent |
| A control whose name says something else (굵게, 파일 첨부, 이모지, 취소, 임시저장), a menu button, a control that has a menu or whose part is open, a name that ends in an ellipsis, a box, a setting, a tab | No |
| A search: its button, Return in its box or in a browser's address bar | No |
| Anything the agent marks with `--final` | Yes; the mark only adds the question |

What a press reaches is told by the parts of the window, as `reachOf` in `desktop/src/main/ask/act/reach.ts` has it: the part sent alone with it first (a form, a dialog), then what the read shows apart.
Words are a box's words, a box Hide wrote into in a turn under way, or a box or a part that could not be read.
No reader tells which button a form or a dialog takes as its default one, nor what a link's script does.
So a link or a button whose script sends the form around it and whose name says something else is pressed without asking unless the agent adds `--final`, and every agent is told to add it when a press would reach other people or is hard to undo and its name does not say so.

Check: `desktop/src/main/ask/act/final.test.ts`.

## The card

Rule: the step is the thread's own question, so the small ask window, the conversation, 내 차례 and the phone show the one card and any of them answers it, as for [a step that needs the real mouse](ask-window.md#using-the-screen-when-a-step-needs-a-real-mouse); the mini shows it as a taller card beside them, and alone for a pane's agent.

- It says what will happen and where, the app and the room or document as its window names it (`카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?`).
- Under that stand the words that go with it exactly as they are in the boxes, each box by its name when there are several, spaces and line breaks kept; a long text scrolls in its own box, which says there is more below. For a delete or a payment it is what the row or the dialog around the button says.
- What could not be read whole, past 16,000 characters or in a password box, is said on the card, never left out unsaid.
- Two buttons: the act's own word (보내기, 제출, 삭제, 결제, 누르기) and 직접 할게요. Neither is the default.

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
| The room or document | The window's title, its page's address, its headings outside lists, and the entries picked in its lists |
| The text | Every box that goes with it, character for character |
| The control | Who it is, found again where it stood, and that it is not disabled |
| What is around it, for a delete, a payment or a step with no words | All that shows of the row, the dialog or the page it is in |

Any difference presses nothing, and one line says which (`방이나 문서가 바뀌어서 보내지 않았어요`); a new message in the same room is none.
In the same turn of the reader's line as the press, the control and up to four boxes are asked themselves once more.
Then the start is written to `ask-final.json` in the app's profile, on the disk before the press (a step whose start could not be written is not made), and the control is pressed once, in the background.
From then on nothing makes it again: not a second answer from another screen, not an answer that was lost, not a step that showed nothing, and not a restart, after which its conversation is told that it is not known.
Only a way the app refused, which did nothing, lets the next one go (the click posted to a window of a measured kind on Windows), after the same check.
A control only the real mouse or keyboard reaches is the person's: `마지막은 직접 눌러 주세요`.
When the app asks something of its own first (`정말 삭제할까요?`), the press that answers it belongs to the step already confirmed, so it is made without asking again: once, in that dialog, for the same act, within two minutes.

## What counts as done

Rule: `보냈어요` is said only when something new on the screen shows it (`receiptOf`), in reads of the window for at most 14 seconds after the press; else `보냈는지 확인해 주세요`, and nothing is pressed again.

| Step | What shows it |
| --- | --- |
| A message | The words said once more than before, as the last line of their list or with only new lines after it, in the same room, and no longer in the box |
| A form or a payment | New words of the page itself, outside its lists, that it was received, and none that it failed, with the words no longer in their boxes |
| A delete | The item gone from its list while every other item is still there |
| A step only the agent called final | Nothing: it is always left to the person to check |

An old line with the same words, someone else's new line, a box that only went empty, a page that only moved on and a read that stopped short say nothing.
The agent reads the same in the `screen step` line of its next `hide app` answer and is told to say it was done only for `done`.

Through an app's own command or a connection Hide holds no press, so the hotkey prompt tells every agent to ask the operator once in the conversation before anything hard to undo there (`with_context` in `hide-core/src/runtime/desk.rs`, `hide-desk/src/instructions.md`).

Check: `desktop/src/main/ask/act/actHost.test.ts` (`a step the operator confirmed`), `desktop/src/main/ask/act/final.test.ts`, `desktop/src/main/ask/physical/takeover.test.ts` (`a step that is hard to undo is confirmed once`), `hide-core/src/runtime/desk/ask.rs` (`the_hotkey_prompt_says_how_a_hard_to_undo_step_goes`).
