# The agent list and its head

- Code: `web/src/mobile/ListScreen.tsx`, `web/src/mobile/ListRows.tsx`, `web/src/mobile/Gathered.tsx`, `web/src/mobile/gather.ts`, `web/src/mobile/HostPicker.tsx`, `web/src/mobile/HostList.tsx`, `web/src/mobile/UsageRings.tsx`, `web/src/mobile/usageModel.ts`, `web/src/mobile/TabBar.tsx`
- Index: [phone-app.md](../phone-app.md)

## The list's head

The list's header on the hosted app is one line at the title's size, cut short when long: the computer's icon in a small tile, its name without the `.local` macOS adds, its connection dot (green while connected, grey otherwise, its word read to assistive technology), `+N` for the connected devices it shows through it, and a chevron; under it how many other phones are connected.
Pressing it opens the device sheet; its hover fill lights only where a pointer can hover (the shared `hover` variant), so a tap leaves no filled box behind.
Its accessible name is the paired computer's full name followed by the devices connected through it (`+ Mac mini`).

The 에이전트 list's head shows the agents' usage as up to three rings left of `+` (`web/src/mobile/UsageRings.tsx`, its rules in `usageModel.ts`): one per agent pinned on the desktop, in the desktop's agent order, its logo inside a ring filled by the used percent in the tone of the desktop's chips ([Usage](../start-usage.md)), and no number.
An agent with two pinned windows is one ring, the fuller; an agent with no pin gets a ring while one of its windows is at 90% or more, in a free place or, past three, in the place of the ring with the lowest use, and an agent hidden on the desktop gets none.
A window with no percent (not read, not started, past its reset) draws no ring, never an empty one, so a computer with no reading, an older computer, which sends no usage, and an agent without limits draw nothing.
The rings are one press as tall as a finger, named `사용량` and then each ring's agent, window and percent; they keep their size, and a long computer name is cut short before them.
On 모든 기기 they are every computer's together, an agent several of them read once, at the fuller reading, whichever of them pins it.
A press opens the 사용량 sheet: the computer's name and how long ago it read (its oldest fresh reading), then each agent with its accounts, each window with its percent used, a bar and when it resets, the time of day today, with the weekday within the week and with the date from a week on.
An agent's default account goes unnamed while it is the only one shown, and is `기본` beside a profile's, which goes by its name; a profile in the account of a row before it is not repeated, and an account or an agent with nothing to show is left out.
An account whose last read failed keeps the values it had, or those of an older record on the computer, and says `새로 읽지 못함 · 40분 전 값`.
On 모든 기기 the sheet has a part per computer that sent usage, under its name, in the order the phone keeps them.
The sheet stays open while it has a window to show, though the rings went, and closes when the last one resets.

## The device sheet and every computer

