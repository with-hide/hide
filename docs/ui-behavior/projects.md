# Projects: the Project tool, adding, opening, settings and disk

- Code: `web/src/ProjectTool.tsx`, `web/src/ProjectDetail.tsx`, `web/src/AddProjectDialog.tsx`, `web/src/addProject.ts`, `web/src/ProjectSettingsSheet.tsx`, `web/src/projectSettings.ts`, `web/src/DiskCleanupSheet.tsx`, `hide-core/src/disk.rs`, `hide-core/src/runtime/project_open.rs`, `hide-core/src/runtime/home_retire.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## The Project tool

Web owner: `web/src/ProjectTool.tsx`, `web/src/projectStatus.ts` and `web/src/ProjectDetail.tsx` (the worktree table, 남은 것 and 작업 비용 as card tabs on a desk); core owners: `hide-core/src/agent_state/tally/project_status.rs` (the counts and 흘린 것), `hide-core/src/runtime/strays.rs` (마무리 맡기기, 놔두기 and 되돌리기), `hide-core/src/usage_ledger/project_cost.rs` (each session's spend) and `hide-core/src/usage_ledger/tasks.rs` (the tasks and the week).
The Project tool is the rail's first tool and is about the project of the checkout in front (PRD lane-two-columns D-14, B26).
Its head names the project, then its repository, path and machine on one dim line, then ⚙, which opens Project Settings, and `✕`, which closes the tool column.
The left of the screen is state and the middle is work under way; this column is what came of it (PRD project-panel-results D-01), so it holds no list of what waits on the operator, which the sidebar's 태스크 list and Overview's PR tab already show.

Under the head one line counts `세션 N · PR N · 워크트리 N` (B1, B2).
세션 turns the sidebar to 태스크 narrowed to the project, PR opens Overview's PR tab narrowed to the project, and 워크트리 opens the worktree table in the viewing column, reading pressed while the table shows, when a second press folds it.
A project with no GitHub remote has no PR item, and after a failed read a ⚠ and the last read's age stand beside its number (B3).
While Hide AI's summaries are on and the project has open missed work, `놓친 일 N` in the missed-work colour (`--missed`) ends the line and opens the Overview's backlog with the project's 놓친 일 unfolded (B4).
A number is a quiet bar until the core has answered, and a 0 is drawn as 0 (B5).

`흘린 것 N` lists the worktrees where work ended unfinished: changes not committed, commits not pushed, or a pull request whose CI failed, where no agent works or waits on the operator (B6, B7).
A pull request that only has a reviewer's change request is not one, and neither is a checkout of the default branch.
A row shows a mark for what is left, the name of the task that last worked there (its branch when nothing names it), what is left (`커밋 안 한 변경 4파일`, `푸시 안 한 커밋 3`, `#1815 CI 실패`, as many as apply) and how long ago.
With nothing left the part is not drawn and the disk line moves up; past five rows it shows five and `+N 더` (B8).
Pressing a row brings the session that last worked there forward with the keyboard, when it is still open, and opens the evidence in the viewing column (B9): `남은 것`, the worktree's changed files and its commits not pushed, or the failing pull request's card when CI is all that is left.
`남은 것` lists the changed files, each opening its diff when the worktree is in front, and the unpushed commits from the front checkout's header read, or the committed files of another worktree; the core reads that worktree by its own path, apart from the checkout in front, so it lists whatever else is on screen.
A read that failed says so in one warning line with its reason, never `nothing left`; a failed read of a list already shown keeps that list under a line saying it is the last read.
Hovered or focused, a row's age gives way to `마무리 맡기기` and `놔두기`, both reached with Tab and read by name (B10).
`마무리 맡기기` writes fixed words for what is left to that session, in the operator's language since the agent reads them as the operator's turn (`커밋하고 PR 열어줘`, `브랜치 푸시하고 PR 열어줘`, `#N CI 실패 원인 고쳐줘` in Korean, `Commit and open a PR`, `Push the branch and open a PR`, `Fix the CI failure on #N` in English, together when several apply), or, with no session open, starts an agent of the same kind there (else the one the operator last started) with the same words (B11).
While it sends the button shows progress, and once sent it stays off until the row goes, so a second press sends nothing; once the agent works the row goes and the session shows as working on the left (B12); a failure keeps the row, turns the button back on and goes to the diagnostic log (B13).
When that agent ends with something still left the row comes back (B14).
`놔두기` takes the row out and leaves `되돌리기` in its place for a few seconds; a new commit in the worktree or a new CI failure on its pull request brings the row back (B15).
The core keeps 256 놔두기; past that the oldest goes, its row comes back, and the diagnostic log says so (B16).
An agent that edits files without staging them is seen when its turn ends, since the core reads the project's worktrees again then (B17).

The disk line shows the project's layers in one bar, its size, `머지됨 N · X GB 비울 수 있음` and `정리`, which opens the disk cleanup sheet; with nothing to free it is the bar and the size alone (B18).
While measured it is a skeleton, a project measured only in part is dim with no size, and a project on a connected device has no disk line (B19); how the panel's watch starts and stops a measurement is in Disk allocation and cleanup.

The column keeps one gap between its parts, the disk line included.

