# A pane that asks

- Code: `web/src/PaneAskRow.tsx`, `web/src/PaneAskSheet.tsx`, `web/src/paneAnswers.ts`, `web/src/whyAsked.ts`, `web/src/paneAsk.ts`, `web/src/PaneHead.tsx`, `hide-core/src/runtime/asks_answer.rs`, `hide-core/src/runtime/turn_answer.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## A pane that asks the operator

While a pane asks the operator, its second row says what it asks and nothing else (operator decision 2026-12-24): the word of the ask in the question colour (`--open-ask`), the ask in the text colour, and how long it waits.
The asks are the pane's own question, approval or block, and a raised descendant's; work left (`일 남음`) is no ask and stays a turn ([agent-panes.md](agent-panes.md#agent-panes-and-the-agents-explorer)).
The row and the head read as one: the row stands on the head's own ground with no line between them, its words start at the row's left edge as a turn's do (operator decision 2026-12-25), and the title steps back to the muted colour so the ask stands out.
There is no fill, rail, dot or chevron on the row: the status mark at the front of the head already says whose turn it is.
The row is one line high, the same as a turn's, and overlays the terminal without changing its grid.

- The word is `확인할 것` for the pane's own question, `확인할 것 N` when the session keeps several ([status-model.md](../status-model.md#a-question-still-waiting)), counting them all; `승인`, `막힘` and a raised ask's own verb for the others, after whose words `· 확인할 것 N` says how many kept questions wait behind them.
- A raised descendant's ask names the agent between the word and the ask; its hint adds `자식` or `하위 세션`, its product, its path, its checkout and the wait, and the row's accessible name says the relation too.
  `열기` at the row's end goes to that descendant, or for a draft to the parent whose input holds it, and is disabled with the connection reason beside it while that pane's device is not connected; a parent that has not received the letter is said beside the time.
- A question the sheet takes an answer to ends the row with `답하기` after the time.
  An approval, a block and a question on the agent's own screen have no `답하기`: with no kept question behind them a press on the row leads to the terminal, the one place they are answered.
- A person's turn (`hide agent ask-human`) keeps its place selectable, its copy and `다 했어요` on the row.
- The children button and the way back to a Hide Bot thread lead the row, and the words follow them.
- `외 N건` opens the tree of the other raised asks only where the pane has no children button.

### How long it stays

The ask stays as bright until it is answered or put away.
It does not dim once the pane was picked: Hide knows that the pane was picked after the ask came, never that the ask was read, and a question that comes to a pane already picked would be dim from the start.
What was looked at still decides 내 차례 and the status mark ([read-axis.md](../status-model/read-axis.md)), and a pane that does not hold the keyboard is veiled whole as ever, its ask with it.

### Putting a question away

A question Hide keeps (`open_asks`) has `×`, 무시하기, in the time's place while the row is pointed at, on keyboard focus, and beside the time on a screen without hover.
The next question takes the row at once; when none is left the row says the last one struck through with `되돌리기` for as long as an info notice stands (`TOAST_INFO_MS`), then goes.
An approval, a block, a raised ask and a question the agent holds open on its own screen have no `×`: only their answer ends them.
The core takes the question off the row on every surface ([status-model.md](../status-model.md#a-question-still-waiting)); the row only shows the press before the core has answered.

### The sheet

A person who presses what asks them answers there (operator decision 2026-12-28): the sheet takes the answers, says why each is asked and sends them together, and what is left unanswered stays asked.
The whole row is one button the keyboard reaches once, behind its words: a press opens the sheet over the row at the pane's width, so the head itself seems to grow down over the terminal, with the keyboard in the open question's field; focus alone opens it and takes nothing, and Tab moves in as in the turn card (`usePaneLayer`, `web/src/PaneTurnCard.tsx`).
`접기`, Esc and a press outside close it and give the keyboard back to where the press found it, the terminal or the row.

- What the kept questions do not hold stands first with its own control and no field: a raised ask's `열기`, a person's turn's `다 했어요`, and `터미널로 가기` on the pane's own approval, block or screen question.
- One question stands open, with `×`; the others are quiet lines with when they were asked, `×` on hover, and a press that opens them; an answered one shows its answer and `고치기`, which opens it again with its words.
- Enter takes the words as the answer and goes to the next unanswered question, the last one to `보내기`; it sends nothing, an empty field answers nothing, and an Enter that ends an IME composition only commits it.
- `알아서 해 줘` answers `알아서 정해 주세요`, and is not drawn on a question only a person can settle (`operator_only`, [A question still waiting](../status-model/questions.md#a-question-still-waiting)).
- A question put away is struck through in its place with `되돌리기`, left out of the send, and brings its answer back with it.
- One question alone has `보내기` beside its field and no foot; several have `기록 열기`, how many are left and `답 N개 보내기` under them.
- A question settled elsewhere leaves the sheet and its answer is not sent; if it was the one being written, the keyboard stays in the sheet, neither in the next field nor in the terminal. A new one joins at the end and moves nothing.

What was written stays in the window's memory under the question's id (`web/src/paneAnswers.ts`), so folding, `대화에서 보기` and the agent going to work lose nothing.
It goes once the pane took it, once the pane's own machine no longer lists the pane, or past the 32 panes written in most recently.

### Why it was asked

Under the open question stands the paragraph of the agent's own message that holds the question's sentence, the sentence in the question colour; when that paragraph is nothing but the question, the paragraph before it stands with it.
`전체 보기` shows the whole message in place, `줄이기` the short form again; no Hide AI call is made.
The core reads the message by the turn the session's record keeps for the question (`ask_context_read`, `hide-core/src/runtime/turn_answer.rs`), on this machine or the pane's device, so an old question is read too, a question the agent asked while it worked by its own words, and puts it in the one `turn_answer` section the turn card's `전체 보기` uses.
One that cannot be read leaves the lines out, and the answer needs none of them.
`대화에서 보기` turns the pane to its conversation at the message the question was asked in, lit as the conversation's own question line lights it ([the tray over the box](session-thread.md)).

### Sending the answers

`보내기` sends every answer as one message, one `session_asks_answer`: each question on a line of its own and the words that answer it (`sessionAnswers`, `web/src/deskQuote.ts`), so the core closes the questions it names and no other.

- At rest the words are typed at once, as words an approval refuses (`Typed::AtRest`), and the questions leave the row with the Enter, before the session's record says so; the sheet closes and the keyboard goes back to the terminal.
- At work they join the pane's waiting line ([the waiting line](session-thread/waiting-line.md#the-waiting-line)) and go once at the agent's rest: the turn's row says `답 N개 대기 중` in the questions' place with `취소`, which takes them out of the line and opens the sheet with them again; a line that stopped reads `답 N개 멈춤` with `이어 보내기`.
  The turn they begin reads as the answer itself, the question it names left out (`request_summary`, `hide-core/src/request_view.rs`).
- Over an approval or a question on the agent's screen, over words left in the terminal, asleep, closed, on another session or a device that does not answer, nothing is typed or queued, one line says why, and the answers stay; the first two lead to the terminal.
- A second press, and a press in another window for a question already answered, type nothing.
- A connection lost before the pane answered may have typed the words, so the sheet says so and sends nothing more until the operator has gone to that terminal.

### In the View menu's other modes

- Two lines ([Pane turn row mode](agent-rows.md#pane-turn-row-mode)) put the request on a line of its own over the ask.
- Off draws no row: the ask's word rides the head after the title, in the question colour with no border, fill or wait, and opens the same sheet at the turn card's width; a raised descendant's ask stays on the children button's warning border, whose tree opens on it.

While the agent works, `확인할 것 N` on the turn's row, or on the head in Off, opens the same sheet, and the row keeps it open while the agent goes on.

Regression owners: `web/src/PaneAskSheet.test.tsx` (each button and focus rule of the sheet), `hide-core/src/runtime/tests/asks_answer.rs` (what the session receives in each state), `why_an_old_question_was_asked_is_read_by_the_turn_its_record_keeps` in `hide-core/src/runtime/tests/node_issues.rs`, `web/e2e/pane-answer-sheet.spec.ts`, `web/src/PaneHeaderBand.test.tsx`, and `a_question_put_away_leaves_the_row_its_own_turn_ended_on` in `hide-core/src/runtime/tests/open_asks.rs`.
