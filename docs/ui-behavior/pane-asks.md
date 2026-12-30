# A pane that asks

- Code: `web/src/PaneContinue.tsx`, `web/src/limitStop.ts`, `hide-core/src/runtime/agent_sleep/switch.rs`, `web/src/PaneAskRow.tsx`, `web/src/PaneAskSheet.tsx`, `web/src/paneAnswers.ts`, `web/src/whyAsked.ts`, `web/src/paneAsk.ts`, `web/src/PaneHead.tsx`, `hide-core/src/runtime/asks_answer.rs`, `hide-core/src/runtime/turn_answer.rs`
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
  The sheet's title counts what the row's word counts, the pane's own thing for a person to do among them; an approval is not one of them and stands over the questions as a line of its own.
  A turn that only asks its open questions again counts as those questions, not as one more; a question on the agent's own screen does.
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
  One question alone has nothing to collect, so its Enter sends the answer at once (operator decision 2026-12-29); `알아서 해 줘` there only fills the field, to be undone in place.
- Words written and not yet taken by Enter are an answer too (Conductor's call for mission-6, 2026-12-28): the open field counts in `답 N개 보내기` and in how many are left, and goes with the rest; a blank one does not count, and a letter still being composed is finished first and goes once.
- `알아서 해 줘` answers `알아서 정해 주세요` in the place of what was written, which `고치기`, or on one question alone `되돌리기` in that button's place, brings back, and is not drawn on a question only a person can settle (`operator_only`, [A question still waiting](../status-model/questions.md#a-question-still-waiting)).
- A question put away is struck through in its place with `되돌리기`, left out of the send, and brings its answer back with it.
- One question alone has `보내기` beside its field and no foot; several have `기록 열기`, how many are left and `답 N개 보내기` under them.
- A question settled elsewhere leaves the sheet and its answer is not sent; if it was the one being written, the keyboard stays in the sheet, neither in the next field nor in the terminal. A new one joins at the end and moves nothing.

What was written stays in the window's memory under its session and the id its question was first asked under (`web/src/paneAnswers.ts`), so folding, `대화에서 보기`, the agent going to work, a plain message after which Hide lists the question again and the session being closed and opened again lose nothing; a question answered anywhere and asked anew later starts empty.
It goes once the pane took it, or past the 32 sessions written in most recently and the 64 questions of one.
A session that closes, or is cleared, under an open sheet with words not sent leaves the sheet standing with them and one line that says nothing was sent and that they are there once it is opened again.

### Why it was asked

Under the open question stands the paragraph of the agent's own message that holds the question's sentence, the sentence in the question colour; when that paragraph is nothing but the question, the paragraph before it stands with it.
`전체 보기` shows the whole message in place, `줄이기` the short form again; no Hide AI call is made.
The core reads the message by the turn the session's record keeps for the question (`ask_context_read`, `hide-core/src/runtime/turn_answer.rs`), on this machine or the pane's device, so an old question is read too, a question the agent asked while it worked by its own words, and puts it in the one `turn_answer` section the turn card's `전체 보기` uses.
A question listed again is read where it was first asked, by the sentence it had there.
One that cannot be read, or a message that does not hold the sentence, leaves the lines out, and the answer needs none of them.
`대화에서 보기` turns the pane to its conversation at the message the question was asked in, lit as the conversation's own question line lights it ([the tray over the box](session-thread.md)).

### Sending the answers

`보내기` sends every answer as one message, one `session_asks_answer`: each question on a line of its own and the words that answer it (`sessionAnswers`, `web/src/deskQuote.ts`), so the core closes the questions it names and no other.

- At rest the words are typed at once, as words an approval refuses (`Typed::AtRest`), and the questions leave the row with the Enter, before the session's record says so; no field takes a word while they are on their way, and the sheet closes and the keyboard goes back to the terminal.
- At work they join the pane's waiting line ([the waiting line](session-thread/waiting-line.md#the-waiting-line)) and go once at the agent's rest: the turn's row says `답 N개 대기 중` in the questions' place with `취소`, which takes them out of the line and opens the sheet with them again; an ask that takes the row meanwhile, an approval or another question, keeps that count and its `취소`, and the sheet lists them with their words.
  Before they are typed the core looks again: answers whose session left the pane, or whose question was settled elsewhere, are never typed, and stay with that reason and `취소` even with no question left beside them.
  Answers on their way into the terminal say so and offer nothing; ones that may have landed lead to the terminal and are not sent on from here; ones that stopped at words left in the terminal say that and lead there; any other line that stopped reads `답 N개 멈춤` with `이어 보내기`.
  `이어 보내기` sends on all that waits in the pane, so it is offered only while that is answers alone and none of them may have landed (`WaitingAnswersSnapshot::resumes`); with a message among them the line leads to the conversation, where all of it stands, or to the terminal for an agent without one.
  `취소` gives the words back only once the core says the lines left (`session_asks_take_back`, all of them or none), so words already on their way are not sent twice, and a refused or unsent `취소` opens nothing; one whose question waits no more stays on the sheet to be read until its `×`.
  An answer written in the conversation is counted here and taken back there, with its files.
  The turn they begin reads as the answer itself, the question it names left out (`request_summary`, `hide-core/src/request_view.rs`).
- Over an approval or a question on the agent's screen, over words left in the terminal where Hide can read its input ([What each system supports](../install/systems.md)), asleep, closed, on another session or a device that does not answer, nothing is typed or queued, one line says why, and the answers stay; the first two lead to the terminal.
  When the last question was answered elsewhere while the send was on its way, the sheet stays to say so until it is folded.
- A second press, and a press in another window for a question already answered, type nothing.
- A connection lost before the pane answered may have typed the words, so the sheet says so and sends nothing more until the operator has gone to that terminal.

### An agent at its usage limit

An agent its account's used-up usage limit stopped says `막힘` and `사용 한도 · 오후 2:30에 풀려요`, the time its account's spent window opens again as the usage read last had it, or `사용 한도에 닿았어요` where no read says ([status-model.md](../status-model/questions.md#a-stop-on-a-screen-only-a-person-ends-says-why)).
`이어하기` at the row's end lists the other accounts of its agent on its machine, each with the percent it has left, and the one picked takes the conversation over in the same pane, under the same registration (`agent_continue`, the move of `hide agent switch`, [ADR 0020](../adr/0020-agent-sleep.md)).

- Once the conversation is open there Hide types the one line that has the agent go on (`heal_letters::go_on_line`), ahead of what waits in the pane's line.
- The first time a conversation goes to an account Hide asks, since the talk and the files the agent read go there with it; going there again asks nothing, and the core keeps which once a conversation went (`AgentSleepStore::continued`), so every window agrees; a connected device's built-in default is asked about each time.
- A move that did not happen says where to and why in the limit's place until the next press or the agent's next prompt (`limit_stop.failed`), under whatever the agent asks or does now, the conversation staying where it was; text not sent in the input box refuses it and stays.
- The core says which profiles are in another account (`limit_stop.elsewhere`), so one that shares the used-up account is not offered.
- Under the accounts the menu lists the other agents installed on the machine, each with its profiles and, where known, the percent left ([Going on in another agent](#going-on-in-another-agent)); an agent with no other account, or whose conversation Hide cannot carry, has these alone, and a machine with nowhere to go says the limit and offers nothing.
- Claude Code's, Pi's, omp's, Hermes's and OpenCode's stop is their hook's word, which the core keeps in memory, so after the core starts again their row reads at rest until the next refusal; Codex CLI's, Grok's and Antigravity's is their screen's and stays.
- A figure is this machine's alone, so an account on a connected device shows `—` and its row no time.

While a conversation moves, by the press or by itself, the row says `개인 2 계정으로 옮기는 중` and nothing else, and the agent reads as at work everywhere (`limit_stop.moving`), so no mission, automation, parent or notice hears of a stop that ends by itself.

`자동 계정 전환` (Settings › Agents, under an agent's accounts, off at first and drawn only with two accounts or more) goes on in the next account with no press: the one after its own in the list, from the top again past the end, passing over one signed in as the same one, which the limit holds too (`hide-core/src/runtime/agent_sleep/auto_switch.rs`).
While it is on, a new start follows the same list ([Settings › Agents](settings-language-devices-agents/agents.md)).
It is one switch an agent for every machine, and turning it on is the operator's word for every account but the ones marked `전환 안 함`, so it asks nothing.
An account known to be signed out is no next account; a device's built-in default is not known, so one never signed in stops the agent on its own first screen.
An account that refuses the agent too is passed over in turn, each once until a turn of the agent finishes; with none left the row says `모든 계정이 한도예요` with `이어하기`.
A move by itself that did not happen reads as a pressed one: its reason and the button.
An agent whose own subagents still run waits for them, since they would end with it; the children it delegated run on in their panes and hold nothing.
A stopped mission's agents and a device that does not answer wait too, and an account is one place to go whichever profile names it, so one kept-out profile keeps out its account.

#### Going on in another agent

Another agent's program cannot open the conversation, so picking one hands the work over instead: the stopped agent ends as for a move, the other starts new in the same pane, on its own defaults and the machine's permission for it, and Hide types its first line, in the interface language.
The line names the agent and the title of the work, says to read the conversation with `hide session show <id>` and exact words with `hide session read <id> --request <n>`, to look at the changes in the working folder, and to go on from where it stopped (`hand_over_line`, `hide-core/src/runtime/agent_sleep/switch.rs`).

- Hide writes no summary of its own: the session record the command prints is the one the operator reads too, and the agent reads more where it needs to.
- The other agent takes the stopped one's place: its mission's role, letters, children and parent pass to it as to any agent that follows another in a pane ([delivery.md](../delivery/registration.md)), and the stopped conversation stays in the sessions list, from where it opens again.
- The row says `Codex에 넘기는 중` meanwhile and reads as at work, as for a move.
- The first time work goes to an agent's profile Hide asks, since what the stopped agent read goes there; the core keeps it with the accounts (`limit_stop.known_agents`).
- A question of the other agent's start, such as its folder's trust or a sign-in, stands in the pane as for any start, and the first line waits behind it.
- Words the operator left waiting in the pane were written to the stopped agent, so they pause and stay theirs to send (`▶`).
- When the other agent does not start, or ends before it took the line, the stopped one opens its conversation again in the pane and the row says why; one that is ended at a question of its start later than ten minutes after it asked leaves the pane to its shell, as any agent does.
  A start whose answer was lost is not followed by another, and the pane offers Retry.
- `자동 계정 전환` never picks another agent.

Regression owners: `web/src/PaneContinue.test.tsx`, `an_agent_at_its_limit_hands_its_work_to_another_agent_in_its_pane`, `an_agent_another_did_not_take_over_from_wakes_on_its_conversation_again`, `an_agent_at_its_limit_goes_on_in_the_next_account_by_itself_once_each` and `continuing_an_agent_at_its_limit_moves_it_or_says_on_its_row_why_not` in `hide-core/src/runtime/tests/mission_worker_sleep.rs`.

### In the View menu's other modes

- Two lines ([Pane turn row mode](agent-rows.md#pane-turn-row-mode)) put the request on a line of its own over the ask.
- Off draws no row: the ask's word rides the head after the title, in the question colour with no border, fill or wait, and opens the same sheet at the turn card's width; `이어하기` stands after it for an agent at its usage limit; a raised descendant's ask stays on the children button's warning border, whose tree opens on it.

While the agent works, `확인할 것 N` on the turn's row, or on the head in Off, opens the same sheet, and the row keeps it open while the agent goes on.

Regression owners: `web/src/PaneAskSheet.test.tsx` (each button and focus rule of the sheet), `web/src/paneAnswers.test.ts` (how much the window keeps), `hide-core/src/runtime/tests/asks_answer.rs` (what the session receives in each state), `why_an_old_question_was_asked_is_read_by_the_turn_its_record_keeps` in `hide-core/src/runtime/tests/node_issues.rs`, `web/e2e/pane-answer-sheet.spec.ts`, `web/src/PaneHeaderBand.test.tsx`, and `a_question_put_away_leaves_the_row_its_own_turn_ended_on` in `hide-core/src/runtime/tests/open_asks.rs`.