`최근 7일` shows the merged pull requests (with the open ones), what one cost and its tokens, how long one took (from the first call to its merge, with `실제로 일한 시간`, the working time of every session added up), the missions (with how often a node was opened again), and the seven days' cost with a bar per day (B21).
Each bar has its weekday under it, the last reading `오늘`, a small dot over it on a day something merged, and a legend (`비용`, `머지`) beside the total; hovered or focused, a bar's hint opens below it, clear of the legend, and reads `<day> · $X · 머지 N`.
A figure with nothing to show yet has its words dimmed, its card as any other's, and says what fills it instead of `–`: `PR이 머지되면` for the per-pull-request cost and time, `아직 없음` for missions; a figure with a value is drawn as usual.
A week with no task, no cost, no mission and no pull request merged or open draws no number at all (a week a person merged in is not empty, since the pull request counts are the project's own): the week and the costly tasks lie faint and colourless under `이번 주엔 작업이 없어요`, `에이전트가 여기서 일하면 머지된 PR, 비용과 시간이 쌓여요` and `에이전트 시작`, which opens the start panel on the project; the faint shapes are fixed decoration that is neither read nor pressed, while the core's first reading is still the full grey bar (B5).
The per-pull-request figures average the tasks whose pull request merged in the seven days; a task with no pull request counts only in the total and in the line `결과 없이 끝난 작업 N개 · $X ›`, its words muted and only its numbers in the warning colour, which opens the 작업 비용 table on 결과 없음 and is absent at 0 (B22).
The cost follows one rule everywhere (B23): a quiet bar before the core's first reading, `$0.00` when the reading found no priced call, `–` when no reading has succeeded, the last amounts after a later failure, an agent with no price named apart with its calls in no amount, `≥` when only part is priced, and `이 기기에서 실행한 것만 집계해요` for a project on a connected device, whose calls this machine does not read.
`비싼 작업` lists the three costliest tasks with their result in a fixed column (`작업 중`, the pull request's mark and number, or the result's word), so every name starts at one edge, then the name, `+N` child sessions, cost and time; a row opens the table with that task unfolded, and `전체 보기` opens it on 전체 (B25).
A task is named as the sidebar names its session: the agent row's title while it is open, else the record's own title (a name the operator gave first), and `<agent> 세션` only when the record has no title but its tool's name.
`Hide AI 제안 N ›` ends the column as one row under a rule while Hide AI has suggestions for the project and opens the Hide AI tool's 제안 tab (B26).

The 작업 비용 table opens in the viewing column as `작업 비용 · <project>` (B27): the seven days' total and day bars, the amounts by model and by agent, then `전체 · 머지됨 · 진행 중 · 미션 · 결과 없음` with each filter's count, and the tasks costliest first with their result, cost, tokens, time taken and working time.
Below 520px the tokens and working time move under the task's name, so every item stays at the 360px minimum (B35).
A task is a top-level session with its children and grandchildren; a child that made its own pull request is a task of its own, so the tasks never add up past the seven days' total (B28).
Unfolded, a task lists its sessions under their parents with agent, cost, tokens and working time, `가격 없음` for an agent with no price (B29).
The result is the first of `작업 중` (a session works or waits on the operator), the pull request it made (open, merged or closed; one it only worked on when it made none), `변경 남음` (changes left in the checkout it ran in, for the task that ran there last), `main 커밋` (a `git commit` one of its sessions ran, as its session file recorded it, in a checkout on the default branch or whose worktree reads merged) and `결과 없음` (B30, D-20).
A mission is one row with its pull requests merged out of made; unfolded it lists each node with its pull request, cost, retries and reopenings (B31).
Under 결과 없음 the result column holds `마지막에 한 말` and `대화 보기`, which brings the session forward while it is open and otherwise opens its record; the words are the line the record kept for the session's last judged turn, else the first line of its open row's last words, and empty when neither is left (B32, D-21).
A filter with nothing reads `이 필터에 맞는 작업이 없어요` with `전체 보기`, a project with no task in seven days `최근 7일 작업이 없어요` (B33), and past 200 tasks a line says `나머지 N개는 7일 합계에만 들어 있어요` (B34).
Hide AI's own use is in no task and stands under the table as `Hide AI 사용 $X` (B24).

The core derives the counts and 흘린 것 only on a publish whose inputs moved, and builds the tasks only when the ledger worker reports, the record's summaries change or those counts are derived again; nothing on those paths reads a file or runs a process (B37; [ARCHITECTURE.md](../ARCHITECTURE.md#project-status-and-cost)).

### Disk allocation and cleanup

Web owner: `web/src/DiskCleanupSheet.tsx`, `web/src/diskCleanup.ts`; core owner: `hide-core/src/disk.rs`, `hide-core/src/worktree_cleanup.rs`; node owner: `hide-host/src/disk.rs`, `hide-host/src/disk_layers.rs`, `hide-host/src/cleanup.rs`.
Allocated-on-disk sums main, linked worktree folders, and the shared Git directory once; nested roots belong to the longest matching root, hard links share one inode allocation, and descendant symlinks are not followed.
Each checkout is measured under its own limit of one million entries and 30 seconds, so a checkout that exceeds it or cannot be read is the only row that has no size; the reason is in the diagnostic log.
An incomplete measurement has no total, and allocated blocks are not a promise of reclaimable space, so the result states only the volume's free space before and after.
A node's project is measured and cleaned up on that node; a project of a device the core dials is neither measured nor cleaned.
The Overview's [Projects](overview.md#projects) tab is where a project's size shows: while it is on screen the core measures its projects one at a time in the order shown and keeps each answer for ten minutes, and its disk number, `머지됨 N → 정리` and the project panel's `정리` open the sheet below.
The Project tool and the worktree table measure the projects they show, through the same watch and the same ten-minute answers, so opening the panel on a project measured in the last ten minutes measures nothing.
Closing the last of them stops a measurement still running before its next checkout, and opening it again measures that project anew (PRD project-panel-results D-15, B20).
The lane counts the panel and the table as one holder per project and tells the core nothing once both are gone; the Overview's Projects tab takes the watch over while it is open.
When nothing watches a machine any more, its running measurement stops before the next checkout, and the node stops walking between checkouts, so a closed panel costs at most one checkout's walk.

Only what the ignore rules hide can fall into a layer, so every path git sees is worktree source and is never counted in a layer cell.
An ignored folder holding a valid `CACHEDIR.TAG` is build cache, one Hide's ecosystem table names beside its marker file is build cache or dependencies, and every other ignored path is Other.
Measurement reads no git index, so a tracked file inside an ignored folder is found only when the cleanup runs, and that cell is then skipped.
The table covers Cargo, Node, Python, Gradle and Maven, Swift, Dart, Elixir, .NET and Composer, and applies only to ignored folders; a symlink, a folder holding another git repository and a folder holding tracked files are never removed.
Other has no checkbox and its folders are never removed, because Hide cannot tell whether what a tool made there can be rebuilt.

The sheet is one large dialog with no subtitle: a stacked usage bar whose segments say their layer and size on hover, the filter, and a table with a row per checkout and columns Build cache, Dependencies, Worktree, Other and a total.
A column head is its name and the column's total for the rows shown, with no second line.
Main leads, the rest follow by size, and checkouts under 1 GB fold into `작은 체크아웃 N · X GB`; a row that is still being measured is a skeleton with a disabled checkbox, and a row that could not be measured is dimmed with no size and cannot be chosen.
The filter is All, Finished, Resting and Working, each with its count: Finished is a linked checkout the Overview already calls done that nothing is using, Working is a checkout something is using, and Resting is the rest.
Checkboxes sit on each cell, on each row (its build cache and dependencies, never its worktree), on each column head and at the top left, and they reach only the rows the filter shows; a group that is partly chosen shows the middle bar, and a cell that cannot be chosen is skipped by every group.
Choosing a worktree cell shows the same row's cache cells as included: they cannot be chosen apart and are not counted twice, and they leave with the worktree folder.
A checkout is in use while an agent there is working or waiting on the operator (a question, an approval or a blocked prompt, or an activity the engine does not report), an agent it delegated to is working or waiting wherever that agent runs, a terminal pane in it runs a process that is not a shell, or a server listens on a port opened from inside it.
A finished or idle agent and a shell prompt are not use: a pane that is merely open blocks neither a cache nor the worktree.
A worktree cell can be chosen only for a linked checkout that is merged into the repository's default branch, clean, is not the checkout in front, is not locked and holds no nested git repository, and has no live pane that is not one of its own; otherwise it is disabled and its tooltip says which.
The default branch is the base branch chosen in Project Settings, else the one GitHub names, else what `origin/HEAD` names (PRD git-freshness D-07), else, in a repository with no remote at all (none in its config and nothing under `refs/remotes`), the branch its main worktree has out once it holds a commit, which is what a clone of it would take as its default; never a branch the code assumes, and in a repository with a remote the main worktree's branch never counts (`hide_project::git::Repository::own_default_branch`, shared with the base branch protection's Auto).
Merged is the one judgment the sidebar's landed mark also reads (`worktrees::merged` in `hide-core/src/worktrees.rs`, D-06): HEAD is in the local default branch or in its `origin/` copy as of the last fetch (the review never fetches; the background fetch keeps that copy current), or a pull request GitHub merged into the default branch has exactly this HEAD as its head; a squash or rebase merge needs that last proof, and it needs no merge commit in a local ref.
GitHub's answer is the pull request list the project's read already holds, the last one kept while a read fails; that list holds only the 200 newest pull requests, so the review asks GitHub by branch for a HEAD the list does not name, and a worktree whose lookup fails is unverified rather than not merged, and a device's project, whose pull requests this core does not read, always asks by branch; with no GitHub answer only the ancestry counts.
A head the review proved by branch is kept by the core for that project and default branch (at most 1024, `review_merge_proofs`) and joined to the list the sidebar's landed mark reads, so the row is marked landed when the review offers it (B17); before any review the sidebar knows only the list.
A HEAD that moved past its merged pull request's head is not merged, a pull request merged into another branch proves nothing until that branch is in the default branch, and with no known default branch, or neither it nor its `origin/` copy present, the sheet judges no worktree.
Deletion still happens only when the operator confirms the reviewed rows; the Hide AI attempt retirement keeps its own rule (GitHub answering that attempt's pull request merged or closed).
When Hide cannot read what is in use, the sheet says so above the table with a retry and every checkbox is disabled; no banner or alert appears.

The bottom line reads `항목 N개 · X` (`항목 N개 · 워크트리 M · X` when a worktree is chosen, and a part that is zero is left out, so a worktree alone reads `워크트리 M · X`) and `정리` runs at once for caches and dependencies alone.
A chosen worktree whose finished agents and shells still have panes shows a terminal mark with their count beside its size, in the cell and again in the confirmation, which is the state shown instead of a sentence about it.
With a worktree chosen a confirmation step titled `<branch> 폴더째 삭제` (`워크트리 N개 폴더째 삭제` for more than one) says only that the branch stays, lists the worktrees with their sizes and pane counts and offers `워크트리 N개와 캐시 정리` (`터미널 P개 닫고 캐시와 워크트리 N개 정리` when panes close, the same consequence-first naming as Delete worktree's `Close N panes and delete`) and `돌아가기`, neither focused; going back deletes nothing and keeps the choice.
Cleanup deletes cache and dependency folders permanently, with no trash, and removes worktrees without force, keeping the branch.
Each cell is checked again when `정리` is pressed and again per folder: a cell that became in use, a worktree that changed and a folder that gained tracked files are skipped with their reason and the rest go on.
A worktree's panes are listed again just before its own removal and closed through the same pane close and confirmation Delete worktree uses, then the folder is removed without force; a pane that does not close leaves the worktree in place as a failed row (`터미널을 닫지 못함`) and the other rows go on.
A finished descendant that runs in another checkout is not closed with its parent's worktree: it stays as its own root.
A folder is moved into the repository's Git directory (`hide-removed`) and disappears from the checkout at once; the cleanup thread then deletes it, and the sheet reads `비우는 중 · N/M`, keeps going when the sheet is closed and shows its progress or result when opened again.
Only one cleanup runs in a daemon, and pressing the same confirmation twice removes each folder once.
When the cleanup ends the result is the one line `여유 A → B GB` over each cell as removed, skipped or failed with its reason; `다시 검토` measures again and `닫기` closes the sheet.
The Projects tab's disk cell, its tooltip and its top line then read the new measurement.
Every removed, skipped and failed cell leaves one diagnostic line with its kind, checkout, layer, bytes and reason code and no file contents.
Hover, filter and checkbox changes are local: they dispatch no core event and start no disk work, opening the sheet sends one review event and `정리` one confirm event.

### Adding a project

Web owner: `web/src/AddProjectDialog.tsx`, `web/src/addProjectParts.tsx`, `web/src/FolderBrowser.tsx`, `web/src/ImportableProjects.tsx`, `web/src/addProject.ts`, `web/src/importProjects.ts`; node owner: `hide-host/src/browse.rs`, `hide-host/src/importable.rs`; desktop owner: the `hide:pick-folder` channel in `desktop/src/main/host.ts`.
Add project opens one centered `Add a project` dialog from each of its entry points: the `+` on the sidebar's projects head, the end of the start panel's project menu (`프로젝트 추가…`), the empty Home's center button (B27), ⌘⇧N and the File menu; Escape and × close it.
With projects registered the projects head's `+` is the only one on screen; with none it and the empty Home's button are the two (PRD first-run-onboarding B51, B52; the `+` replaced the row under Overview by operator decision 2026-12-02).
Every view is laid out the same way (Doop page `프로젝트 추가 리디자인 12-05`): a view past the first is one head line, a back arrow, its title and the machine it works on (its laptop or server mark and name), with no separate Back row and no sentence under the title, and every view ends in one foot line, where the project would land at the left in the code face with its last folder brighter, and the view's one primary action at the right (`추가`, `클론`, `프로젝트 만들기`, `N개 추가`), so it always stands in the same place.
A surface that opens the dialog for a project of its own, a bot overview's `프로젝트 추가` for the bot's start folder, passes `actions.openAddProject(device, { purpose: "bot_start_folder", onAdded })`: the first view then says `추가한 프로젝트가 이 봇의 시작 폴더가 돼요` (`The project you add becomes this bot's start folder`) under its title, and `onAdded` is handed, once, the first project the dialog adds whichever way, the first row to land when an import adds several, or the project a chosen folder already was when the dialog goes to it; any other opening has neither (`AddProjectOpener` in `web/src/addProject.ts`).
A browser tab offers the same entry points without the chord (Chrome keeps ⇧⌘N); having no folder picker, its Browse folder opens the dialog's own folder list of this machine, as on a device below (`hostWays` in `web/src/addProject.ts`).
The Host selector beside the title, the machine's mark, its name and a chevron with no box, so the line reads `프로젝트 추가 · 이 Mac`, lists this Mac and every registered device, and starts on the focused device while that device is connected, this Mac otherwise.
A device that is not connected is listed as `<name> · 연결 안 됨` (`<name> · not connected`) and cannot be chosen, since its node can neither list, clone nor create; one that drops while chosen keeps the dialog on it with its ways disabled, and a folder list open on it says `기기 연결이 끊겼어요` (`The device is disconnected`) in place of the list with Add disabled (PRD device-add-project B31).
This Mac here is the machine the window runs on, which on a window of a machine whose core runs elsewhere is not the core's (`hostWays` in `web/src/addProject.ts`).
The first view is the same on every host: three tiles in one row, `Browse folder`, `Clone from URL` and `Create new project`, each a large (`--size-icon-lg`) icon over its name on one line, work on the host the selector names; `Browse folder` holds the keyboard, so Enter activates it.
On this Mac Browse folder opens macOS's own folder picker as a sheet on the window, which can also make a new folder, and a cancelled pick leaves the dialog as it was.
The chosen folder is registered with one `create_workspace`; the dialog closes when the project appears, and says `Adding <folder>…` until then.
Once the add was answered with a question or a refusal, a project that appears is another add's and leaves the dialog as it is.
A project added on this machine, whichever way below and from the first-run wizard too, opens in front on the one terminal tab its registration starts there (`spawn_workspace_creation` in `hide-core/src/live.rs`), never on the empty start screen, however many checkouts Hide has remembered before (`WorkspaceViews::entry` in `hide-core/src/workspace_views.rs`).
A project added on a device opens on one terminal tab there once that device's helper has confirmed the folder, the terminal New tab opens, and one added before the device has sent its first list of projects waits for that list; a folder whose checkout already has a tab there keeps what it has, and a terminal that cannot be opened leaves the project registered on its start screen with no notice, the reason going to the diagnostic log (`open_registration_terminals` in `hide-core/src/runtime/device_catalog.rs`).
A refusal stays inside the dialog as an alert naming the folder, and the dialog stays open for another pick: `outside_home`, `home_root` (a folder that holds home, `/Users` or `/`), `not_found`, `not_a_directory` or `invalid_path` from hided's `$HOME` line, or the core's own error.
A folder in a Git repository that holds the whole home folder (dotfiles kept in `~/.git`), on this machine or a device, has its own line, `홈 폴더 전체를 담은 Git 저장소 안의 폴더라 프로젝트로 추가할 수 없어요.` (`This folder is inside a Git repository that holds your whole home folder, so it can't be added as a project.`), from hided's `project_holds_home` or a helper's `workspace.create_refused.project_holds_home`, so it is not read as home itself; the same line answers home itself when home is that repository.
The home folder itself is a project the operator can add (PRD home-folder-project B1-B7): it is asked about once like a folder outside home, in its own words, `홈 폴더 전체예요. 이 폴더를 프로젝트로 추가할까요?` (`This is your whole home folder. Add it as a project?`), with the path and an `추가` button that holds the keyboard, from hided's `needs_confirmation` with `home: true` or a helper's `workspace.create_refused.needs_confirmation` with the same flag on `last_error`; `추가` registers it as a plain folder project named after the folder, with no Git header, and closing the question or the dialog without it registers nothing.
Typing `~` or the absolute home path in the folder field leads to the same question, on this Mac and on a device for that device's own home (B16).
Only a person's answer in this dialog registers home: an agent's `hide ~` is refused as `needs_confirmation` with the next action naming Add a project, and a pin on an unregistered row whose folder is home does not register it and says `홈 폴더는 프로젝트 추가에서 확인한 뒤에 추가할 수 있어요.` (`coreError.project.pinHome`); once home is registered `hide ~` only brings it forward.
A folder outside home, picked or typed, on this machine or a device (PRD wsl-device B15, B21), is asked about once instead: hided's `needs_confirmation`, or a device helper's `workspace.create_refused.needs_confirmation`, shows `홈 밖 폴더예요. 이 폴더를 프로젝트로 추가할까요?` (`This folder is outside your home folder. Add it as a project?`) in one light box with the path of what would be added (the folder, or the root of the project outside home it belongs to, such as the repository a subfolder or a linked worktree is in, so the operator is asked once) and, at the path's right, an `추가` button in the primary colour that holds the keyboard, and, when the folder is under the PC's C drive as WSL shows it (`/mnt/c`), the line `C드라이브 폴더는 WSL에서 조금 느릴 수 있어요.`; `추가` sends the path shown with its confirmation; the dialog closes when the project appears or keeps the folder's own refusal (`not_found`, `not_a_directory`, `home_root`, `outside_home` for a link under home that leads out of it) with the dialog open.
Nothing keeps the answer: picking another folder, changing the host, closing the dialog, and `Remove project…` on the project it added all end it, so adding that folder again asks again, and no setting lists allowed folders (B20).
On a device, the core's machine seen from a node's window included, Browse folder opens the dialog's own folder list of that machine instead, read by that machine's node (`Call::HomeList`, PRD device-add-project D-02).
The list opens on the folder it last showed on that machine, kept by the core per machine (`add_project_folder` and `device_add_project_folders`), or on home (`~`) the first time or when that folder is gone.
It shows one folder's children, folders first, as the machine's node reads them under its home: a name starting with `.`, a file macOS or Windows marks hidden, and a link that leads out of home are left out, and past 500 children the list says it shows only the first ones.
A folder that is a Git repository carries its branch, a folder that is not carries how many repositories it holds directly (counted up to 200 children each), and a folder already added as a project on that machine is dimmed with `추가됨` (a temporary project's folder is not: adding it takes that project as the operator's, closes the dialog and brings it in front, as a new project's add does); choosing it is not refused: its button reads `프로젝트로 이동` (`Go to project`), adds nothing, closes the dialog and brings that project in front.
Crumbs at the top of the list's box name the folder shown from `~ 홈`, each moving the list there; one click selects a row, a double click or → enters a folder, ← goes up, ↑↓ move the selection, and a hint row under the list names these keys, Enter left to the foot's button, which says what it does.
One field with a search mark, above the list, filters the folder shown by part of a name; a line starting with `~/` moves the list to the folder before its last `/` and filters by the rest, a whole child name choosing that child, and Tab completes the selected folder, or the first, and enters it (D-06).
An absolute path the machine names, `/srv/app`, or on a Windows device `C:\work\app` as Explorer copies it, quoted or not, is asked of that machine's node, which places it against its home: under home the list moves there and the field shows its `~/…` form, a link's real place included with what was typed after it kept, a path that names no folder says `그런 폴더가 없어요` and keeps the list, a folder that cannot be read shows the list's loading and failure states with `다시 시도` as any other move does, and one outside home says so beside the path, which Add then sends to be asked about as above.
On a device whose helper reports where it shows the Windows PC's drives (a WSL distribution, `host.windows_drives`), a Windows path typed or pasted there is that device's own `/mnt/c/work/app` (`wslDrivePath` in `web/src/addProject.ts`, PRD wsl-device B16); on a Linux or macOS device that is not WSL a drive path names nothing and only filters.
The foot names what Add would add, the head having named the machine: the selected folder, or the folder shown when nothing is selected, except a file, said there with Add disabled, or a folder already added, said there as `이미 추가한 프로젝트예요` with its button going to that project; home itself is a folder to add and Add on it asks the question above.
Add, or Enter, registers that folder with one `create_workspace` to that machine's node, judged and answered as a picked folder is; the list's own states are a loading line, `이 폴더를 읽지 못했어요` with `다시 시도`, an empty folder, no match for the filter, and a machine that disconnected while it was open.
`Clone from URL` (web owner: `web/src/CloneFromUrl.tsx`) and `Create new project` work on the host chosen, through its node, each in its own view of the same dialog whose head's back arrow returns to the first view and puts the keyboard on the tile it came from (D-07).
`Clone from URL` shows a `Git URL` field that holds the keyboard, and a `위치` (`Location`) field, typed into or picked through the folder mark at its end, which opens the native folder picker on this Mac and the folder list, as `위치 고르기` with `이 위치 사용`, on any other host, which opens on the parent the field shows and leaves the folder the core keeps for Browse folder alone; the parent starts in the folder most of that machine's projects live in (the latest added wins a tie), else at home (`~`); Create new project starts there too.
The folder the URL names is shown in the foot as the path it would make, `~/projects/<name>`, and that machine's node is asked whether it is free under that parent (`Call::NewFolderTarget`), so `Clone` is enabled only for an https, ssh (`git@host:path`, `ssh://`) or `file://` URL, a parent inside home, and a name nothing holds there yet (`already_exists` covers even an empty folder, since a clone never writes into a folder it did not make); each refusal is shown inline under its field.
While the clone runs the dialog shows Git's stage, worded in the window's language (`web/src/coreError.ts`), with its percent at the line's right over a 4 px progress bar, and `Cancel` takes Clone's place in the foot, and the fields and the back arrow wait; closing the dialog leaves the clone running, and opening it again shows it; the new folder already exists while Git writes it, so Browse folder lists it then, and a cancelled or failed clone removes it; a folder moved or replaced while it was cloning is not added, and the clone says so and points to Browse folder.
A finished clone is registered like a picked folder and the dialog closes when the project appears, or says it could not be added and that the repository is on disk for Browse folder; a failure (authentication, a stalled transfer, a missing repository) stays inline in plain words chosen by the core's `failure` code, with Git's own last line beneath it in a light code box when Git gave one, and `Clone` enabled again, and a cancel says nothing was kept.
`Create new project` (web owner: `web/src/CreateProjectView.tsx`) shows a focused `Name` field and the same `위치` field as Clone, naming the folder it goes in; the foot's path follows the name as it is typed (`~/projects/<name>`, a stand-in name until one is typed).
The folder starts as the parent of the most recently added project on that machine, else home; the location field, or the folder mark at its end, opens the native folder picker on this Mac, and the folder list on any other host, opening on the folder the field shows, to choose another; it is not typed into.
The host's node answers a `project_target` probe for every name and folder on the same home line the create is checked on, so a name that is not one folder, a folder outside home, something already standing at the path (`already_exists`) or a project already added there is said under the name and `Create project` stays disabled until the path is free.
`Create project` (or Enter) sends one `create_workspace` with `new_folder`; the core has that machine's node make the folder and run `git init` in it, and registers it, and the dialog closes when the project appears or keeps the failure with its reason.
A folder holding nothing, or only `.git` and a Finder `.DS_Store`, is what a create that failed after making its folder leaves, so it is not `already_exists`: the view says the project is made in it, and a retry continues there rather than being refused or making a second folder; a failed create never deletes the folder it made.

Under the other ways the first view shows `가져올 수 있는 프로젝트` (`Projects to import`) once the chosen machine's node has answered, and nothing while it looks, when it found nothing, or when it could not be asked (PRD device-add-project D-09 to D-14, B20 to B29).
The node gathers the folders every agent with a session reader worked in on that machine (Claude Code, Codex, Cursor, Grok, Pi, omp, Antigravity; an agent that gains one joins with no change), the projects Paseo keeps (`projects/projects.json` in `$PASEO_HOME` or `~/.paseo`, archived ones left out) and the workspaces Herdr saved (`session.json` in Herdr's config folder), and only reads them, so Paseo and Herdr keep working beside Hide.
Each folder counts as the project a registration of it would add, so a repository worked in from linked worktrees and subfolders is one row, and home, a folder outside home, the home dotfiles repository, a folder that is gone, a folder inside Hide's own `~/.hide` (where Desk and Hide AI run their agents; a Hide worktree there still counts for its repository) and a project already added on that machine are not rows; the rows are those active in the last thirty days, newest first, at most twenty.
An ⓘ beside the heading says, on hover, where the rows come from and that those apps stay as they are, and `최근 작업 순` (`Most recent first`) at the heading's right names the order.
When the rows come from more than one source, a row of rounded chips under the heading, wrapping when they do not fit, reads `전체 N` (`All N`) and one chip per source, an agent's logo, its name and how many rows it named, the most first, the one shown in a light fill with an edge, so the dialog's one strong colour stays its primary button; a chip shows that source's rows alone, and pressing it again, or `전체`, shows every row; a row two sources named counts in both.
A row is a checkbox, the project's name over the folder it sits in (`~/projects` for `~/projects/app`, the whole `~/…` path on hover) in mono, its source marks at the right (the agent's logo, with its product name on hover, or `Paseo`, `Herdr` as an outline badge) and how long ago it was active; the whole row checks it.
The rows scroll past the folder list's height, and the dialog's foot line holds their two controls, beside each other: `모두 선택` (`Select all`), or `보이는 N개 선택` (`Select the N shown`) under a chip, at the left, which checks or clears every row shown, half-checked when some are, and at the right a disabled `추가` (`Add`).
Nothing starts checked: once rows are checked `추가` reads `N개 추가` (`Add N`) and adds every checked row.
Each add is the `create_workspace` a picked folder sends, with a request id of its own, one at a time, so the dialog stays open: a row on its way says `추가하는 중…` in place of its time, a row whose project appears on that machine leaves the list, a refused row stays checked with its reason under it and is sent again by the next `추가`, and a row already sent is not sent twice; a project added meanwhile from another window or the CLI, or another add's refusal, answers no row.
A Herdr row adds the folder alone, as a project with one terminal tab; the Herdr import below brings its tabs, layout and conversations, and a workspace imported later in the same folder joins that project rather than making a second one.
A source the node cannot read (a file it cannot open, one that is not a regular file such as a pipe, past 4 MiB, in a form it does not know, an agent's session folder it cannot list, or one it had not reached after 20 s) leaves out only its rows and is logged as `add_project.import_source_dropped` with the source and the reason; nothing shows on the screen.
The first-run wizard's project step shows the same list, since it draws the same views.

### Opening a folder from a terminal

CLI owner: `open_path` in `hided/src/cli.rs`; daemon owner: `hided/src/project_open.rs`; core owner: `hide-core/src/runtime/project_open.rs`; page owner: `showProjectOpened` in `web/src/opening.ts`; desktop owner: the `hide:come-forward` channel in `desktop/src/main/host.ts`.
`hide .`, `hide <path>` and `hide open <path>` open a folder as a project from any terminal, the way `code .` opens VS Code.
The path is read on the machine the command runs on, from that shell's working directory.
A folder a registered checkout holds, the checkout itself or a folder inside it, brings that checkout in front, the deepest one when worktrees nest, and registers nothing.
Any other folder is registered by the same `create_workspace` Browse folder sends, so it is judged by the same rules and opens on the first terminal tab its registration starts; a folder outside home is refused with the advice to add it from Add a project, since only the dialog asks that question, unless a project the operator already added holds it: that registration was the answer, so the checkout comes forward as one under home does, and a link inside it that leads out of it is still asked about.
Then every Hide window of the core's machine shows that project in place of All projects or an Overview, as a click on its sidebar row does, and the desktop window comes forward; a browser tab shows it too but cannot raise itself.
With no window open the command opens Hide as bare `hide` does, already on that project, and with no Hide running it starts Hide first.
A path that is not a folder, or one that cannot be registered, is answered with the reason and what to do next, and the command exits non-zero; nothing else opens.
A command's name wins over a folder of the same name: `hide status` is the command, `hide ./status` opens the folder `status`, and a word that is neither is answered as neither.
On a connected device the command works in a Hide pane there: the device's helper judges the folder against that device's home, the device comes forward on the project, and its first terminal opens there once the helper has confirmed the folder.
A plain SSH shell on the device works the same way while the device is connected: its helper takes this one command from a process of the account it runs as, and nothing else that shell runs gains a pane's reach ([INSTALL.md](../INSTALL.md#what-each-system-supports)).

#### A folder an agent opens is a temporary project

Core owners are `hide-core/src/runtime/temporary_projects.rs`, `hide-core/src/runtime/project_open.rs` and `hide-core/src/runtime/spawn_folder.rs`.
A command run in a pane where an agent is registered is the agent's; one run in a shell pane, a plain terminal or a device's plain shell is a person's (operator decision 2026-12-11, after six measurement folders an agent opened stayed in the operator's list for days).
When an agent opens a folder no registered checkout holds, Hide lists it as a temporary project with the same appearance as any other project.
The [Projects sidebar](sidebar.md#sidebar-hierarchy) omits the extra row for an unregistered, unpinned Git repository when all its panes are already reachable under the mission conductors working there.
`hide <path>` reports that it is temporary and opens no terminal or window.
[`hide agent spawn --repo <path>`](../delivery/registration.md) opens an existing plain folder the same way on this machine, an SSH device or a paired computer, and starts the child there.
The operator's checkout stays in front.
The project appears only after the child starts, so an interrupted or refused start leaves no project.
A paired computer keeps its own list and counts a pane reported by the connected computer's node as open there.
After a restart Hide waits for the complete list of restored guest panes, even if empty, before retiring any temporary project on this computer, since a guest may have joined one already open.
The host keeps the saved list until the node has checked for surviving panes, even if the paired computer runs an older build.
Projects on SSH devices use their own sessions and do not wait for this list.
For home itself or a folder outside home, a person must first use Add a project and select this computer or the SSH device.
For a paired computer, use its own Hide screen.
An agent's open of a temporary project already listed brings nothing forward either; its open of the operator's own project comes forward as anyone's does.
It is in use while a live registration, running or asleep, works in one of its checkouts, or while a pane is open in it, and until an agent first works there the agent that added it keeps it.
Once it is not in use and that agent has given way or ended, it leaves the list as Remove project removes a project with no panes; the folder and its conversations stay on disk, and opening or adding the folder again adds it anew.
The operator takes it as theirs, an ordinary project from then on, by pinning it, by adding its folder from Add a project or from a terminal of their own, or by opening a tab or starting an agent in it from the screen.
There it runs one open at a time and six a minute; past either, or with the device not connected or open in more than one Hide, the shell hears why and what to do, and the command exits non-zero.

### Removing a project's registration

`Remove project…` removes only Hide's registration and never deletes files, worktrees, sessions, or engine workspaces.
A project with panes is not refused; under the title and the path one facts line names the panes that close, the running agents that stop (left out at zero), that only the registration goes (a row the engine shows without one goes with its panes), and that files stay on disk; `Keep project` is a neutral button.
On confirmation the core closes every pane in the project's checkouts and waits for confirmation before removing the registration and its row; a timeout or refusal leaves the project registered with the reason in the error banner, and a repeated request continues from the panes that remain.
When an agent in the project spawned agents that run outside it, the confirmation lists them as Delete worktree does, with `Remove only` and `Close N agents and remove` (the destructive one) in place of its one button, neither holding the keyboard; the second closes those agents deepest first and removes the project only once all are gone, a refusal or timeout leaving the project registered with the reason in the error banner and a retry continuing from the agents that remain.
Removing the project that holds the focused checkout moves focus and pane selection to the next project.
An add that lands mid-removal cancels the removal and says so, rather than losing the project it just opened a pane in; a completed removal disappears from the snapshot and a repeated request is a quiet no-op.
A row the engine shows without a registration offers `Remove project…` too: its confirmation counts its panes the same way and says the row goes with them, the confirmation closes those panes, and the row leaves once the engine drops its workspace; a timeout leaves the row with the reason in the error banner, and repeating the removal closes the panes that remain.

## Retired Home

Core owner: `hide-core/src/runtime/home_retire.rs`, `hide-host/src/home.rs` (see ARCHITECTURE.md, Retiring Home). Web owner: `web/src/startTargets.ts`, `web/src/StartPanel.tsx`.

Hide keeps no Home (PRD retire-hide-home): no `~/hide` is made, no start target, sidebar row, project menu or phone target is named Home, and an agent or a tab always starts in a project's checkout.
A start with no project to start in offers `프로젝트 추가` in place of its start control, which opens Add a project with the front device as Host; the phone's start sheet and the empty screen offer the same.
The first launch after the update removes, on each device, only what the old Home's marker lists as Hide's: its links, its guide and its `CLAUDE.md`.
A link the operator changed, any file they added and a `~/hide` with no marker stay as they are.
When anything is left in `~/hide`, or Hide recorded a session or an open pane there, it stays as an ordinary pinned project named `hide`, and the agents that ran in Home read and resume as that project's agents; otherwise the empty folder and its registration go.
Nothing is shown while this runs: a failure keeps the project and goes to the diagnostic log, and the next launch tries again; a device whose helper has not updated is left alone until it does.

## Project settings

A Git project or plain folder's gear, project menu and the Overview's project panel (Projects tab) open the same Project settings dialog without selecting or folding that project.
The gear shares the buttons with New work, More and the repository mark: they appear on hover, keyboard focus (never the focus a mouse press leaves behind: they leave when the pointer does) or an open menu and stay visible on devices without hover; `⋯` is always the last of them, after the repository mark. They stand over the end of the project name, which fades under them, so the name keeps its width whether they show or not.
Closing the dialog with Escape or its close button restores the opener's focus and leaves the screen, selected device and checkout unchanged.

The dialog is 880 by 640 when the window permits it, with a fixed 200-wide navigation list for Connections, Working style and Memory; only the page scrolls.
Choices are scoped to the owning device and canonical main-worktree root, shared by all of that project's checkouts.

Connections opens with the project's name: a field showing the name the operator gave it, with the folder's name as its placeholder while it has none, applied by Enter or `Apply` and saved like every other choice, pending, saved or failed beside it.
The name is what every surface calls the project: the sidebar's project and folder rows, the Overview and its Projects tab, the command palette, the phone, the dialogs that name it, and what agents read, such as `hide ps` and an agent's project; the folder on disk, its path and Hide's registration keep their names.
Leading and trailing spaces are dropped, an empty name gives the project its folder's name back, and a name over 64 characters or holding a line break or another control character is refused in place with its reason, nothing sent.
Two projects of one machine whose folders share a name are told apart by their parent folders, as few as make them differ (`projects/hide` and `example/hide`), and every surface that names the project reads that name (`project_settings::tell_apart`); a name the operator gave stays as given and still takes the name, so a folder of that name beside it is told apart, and two projects the operator gave one name keep it.
Another machine's project is told apart by its machine, so it keeps its folder's name.
A device's project is named here, on this core, for its device id and root: the device itself and any other machine that reaches it keep showing the folder's name.
Each change saves immediately through the core's existing state writer, shows pending, saved or failed beside its row, and keeps the last confirmed value until durable acknowledgment.
Closing does not cancel a save, and reopening preserves the failed intent's Retry.
A later window's save does not turn an already completed change back into Pending.
An unavailable device or missing project retains its last observed values read-only, with a retry at that surface; a newer settings version is also read-only with an update reason.

Connections shows the actual GitHub repository or why none was detected, with automatic detection or an explicit owner/repository override, and the existing Auto, GitHub and Local issue choices.
An invalid repository has an inline reason and is not saved.
Changing the connection does not change Git remotes, account login or permissions; provider failures stay with the provider rather than silently switching to Local.
Linear is a disabled Coming soon row.
Previously linked issues and recorded issue, pull-request and session addresses keep their original repository identity, including an unchanged legacy bare issue token.

Working style chooses the initial location for project-scoped New work: an existing checkout or a new worktree.
A new-worktree start asks for its branch and actual base before starting and preserves the task, agent and model on failure.
An explicit checkout, issue or pull-request start, CLI target, resume, wake, fork and running agent keep their existing behavior.
The base branch is also the project's existing Git comparison and merge base; an absent saved branch falls back to an existing branch with a reason.
Plain folders cannot select worktree creation or a Git base.
Check the remote in the background (원격 자동 확인) is on for every Git project, including one whose record predates it; turned off, Hide stops fetching that project and its header detail falls back to the operator's last fetch, and turned on again it fetches within the minute (PRD git-freshness B9).
A plain folder shows it off and unavailable with the existing Git project reason.

Agent accounts (에이전트 계정) lists each agent that has a profile of its own on the project's machine, with `에이전트 기본 따름 · <profile>` and then every profile; with none the group is absent (PRD agent-profiles B15).
A choice saves like the others and applies to every checkout of the project and every worktree Hide makes for it: the start panel preselects that item and `hide agent spawn` starts it, unless one is chosen directly (the start panel's chosen item always is) or a parent of the same kind runs with its own (D-32; PRD agent-profiles-phase2 D-03).
A choice whose profile the machine no longer lists reads as following the agent's default, and deleting a profile takes it out of every project that chose it.

Below the base branch, the Guardrails group (보호) holds four switches, each with one line on what it stops: Guard working folders, Guard the base branch, Block risky Git commands and Guard files (PRD agent-guardrails B1).
Every switch starts off, and a record saved before the group existed reads with all four off (B2, B30).
Guard the base branch shows the checkbox Block agents from merging pull requests and merge requests (에이전트의 PR·MR 머지도 막기) only while it is on (B10), and it stops a merge on GitHub and on GitLab alike ([agent-hooks.md](../agent-hooks.md#project-guardrails)), and Guard files shows its path chips only while it is on: `.env`, `.env.*`, `*.pem`, `*.key` and `~/.ssh/` at first, each with its own remove button, and Add path takes a gitignore-style pattern or a `~/` path (B15, B16).
A path past 32 entries, past 200 characters, already listed or not a valid pattern is not saved, and its reason shows under the field, which keeps what was typed and offers no Try again, since the same path would be refused again; the field stays open until the path is saved, Escape closes it without closing the dialog, and focus returns to Add path after a path is added or removed.
Each change sends the whole set of protections and shows saving, then saved, beside the control that moved; saved appears only once the machine that owns the project has the new policy, so a failed delivery shows failed with Try again and keeps the last confirmed values (B3, B4, B31).
A plain folder keeps the three Git switches off and unavailable with the existing Git project reason, once, and Guard files stays usable; a Git project whose base branch is Automatic with no remote default cannot turn on Guard the base branch and says to choose a base branch first (B17).
When an agent installed on the project's machine is switched off in Hide or has a Hook that is not in place, Codex's untrusted hook included, one line under the group names those agents, says the guardrails do not apply to them and links to Settings > Agents; with every agent covered the line is absent (B25).
A refusal reaches only the agent, as an English reason naming the protection and what to do instead; the operator's screen shows no alert, banner or badge for it (B18), and [agent-hooks.md](../agent-hooks.md#project-guardrails) owns what each protection stops.
The group promises a guardrail, not security (B28).

Memory uses the existing consent and kit; its row shows hook preparation, pending writes and project-scoped failure with Retry, while retaining the confirmed value.
That Retry applies only to enabling or disabling Memory; card actions stay in the Hide AI tool's Memory tab with their existing confirmations.
Memory promotion PR rows retain their original repository-qualified link after Connections changes; checks, status and agent identity join only that exact URL.
A legacy promotion whose original repository cannot be proven shows PR verification unavailable and keeps its PR button disabled.
Turning it off keeps existing cards.
While the dialog is open its project owns the daemon's single Memory read slot, and the tool rail's project is restored when it closes.
Open project Memory is one scoped navigation intent that closes the dialog and opens that project's usable checkout with the right lane on the Hide AI tool's Memory tab; a delayed remote focus changes the lane only on arrival, and refusal leaves the earlier checkout's lane unchanged.
The shell waits for both the target checkout and its Hide AI tool; the core's lane call then brings the lane forward, over the agents in a narrow window.
A newer explicit navigation cancels the delayed Memory choice so its later arrival cannot take the screen back.
Without a usable checkout it gives a local recovery reason.
All pages use the four interface languages, existing settings rows, system controls, dialog keyboard containment and theme tokens.
`web/src/ProjectSettingsSheet.tsx` owns the dialog and `web/src/projectSettings.ts` reads its confirmed scoped choices.
