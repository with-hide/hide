# The task board

- Code: `web/src/TaskBoard.tsx`, `web/src/boardModel.ts`, `web/src/BoardPlace.tsx`, `web/src/todos.ts`, `web/src/todoEdits.ts`, `web/src/components/board-card.tsx`, `web/src/TaskLens.tsx`, `hide-core/src/local_issues.rs`, `hide-core/src/tasks.rs`, `hide-core/src/runtime/todos.rs`, `hide-core/src/runtime/issues.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

The sidebar's 태스크 list widens into a board of four columns over the center, and the operator writes, edits and ends to-dos of their own on it (operator decision 2027-01-02).
The list and the board are one thing in two widths: the board draws the list's own rows (`taskList`) in the list's order, and no count is made twice.

## Turning it on

The board is off until the operator turns on `태스크 보드` in [Settings › 실험실](settings-labs.md#labs).
The switch is the core's (`ui_state.task_board`, `task_board_set`), so every window and every system has it, and a restart keeps it.
Off, nothing of it is seen: no button, no `할 일` line, no ⌘K entry, and the core publishes nothing of it and refuses a to-do of no project.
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
| 할 일 | the operator's open to-dos, newest written first |
| 작업 중 | the list's 작업 중 |
| 오늘 끝남 | the to-dos ended since this machine's midnight, newest ended first, and at its foot `지난 일`, which unfolds the older ones in the same column |

다시 볼 것, 쉬는 중, 정리할 것 and 보관됨 stay in the sidebar only.
The core stands the to-dos: one list in the board's order with each one's column (`navigator.task_board`, `tasks::task_board`), made again when a to-do changes and when its own clock turns the day, with no press and no restart.
The screen only leaves out what the device in front or a chip does not show.
A memo already started through the Start dialog stays in 할 일 until it is ended.
The narrow list has one folded line under its open groups, `할 일 N`, which opens to the same to-dos; a press on one opens it on the board.
A project that narrows the list narrows that line too, and the list's PR filter leaves it out, since no to-do carries a pull request.

The chips at the top narrow the board to `전체`, `내 일` (the to-dos of no project) or a project; only those that have a card are there, and a chip whose last card left reads as 전체.
An automation, a Hide Bot thread and a connected machine's own rows are no project's, so only 전체 shows them.

### A card

A card is a session row's body (`SessionRowBody`) on a card's surface: its title, one line that says why it stands there, and the project with the time.
An agent's card wears its agent's mark and says its question, its result or what it does now; a card of another device names the device.
What ended well, an automation's run with its answer included, leads with a green check and what stopped with a red cross, and no other card wears either.
An open to-do's card is its title and its project, with the memo mark.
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
That save still folds every to-do in the file into one memo each, also those nobody touched there, and a chosen `내가 확인하면` or `PR이 합쳐지면` is gone, since it is no word of the body; the to-dos of no project are kept and not shown there.

## The place at the right

One place at the board's right holds whatever needs room, and another card changes what it shows.
The press that opens it gives it the keyboard, and its card has the keyboard again once it closes.
`×` and Esc close it; while it is open 오늘 끝남 is its count alone, whose press closes the place and brings the column back.
On a board narrower than `--size-board-wide` it lies over the columns.

### A to-do

Every part is edited where it stands and kept as it is typed, with no save button (`web/src/todoEdits.ts`).
A change is one event once the typing rests for half a second, and at once when its field is left, the place closes or the page goes; it waits in the window until the core says it kept it, so a lost connection or another window's edit sends it again, and every one that waits goes out with the page.
`할 것`, `메모` and `완료 기준` take no typing until this window has read them as they are now (`useIssueDetail`), so a word is never written over one it did not show; another item read since leaves them in place, and a change made elsewhere is read again first.
A refused change keeps its words and says why under them; a title left empty is the one it had, however the place closes.
The two fixed 완료 기준 are chips under the parts, and their words in the field are the same choice.
`끝냄` ends the to-do, and an ended one says who ended it, offers `되돌리기`, which brings it back to where it was, and shows its parts to read until `고치기`.

### An agent

An agent's card opens its conversation there, in the parts a pane's own conversation has ([session-thread.md](session-thread.md), [pane-asks.md](pane-asks.md)): what it said, its question with its choices, and the box to say something.
`터미널로` goes to its pane, and so does a file, a page or a web address pressed in it, whose View then opens beside that pane as the same press over the pane opens it, one for the default browser leaving for it alone; another session its words name opens there in its place.
A finished turn shown there is read while the window is looked at, as its pane's focus would read it (`session_read`), so its card leaves as its row does; an ask is never read there, so its card stays in 내 차례 until it is answered.
An agent Hide has no conversation of opens its pane, and a mission's, an automation's, a Hide Bot thread's or another machine's card opens what its row in the list opens (`pressOwnAsk`).

Regression owners: `web/src/boardModel.test.ts` (every row kind in one column once), `web/src/TaskBoard.test.tsx` (the columns, the line, the place, the button), `web/src/todoEdits.test.ts` (nothing typed is lost), `hide-core/src/runtime/tests/todos.rs` (the switch, the day, a to-do of no project), `an_older_hide_reads_and_saves_the_file_and_no_word_is_lost` in `hide-core/src/local_issues.rs`, `a_finished_turn_opened_beside_the_board_is_read_and_an_ask_is_not` in `hide-core/src/runtime/tests/session_state.rs`, `web/src/issueDetails.test.ts` (one slot and two readers), and `web/e2e/task-board.spec.ts` (a to-do through a restart, and nothing once it is off).
Every state is in the gallery's `scene=task-board`.
