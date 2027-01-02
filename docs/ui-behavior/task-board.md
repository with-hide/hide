# The task board

- Code: `web/src/TaskBoard.tsx`, `web/src/boardModel.ts`, `web/src/boardDrop.ts`, `web/src/BoardPlace.tsx`, `web/src/BoardHandOver.tsx`, `web/src/todos.ts`, `web/src/todoEdits.ts`, `web/src/components/board-card.tsx`, `web/src/TaskLens.tsx`, `hide-core/src/local_issues.rs`, `hide-core/src/tasks.rs`, `hide-core/src/todos.rs`, `hide-core/src/runtime/todos.rs`, `hide-core/src/runtime/todo_command.rs`, `hide-core/src/runtime/issues.rs`, `hided/src/todo_cli.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

The sidebar's 태스크 list widens into a board of four columns over the center, and the operator writes to-dos of their own on it, hands them to an agent by dragging, and sees how each ends (operator decision 2027-01-02).
The list and the board are one thing in two widths: the board draws the list's own rows (`taskList`) in the list's order, and no count is made twice.

## Turning it on

The board is off until the operator turns on `태스크 보드` in [Settings › 실험실](settings-labs.md#labs).
The switch is the core's (`ui_state.task_board`, `task_board_set`), so every window and every system has it, and a restart keeps it.
Off, nothing of it is seen: no button, no `할 일` line, no ⌘K entry, and the core publishes nothing of it, refuses a to-do of no project, and lays nothing on an agent's row; `hide todo` says it is off and changes nothing.
Turning it off while it is in front brings back the screen it was widened over, and no to-do is lost either way.

## Opening it

One button at the right of `프로젝트 | 태스크` widens the list, lit while the board is in front; pressing it again narrows back to the screen it was widened over, and opening anything else replaces it.
It has no row in 바로가기 and no chord; ⌘K has one entry, `태스크 보드 열기`.
Widened from the 프로젝트 list, the sidebar turns to 태스크 in the same press.
The board opens on the project the list is narrowed to, and it follows the device in front as the list does.

## The columns

| Column | What stands there |
| --- | --- |
| 내 차례 | the list's 내 차례, then its 읽을 것, with the warning colour's ground while it holds a card |
| 할 일 | the operator's open to-dos nobody works on, newest written first |
| 작업 중 | the list's 작업 중, a to-do being started first |
| 오늘 끝남 | the to-dos ended since this machine's midnight, newest ended first, and at its foot `지난 일`, which unfolds the older ones in the same column |

다시 볼 것, 쉬는 중, 정리할 것 and 보관됨 stay in the sidebar only.
The core stands the to-dos: one list in the board's order with each one's column and the one line that says why (`navigator.task_board`, `tasks::task_board`), made again when a to-do or its agent's row changes and when its own clock turns the day, with no press and no restart.
The screen only leaves out what the device in front or a chip does not show.
A to-do and the agent it was handed to are one card: the to-do names its agent's pane, the card stands at the place the list gives that agent's row, and the row has the to-do's title wherever it is listed, a name a person gave the session standing before it.
A to-do that ended is its card in 오늘 끝남 alone; its agent's last turn is still one to read in the narrow list, and opening the ended card reads it.
The narrow list has one folded line under its open groups, `할 일 N`, which opens to the same to-dos; a press on one opens it on the board.
A project that narrows the list narrows that line too, and the list's PR filter leaves it out, since no to-do carries a pull request.

The chips at the top narrow the board to `전체`, `내 일` (the to-dos of no project) or a project; only those that have a card are there, and a chip whose last card left reads as 전체.
An automation, a Hide Bot thread and a connected machine's own rows are no project's, so only 전체 shows them.

### A card

A card is a session row's body (`SessionRowBody`) on a card's surface: its title, one line that says why it stands there, and the project with the time.
An agent's card wears its agent's mark and says its question, its result or what it does now; a card of another device names the device.
What ended well, an automation's run with its answer included, leads with a green check and what stopped with a red cross, and no other card wears either.
An open to-do's card is its title and its project, with the memo mark, and where it is not simply waiting one line says why it stands there: `누가 할지 고르는 중`, `시작하는 중`, why its start failed under a red cross, `맡은 에이전트가 닫혔어요`, what its agent asks to look at, or `명세 바뀜 · 끝내기 전에 읽어요`.
An ended one says what its agent saw or which pull request merged; one ended by hand says nothing.
A column draws forty cards and forty more each time it is scrolled near its end, so a project with its 2,000 to-dos opens the board as fast as one with none.

Before the first read each column is two quiet blocks; a device that does not answer leaves its last cards, dimmed; an empty 내 차례 says `나를 기다리는 것이 없어요`, and a to-do file that cannot be read says so in 할 일 rather than reading as none.

## Writing a to-do

`+ 할 일 적기` takes a title and Enter and is ready for the next.
While the keyboard is in it or words are, the line names where the to-do goes: a chip at the top decides it, else the last place chosen in this window, else the place of the newest open to-do, and a press on the name changes it.
One the core refuses comes back into the line with the reason the core gives, such as a project that holds its 2,000, and Enter tries it again; with no connection the words stay in the line.
On a board with nothing on it the line has the keyboard from the start.
A device that keeps its own issues (one reached over SSH or WSL alone) has no line, and `내 일` stands on the core's own machine alone.

## What a to-do is

A to-do is the project's memo grown, never a second record: the same record stands in the Overview's [Backlog](overview.md#backlog), and the memos kept before the board stand in 할 일 as they are.
Beside its title and `메모` (the memo's body) it has `할 것` and `완료 기준`, which is nothing, `내가 확인하면`, `PR이 합쳐지면` or a sentence of the operator's own.
One of no project is kept in the same file under an empty project path, which no project has (`NO_PROJECT`, `hide-core/src/local_issues.rs`).
A Hide from before the board reads the file: each record's `body` there holds every word of its parts, so no written word goes when an older Hide saves the file, which it does whole on any change of its own.
That save still folds every to-do in the file into one memo each, also those nobody touched there, and a chosen `내가 확인하면` or `PR이 합쳐지면` is gone, since it is no word of the body, as are the runs and who ended each; the to-dos of no project are kept and not shown there.

## The place at the right

One place at the board's right holds whatever needs room, and another card changes what it shows.
The press that opens it gives it the keyboard, and its card has the keyboard again once it closes.
`×` and Esc close it; while it is open 오늘 끝남 is its count alone, whose press closes the place and brings the column back.
On a board narrower than `--size-board-wide` it lies over the columns.

### A to-do

Every part is edited where it stands and kept as it is typed, with no save button (`web/src/todoEdits.ts`).
A change is one event once the typing rests for half a second, and at once when its field is left, the place closes or the page goes; it waits in the window until the core answers that edit by its own id (`issue_work.answers`), and every one that waits goes out with the page.
Words the core kept are never sent again, so two windows typing in one to-do stop sending once the typing rests and both show what was written last; a connection that was lost sends again only an edit the core has no answer to.
`할 것`, `메모` and `완료 기준` take no typing until this window has read them as they are now (`useIssueDetail`), so a word is never written over one it did not show; another item read since leaves them in place.
What a command, an agent or another window writes in the to-do that is open there shows at once, whichever way it was written: the core lays the to-do's parts again with every change of its store (`follow_shown_issue`).
A field being typed in keeps its words while they wait to be kept, and from then on shows the new ones too, with the keyboard still in it (`useTyped`).
A refused change keeps its words and says why under them; a title left empty is the one it had, however the place closes.
The two fixed 완료 기준 are chips under the parts, and their words in the field are the same choice.
The project's name at the head is the menu that moves the to-do to another project or to none while nobody works on it; its parts go with it, it takes a number of its new project, and the place stands on with what was chosen and typed there.
`끝냄` ends the to-do and `맡기기` hands it over; an ended one says who ended it and what they saw, offers `되돌리기`, which brings it back to where it was, with its agent when that is still there, and shows its parts to read until `고치기`.

### Handing a to-do over

`맡기기`, or a drop on 작업 중, moves the card there and opens the hand over (`web/src/BoardHandOver.tsx`): the spec to read with `고치기`, and under `이번 실행` the start panel's own agent, model and effort menus on its remembered choice ([start-usage.md](start-usage.md)), where it runs, and the words for this time alone.
It runs in a new working folder from the project's base, or in the project's folder as it is; a folder project has the second alone.
The base is the one every start that makes a folder uses, decided by the core (`start_base`) and named there: the branch chosen for the project, else its default branch, else the one the project's folder stands on, each while it is there.
A to-do of no project asks for one there, and `시작` waits for it.
Enter or `시작` starts it; `취소` or Esc puts the card back, to the to-do's own parts when `맡기기` opened it, and `×` closes the place.
What was edited in the spec is kept either way; the choices of the run are not.

A start is one event (`todo_start`) the core carries through: the folder, the agent with its first words, and the run it keeps on the to-do.
A start the core refuses made nothing; one that fails on the way leaves the card in 할 일 with why, and the place, which stands until an agent has the to-do, keeps the choices for another press, which uses the folder the failed one made.
A repeated press starts one agent, and a to-do an agent holds is not handed over again.
To-dos handed over one after another start one at a time in the order they were pressed, as Hide makes one folder or agent at a time: each waits in 작업 중 as `시작하는 중`, the next goes whether the one before it came through or not, and the agent reads the spec as it is when its own turn comes (`start_next_todo`).
Sixteen may wait, and one past them is refused with why.
`할 일로` or `끝냄` takes one out of the line, as turning the board off does, with nothing made and no run kept; a start already under way then goes on as an agent of its own.
Hide that ends meanwhile starts none of those that waited, and their cards say they did not start; one whose agent had its pane already is that agent's again once it is read.
The board stays in front: the started tab takes neither the screen nor the keyboard.
The new folder's branch is the to-do's number and its title's ASCII words, as the Start dialog names it, the number alone for a title with none, and the next free name for a second run.

The agent's first words are the spec as the operator wrote it, the words for this time, and how this one ends (`hide-core/src/todos.rs`); a spec past 48 KiB is left for it to read with `hide todo show`.
A to-do started through the Overview's Start dialog, or from any start that names it, is a run the same way.

### How a run ends

A run is one hand over, kept on the to-do apart from its spec: agent, model, effort, the words for that time, when it started, the folder it works in, the spec the agent read last, and how it ended; the ten newest are kept.
`hide-core/src/runtime/todos.rs` follows the newest one to its agent's row, by its pane and then by its conversation wherever that goes on: a `/clear` and a restart Hide makes keep it, a session opened again in another pane takes it along, and an agent started by hand where it ended does not.
Nothing stores that a run stopped, so a restart or a device that comes back finds the card where it was.

| 완료 기준 | What ends it |
| --- | --- |
| a sentence | the agent's `hide todo done --because "<what it saw>"` |
| nothing written | the agent first writes one line, marked `에이전트가 적음`, then as a sentence |
| `내가 확인하면` | the operator's `끝냄`; the agent's `done` brings the card to 내 차례 with what to look at, while its turn still runs too |
| `PR이 합쳐지면` | Hide, once a pull request of this run merged and none of them is open; the same merge never ends it twice |

A run's pull requests are those its agent's session holds and the one of the folder the run works in, unless that is the project's own folder, on the device it is on.
One that had merged before the run began is never its end, so a to-do handed over again waits for its own, also in a folder or on a branch an earlier run used.

An agent that rests without a word leaves the card in 내 차례 with its last line, its turn's summary or else its own last words, in the narrow list, the tile and the phone as well, until the operator says something, ends it or takes it back.
Its row says it stopped, and one that asks for a look asks for it as a question does; neither says it is done.
It rings once, when it comes to rest or asks for the look: what Hide AI then reads in that turn's end, such as a question in words, changes its line and rings no more, also once the to-do leaves the agent or comes back to it (`RowState::rest_keys`); once read it rings no more, and a to-do the operator brings back themselves does not ring.
An agent that is closed, or that the operator put away, gives the card back to 할 일 with its run kept; one that closed before its first turn, at its first question too, is closed the same way, and 시작하는 중 stands only while Hide is making its folder and its agent.
`할 일로` takes the to-do back from an agent that is there, which goes on as an agent of its own.

A spec that differs from what the agent read shows `명세 바뀜` on the card and at the right, and its `done` is refused until it read the new one; edited back to what it read, it is no change.
It reads it with `hide todo show`, whose answer then says that the to-do changed since, in which parts, and to go by all of it as it is now.
`지금 알리기` tells the agent at once, in the middle of its turn too, by one letter of the operator's ([Forced letters](../delivery/intake.md#forced-letters)): with someone's words unsent in its input it takes the letter at its next tool call or rest instead.
An agent in its first turn takes it once its start is over, two minutes after it began or when that turn ends ([Input ladder](../delivery/input-ladder.md)), and a letter whose change its agent read meanwhile is taken back.
An agent never changes what the operator wrote in the to-do it was handed.

### Dragging

Only to-dos are dragged, and while one is, only the columns that take it light (`web/src/boardDrop.ts`).
할 일 to 작업 중 hands over, any open one to 오늘 끝남 ends it, and an ended one to 할 일 brings it back to where it was; nothing else takes a drop, and each has a button at the right that does the same.

### An agent

An agent's card opens its conversation there, and a to-do's agent with the to-do's spec beside it, over the talk while it works and under it once it is the operator's turn, what it asks to look at over the talk, and `할 일로` and `끝냄` at the foot, in the parts a pane's own conversation has ([session-thread.md](session-thread.md), [pane-asks.md](pane-asks.md)): what it said, its question with its choices, and the box to say something.
`터미널로` goes to its pane, and so does a file, a page or a web address pressed in it, whose View then opens beside that pane as the same press over the pane opens it, one for the default browser leaving for it alone; another session its words name opens there in its place.
A finished turn shown there is read while the window is looked at, as its pane's focus would read it (`session_read`), so its card leaves as its row does; an ask is never read there, so its card stays in 내 차례 until it is answered.
An agent of no to-do that Hide has no conversation of opens its pane, and a mission's, an automation's, a Hide Bot thread's or another machine's card opens what its row in the list opens (`pressOwnAsk`).

## The command line

`hide todo` does everything the board does to a to-do, for an agent in any pane, a bot and the operator's own terminal: `list`, `show`, `add`, `edit`, `start` (맡기기), `stop` (할 일로), `tell` (지금 알리기), `done` (끝냄), `reopen` (되돌리기), and `criterion` for the line an agent writes where the operator left it blank (`hided/src/todo_cli.rs`, `hide-core/src/runtime/todo_command.rs`).
Each text it takes on the line it also takes from a file: `--work-file`, `--memo-file`, `--brief-file` and `--because-file`.
A command and a press are two ways to the same changes in the core, refused alike and on the board at once; `list` is the board's own order and columns.
An id is what `list` prints, the project's name and the number, `shop:L-3`, or `own:L-3` for one of no project; a project that shares its name is named by its folder, and a bare number only where one of the caller's project and 내 일 alone has it.
Without an id, `show`, `criterion` and `done` mean the to-do the calling agent was handed.
Another agent adds, edits, ends and starts to-dos when the operator asks it to, which the help says and nothing enforces, but one with `내가 확인하면` is ended by the operator alone; an ended to-do says who ended it.
The agent a to-do was handed stays the one it was handed to: it neither takes the to-do from itself nor hands it to another, so what its `done` needs and what it may not change hold for as long as it has it.

Regression owners: `web/src/boardModel.test.ts` (every row kind in one column once), `web/src/TaskBoard.test.tsx` (the columns, the line, the place, the hand over, the button), `web/src/todoEdits.test.ts` (nothing typed is lost), `hide-core/src/runtime/tests/todos.rs` (the switch, the day, a to-do of no project), `an_older_hide_reads_and_saves_the_file_and_no_word_is_lost` in `hide-core/src/local_issues.rs`, `hide-core/src/runtime/tests/todo_runs.rs` (every way a run ends or stops, the commands), `a_to_do_stands_where_its_run_and_its_agent_leave_it` in `hide-core/src/tasks.rs` (the column), `a_finished_turn_opened_beside_the_board_is_read_and_an_ask_is_not` in `hide-core/src/runtime/tests/session_state.rs`, `web/src/issueDetails.test.ts` (one slot and two readers), and `web/e2e/task-board.spec.ts` (a to-do through a restart, one handed over and ended by its agent beside `hide todo`, and nothing once it is off).
Every state is in the gallery's `scene=task-board`.
