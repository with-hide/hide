# A pane that asks

- Code: `web/src/PaneAskRow.tsx`, `web/src/paneAsk.ts`, `web/src/PaneHead.tsx`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## A pane that asks the operator

While a pane asks the operator, its second row says what it asks and nothing else (operator decision 2026-12-24): the word of the ask in the question colour (`--open-ask`), the ask in the text colour, and how long it waits.
The asks are the pane's own question, approval or block, and a raised descendant's; work left (`일 남음`) is no ask and stays a turn ([agent-panes.md](agent-panes.md#agent-panes-and-the-agents-explorer)).
The row and the head read as one: the row stands on the head's own ground with no line between them, its words start under the head's title, and the title steps back to the muted colour so the ask stands out.
There is no fill, rail, dot or chevron on the row: the status mark at the front of the head already says whose turn it is.
The row is one line high, the same as a turn's, and overlays the terminal without changing its grid.

- The word is `확인할 것` for the pane's own question, `확인할 것 N` when the session keeps several ([status-model.md](../status-model.md#a-question-still-waiting)), counting them all; `승인`, `막힘` and a raised ask's own verb for the others, after whose words `· 확인할 것 N` says how many kept questions wait behind them.
- A raised descendant's ask names the agent between the word and the ask; its hint adds `자식` or `하위 세션`, its product, its path, its checkout and the wait, and the row's accessible name says the relation too.
  `열기` at the row's end goes to that descendant, or for a draft to the parent whose input holds it, and is disabled with the connection reason beside it while that pane's device is not connected; a parent that has not received the letter is said beside the time.
- A person's turn (`hide agent ask-human`) keeps its place selectable, its copy and `다 했어요` on the row.
- The children button and the way back to a Hide Bot thread stand in the room before the title's column, and push the words only when they need more; below the tight pane breakpoint the words start at the row's edge.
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

The whole row is one button the keyboard reaches once, behind its words: a press, or focus, opens the sheet over the row at the pane's width, so the head itself seems to grow down over the terminal; `접기`, Esc and a press outside close it, and the keyboard moves in and out as in the turn card (`usePaneLayer`, `web/src/PaneTurnCard.tsx`).
It lists every question whole: the band's ask first when it is none of the kept ones, then the kept ones oldest first, each with when it was asked and `×`, and the ones put away struck through in their place, among questions one turn asked too, with `되돌리기` while the row stands.
Under them stand the request they answer, `내 요청` or `요청` when another agent sent it, and `기록 열기`: the turns before, the agent's answer and the letters are the session record's to show.
It holds no field and no choice, because the pane under it takes the answer.

### In the View menu's other modes

- Two lines ([Pane turn row mode](agent-rows.md#pane-turn-row-mode)) put the request on a line of its own over the ask, both under the title.
- Off draws no row: the ask's word rides the head after the title, in the question colour with no border, fill or wait, and opens the same sheet at the turn card's width; a raised descendant's ask stays on the children button's warning border, whose tree opens on it.

Regression owners: `web/src/PaneHeaderBand.test.tsx`, and `a_question_put_away_leaves_the_row_its_own_turn_ended_on` in `hide-core/src/runtime/tests/open_asks.rs`.