The sheet ends with 기기 추가. A computer picked anywhere swaps in place: head and tabs stay, the list kept of it, or `연결 중…`, until its own comes, the address names it for reload or Back, and another phone protocol loads the start page.
Under the Mac being viewed the sheet nests the devices it reaches on a rail, as compact rows of the same two lines, each led by a server tile: its name with the desktop's `SSH` or `WSL` mark when the computer reaches it that way (none for a paired computer, and none from a computer that predates the mark), its state, and its counts while connected; a device that is not connected is dimmed and marked 연결 안 됨, and one short line says `이 Mac을 거쳐 보여요. 에이전트는 목록에 함께 나와요.`; there is no device filter.
A phone paired with two computers or more gathers them (PRD device-connect-iroh B55, B62), once the open computer's build offers connections between two Hides (its hello says `device_connect`, from 1.2.12): the app opens straight on 모든 기기 through the computer opened last that keeps its pairing (`hostToOpen`), and under the tab's name `모든 기기 · N ▾` folds open into 모든 기기, each computer's letter tile and name, 기기 추가.
The phone keeps each computer's last answer with its pairing, so a page opened on a computer that is off from the start still gathers the others.
모두 lists every group (내 차례, 읽을 것, 다시 볼 것, 작업 중, 쉬는 중) of every paired computer in one list, each computer's rows in the order its own list stands them, merged by each core's standing key (`tasks::Standing::key`; an older Mac's by when the row moved); each row wears its own computer's mission chips (pull request marks on the open computer's only); the open computer's row opens its detail, another's opens that computer on that agent, as its notification does.
While the list holds rows of two computers or more (agent rows, folded ones included, and each computer's own lines among them), every row leads its third line with its computer's letters (the device rail's, `tileMonogram`) left of the project; while every row is one computer's, none has them (operator 2026-12-04, 12-05; `computerChip` in `gather.ts`).
A computer's name is the one its hello gives (`mac_name`, `hide_platform::host::computer_name`, an older Mac's host name), kept with the pairing: a new name shows on the next connection.
Each group's title adds every computer's count, and 쉬는 중 stands open or folded for every computer at once, by the one choice this phone keeps (below).
An automation that stopped for a person on any computer is one more line of 내 차례 with its computer's letters: the open computer's keeps its [다시 켜기], and another computer's opens that computer on the automation's page.
Every computer's missions that are their own item stand there too, as mission rows with their computer's letters, counted as that computer counts them: the open computer's opens its mission page here, another computer's opens that computer on it.
A computer whose list left agents out to fit one relay message says so under the list, with its name and the count.
Under the list each computer whose rows are missing, or another one lost for 5 s, has one line: a spinner with its name and 연결 중…, its name with 연결 안 됨 from 30 s, or `<컴퓨터> 업데이트 필요` when its phone protocol differs from the open bundle's, whose notifications still arrive.
A computer that let this phone go ([Devices: phones](../devices/phone.md)) has no line there: it stands among the devices alone (operator 2026-12-22), in the `모든 기기 ▾` fold and in the device sheet, as `연결 해제됨` with `다시 연결`, which opens the QR scanner, and `모든 기기 · N` no longer counts it.
The other computers are connected only while 모두 is on screen and the page visible, each on its own read-only connection: a slow one holds none back, each stands on its last list till it answers; one away for 30 s takes its rows.
A computer chosen in the fold shows its own list, the list above; the choice stays in the address (`one=1`), so a reload keeps it.
A phone paired with one computer, or whose computer keeps connections off, has no device line and opens as before; 체험해 보기 stays on the first screen only with no computer, and is in Settings otherwise.
When the open computer opens another machine that now runs work of its own (after [바꾸기]), and this phone keeps no pairing with that machine, the list shows one line under the header, `<machine>도 폰에 추가할 수 있어요` with [추가] and a close (PRD device-connect-iroh B56): that machine's own work shows only once the phone adds it, while the work the open computer handed it stays in the open computer's list; [추가] opens 컴퓨터 추가, and either it or the close ends that machine's hint for good.

## The groups and rows

Agents sit in the desktop [태스크 list](../overview.md)'s groups, 내 차례, 읽을 것, 다시 볼 것, 작업 중 and 쉬는 중, under its names and in its order, with their counts (내 차례's the core's, as the bar's, and a dim `<computer>에 N개 더` line at its end for what that computer's frames did not carry, operator decision 2026-12-07): one list on the 에이전트 tab, as the desktop sidebar is one, updated live.
One rule cuts both lists (mission-131 list-rules): the core puts each task in its group and stands it in its place (`tasks::TaskGroup` on each card, `tasks::Standing`), the desktop draws the cards, and the phone's list is built from the same cards of this computer and of every device it reaches, so the phone keeps no section or order of its own; the lines no agent row carries (a bot's question, a mission's, an automation's) stand among a group's drawn rows by the desktop's rule too (`standItems` in `web/src/taskList.ts`, read by `groupLines` in `web/src/mobile/gather.ts`, operator decision 2026-12-07): newest first, in 내 차례 against when each row's ask began, in 쉬는 중 against the time each row shows, and ahead of the rows of any other group; a line that stands among folded rows folds with them, and 쉬는 중 folds whole even with no agent row in it, as the desktop's 쉬는 중 folds its items with its tasks.
정리할 것 and 보관됨 are the desktop's alone: a task the desktop lists under 정리할 것 rests in the phone's 쉬는 중, and an archived session is not sent; a task the operator put away rests in 쉬는 중 too, and rings no notification.
쉬는 중 keeps phone protocol 5's id `seen`, so a bundle from before it titles the group 확인함, and a computer from before it, which still sends its own quiet rows as `seen`, is drawn under 쉬는 중 as it sent them.
A row is the desktop's `SessionRowBody` (size `phone`): the status mark and the agent's logo; the task name, its marks, the mission chip and the time (`taskRowSince`); the question or result by `detailLine`, none while it works; then the children chip, the computer's letters, the project and the SSH device's chip.
The row names the project alone (`project`); a Mac that predates it sends project and branch.
Groups are separated by their titles and spacing, with no line between rows.
After the task name come the pull requests that name the agent, which never shrink, so a narrow phone cuts the name first (one as its state's mark and `#number`, several as each state's mark and count); a Conductor's row puts its open mission's chip after them, before the time, as the desktop row does, `!` while the mission waits on the operator and `k/n` while it runs; the row opens the detail, whose chips open the pages.
A task the operator starred to revisit wears the desktop's ★: in the mark's place in 다시 볼 것, and small after the name anywhere else; the phone cannot star or unstar, and a Mac that predates the star sends none, so its rows show no ★.
A group's title counts its top rows, folded ones too.
Inside a group the rows of this Mac and of its connected devices are mixed in the 태스크 list's order: 내 차례 the newest ask first, 다시 볼 것 the longest waiting first, 쉬는 중 by the time each row shows, and the rest by last activity, newest first, so an agent that just moved on the Mac mini stands above an older row of this Mac.
Every group lists every row, 쉬는 중 with its sleeping rows among them, where the desktop folds it (operator decision 2026-12-22); a group other than 쉬는 중 that a computer from before the task rule sends folded shows its first rows and `더 보기 N`.
`접기` at the end of 쉬는 중's title folds all of its rows and `펴기` in its place brings them back; the title keeps its count.
This phone keeps the last state for every computer's list and 모든 기기 (`hide.phone.resting` in the browser's storage), so another screen, another computer and the app opened again find it as it was.

A delegated child is not a row of its group.
It hangs under its parent as an indented row behind a vertical rail, two levels deep at most, with its own status mark, title, elapsed time and request or news line, in the sidebar's child order.
A parent leads its second line with the desktop pane header's children chip, `≡ ● 2 · • 3 ⌄` (the first child's mark, the children count, then the subagents), or `≡ • 3 ⌄` with only subagents; pressing it opens or folds the children, and the rest of the parent row opens the parent's detail.

With nothing to open the chip is drawn but does not press.
A parent opens expanded when a descendant asks the operator for something (an error, an approval or a question) and folded otherwise, and a change made on the phone stays on that phone: the desktop sidebar's folds never move.
A parent keeps at most five children in view and folds the rest under `더 보기 N`, which opens them in place.
What lies deeper than the second level waits behind that row's `더 보기 N`, so every agent can still be opened and answered from the phone.
A child whose parent is not in the list is a row of its group again.
Local sleeping conversations appear as separate rows in 쉬는 중, standing by when they slept, with Wake or Check status and no conversation detail or reply bar.
Those controls are disabled while disconnected or while one sleep request is waiting; a refused request keeps the row and asks the operator to check connection and session status before trying again.
With no agents the list is one line, 실행 중인 에이전트가 없어요.

## The bar at the foot

A bar at the foot of the lists has 에이전트, 미션 and PR, each an icon and its name, whether or not Hide Bot is on; only 에이전트 carries a count, the core's count of 내 차례 (the `notices` frame's `needs_you`, the icon's number too), none at 0; a notification lands there and the app opens there (mission-135).
Pressing the tab whose list is on view takes it to its top ([Moving between screens](shared-parts.md#moving-between-screens)).
