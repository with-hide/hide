# Settings: general, notifications, skills, missions and Hide AI

- Code: `web/src/settings.ts`, `web/src/settings/ChordButton.tsx`, `web/src/settingsCopy.ts`, `web/src/settings/SettingsCopy.tsx`, `web/src/settings/SignInCommand.tsx`, `web/src/settings/MachineKit.tsx`, `web/src/settings/GeneralTab.tsx`, `web/src/settings/SidebarGroup.tsx`, `web/src/settings/OpeningGroup.tsx`, `web/src/settings/NotificationsTab.tsx`, `web/src/settings/AboutTab.tsx`, `web/src/settings/LabsTab.tsx`, `web/src/settings/AppNotes.tsx`, `web/src/askHotkey.ts`, `web/src/settings/SkillsTab.tsx`, `web/src/settings/HideAiTab.tsx`, `hide-core/src/settings_copy.rs`, `hide-core/src/runtime/settings_copy.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Settings: each machine's install kit

Settings opens as one modal, from ⌘,, the sidebar's gear (the rail's, when the rail holds it; its tooltip says `이 Mac 설정` while a device reached over SSH or WSL alone is in front) and the desktop menu's Settings…; while a paired computer's screen stands in front, ⌘, and the rail's gear alike open that computer's Settings on its screen (B20), and this window's own open once its own tile is in front again, about 880 wide (`--size-settings-sheet-w`) and as wide and tall as the window allows with the window inset (`--size-settings-sheet-window-inset`) clear on every side (PRD settings-left-nav B1, B13).
Its left is a list of pages and its right the chosen page; the list keeps its width (`--size-settings-nav-w`) and its place while only the page scrolls, down to the smallest window, 720×480 (B12, B13).
The title above the list names the computer whose settings these are, as the window names it: `이 Mac 설정` (`이 PC 설정` on Windows) on that machine's own window, and on a screen another machine shows of it the name the showing window calls it by (`window 설정`), which the core's machine group says too; that screen runs inside the other machine's window, so its own system is never read from that window (`settings.titleOf`, `ownMachineName` in `web/src/screenMachine.ts`, operator decision 2026-11-19).
The list reads, top to bottom: the group name `App` with General, Notifications, Usage, Devices and Shortcuts (and Labs last, where the desktop app has something in it, [Labs](#labs)), the group name the core's machine goes by (`This Mac`, as the sidebar calls it, and its name on a window of a machine whose core runs elsewhere, since Hide AI and GitHub are the core's machine's) with Agents, Delegation, Skills & MCP, Hide AI, Mission, Bots, External connections and GitHub, and About followed by Privacy apart at the list's foot (B2).
Its top inset uses `spacing-sm` and group labels use `spacing-xs` above and below, so the additional Usage page fits at 720×480 with the default Interface text without shrinking row targets.
When Interface text makes the list overflow, its grouped pages scroll independently while About and Privacy stay pinned at the foot; every page remains reachable by pointer or keyboard, and scrolling either the list or the page does not move the other.
Each page has its mark and its name, the names are the same in every language, and a group name is a label, never a page.
The chosen page has the selection fill; Up and Down move through the list and show each page as they go, Home and End reach its ends, and Tab leaves the list for the close button (and a remote device's chip before it) and then the page, which takes focus itself with a ring so the keyboard can scroll it before reaching its first control (B3).
A page has its title and no description line (B4); Skills & MCP is the one exception, with one line under its title that its head's controls share (the visual the operator approved on 2026-11-20).
While another machine than the window's is selected, a small device chip beside the page title names it and says that selecting it changes where files, Git and panes run, not where Settings are kept; with This Mac selected the chip is absent and no sentence about ownership is shown, and on a window of a machine whose core runs elsewhere This Mac is that machine and the core's machine has the chip.
Esc and the close button close Settings and leave the screen under it as it was (B14).
Settings › 봇 holds what every Hide bot shares: `봇 사용`, on unless the operator saved it off (PRD external-connections D-42), where tasks run and the conversation cap ([Hide Bot](hide-bot.md#settings)); a link to the Labs page that once held that switch opens 봇 (B43; [Outside connections](external-connections.md#settings--봇)).
Settings opens on General unless the way in names a page: Explorer's and a device row's Add device open Devices with its Add dialog in front, Memory's and Factory's Hide AI links open Hide AI, and the first-run wizard's phone link opens Devices with its phone group in view (B11; operator review 2026-11-23); a link inside a page, such as Mission's `용도별 모델 열기`, moves the open sheet to the page it names the same way, since the page shown is the shell's one `settingsTab` (`web/src/ui.ts`).

### Labs

Settings › 실험실 (`Labs`, the App group's last page) holds features a person turns on themselves before they are everyone's (operator decision, 2026-12-15).
It has one feature now: `Hide & Peek`, one line of what it does that names the chord (`어느 앱에서든 ⇧⌘Space 키를 누르고, 콕 집어서 Hide에게 물어봐요.`), and its switch, off at first ([Ask with a hotkey](ask-hotkey.md#the-switch-and-the-resident-app)).
Under the note stands `키 <chord>` with `기본값으로 복원` beside it (operator-approved mockup, 2026-12-16), the chord ⇧⌘Space (Ctrl+Shift+Space on Windows) until the operator picks another.
The chord is the control Settings › Shortcuts' rows have (`ChordButton`): pressing it, or Enter on it, shows `단축키를 누르세요…` with `Esc를 누르면 그대로예요.` under it, and the next chord goes to the app at once; Escape keeps the old one.
While it records, the app's own chord stands aside, so the current key can be recorded too, and it is taken back however the recording ends ([Ask with a hotkey](ask-hotkey.md#the-switch-and-the-resident-app)).
A chord the rules refuse leaves the old one and says why in the error colour, in Settings › Shortcuts' words (`macOS나 앱 메뉴가 쓰는 단축키예요: ⌘Space`); the rules are in [Ask with a hotkey](ask-hotkey.md#the-switch-and-the-resident-app).
`기본값으로 복원` is dimmed while the chord is the default, and hidden while a chord is being recorded.
The switch and the chord are the desktop app's own (`ask-hotkey.json`, per computer), read, turned and chosen over the bridge (`hideHost.askHotkey`), so they move when the app says so, also when the app menu or the tray turned the switch off.
When another app holds the chord the switch stays off, or a new chord leaves the old one in place, and the row says so in the warning colour (`다른 앱이 ⌃⌥Space 키를 쓰고 있어서 켤 수 없어요. 다른 키를 골라 주세요.`), until a turn on or a chord goes through; macOS refuses no chord, so the line is seen on Windows.
Settings › Shortcuts lists the chord once, as one line `Hide & Peek · 어느 앱에서나 <chord>` under the fixed chords, which goes to this page when pressed; it is not changed there ([navigation.md](navigation.md#every-command)).
While the switch is on and Hide has learned something about an app, one folded line stands under it, `앱별로 알게 된 것 N개`, N being the apps; it opens the plain list of them, the one learned about last first: the app's name, the lines agents left, how many tries did not go through in the background (`뒤에서 안 된 시도 N번`), and `지우기`, with `모두 지우기` at the foot ([What Hide learns about each app](ask-window.md#what-hide-learns-about-each-app)).
What is deleted does not come back, so each delete is pressed twice in place: the first press turns it into `정말 지우기`, and looking elsewhere turns it back.
The list follows what Hide learns while the page is open, and a delete that did not go through says so in the warning colour where it was pressed (`지우지 못했어요. 다시 해 보세요.`).
With nothing learned, or the switch off, there is no such line.
The page is there only in the macOS and Windows desktop app's own window; a browser tab, the phone, Linux and another computer's screen have no Labs page at all, rather than an empty one (`settingsGroups`).

Check: `web/src/settings/LabsTab.test.tsx` (the chord recorded, refused, restored and taken), `web/src/settings/ShortcutsTab.test.tsx` (the Hide & Peek line), `web/src/settings/AppNotes.test.tsx`, `desktop/src/main/ask/hotkey.test.ts` (the switch and the chord kept), `desktop/e2e/ask-labs.spec.ts` (nothing of it in the app before it is turned on or after it is turned off, the registered chord following the one picked on the page, and what was learned about an app deleted from the page).

### Copying settings from the window's computer

On the Settings of another computer this window shows that runs its own Hide (a server), the header carries one button at the right, beside Close, on every page: `<this window's computer>에서 설정 복사` (`Copy settings from <computer>`), named as the server calls that computer (mission-121, mockup v3).
It copies once, from the window's computer onto the server shown; nothing follows afterwards, and each computer's settings change on their own again.
A computer's own window has no button and no sentence about it, and neither does a server screen while either side runs a Hide without the copy (`navigator.peers[].settings_copy` false or absent) or while the window's computer is not connected.
The screen finds its row by the window's computer's key, which the server's daemon sends once as the view opens (the `viewer` frame), and reads the copy from `status.settings_copy[<that key>]`; the core asks, compares, writes and reads what is left, and the screen sends only `settings_copy_ask` and `settings_copy_apply {items}`.

The button asks the window's computer for its settings and opens a dialog titled `<window's computer> 설정을 <server>에 복사` with `체크한 것만 복사해요. <server>의 지금 값은 덮어써요.` under it.
While the settings are on their way it says `<window's computer> 설정을 읽는 중…` alone; if they could not be read, `<window's computer> 설정을 읽지 못했어요.` with Retry, which asks again (why is in the diagnostic log).
The preview lists, in three groups:
1. `그대로 복사돼요`: Appearance (palette, mode, accent by its name, or its stored value when no choice names it, text and terminal sizes, terminal font), Mission, Models by purpose, Hide AI, Sleep after, the issue link and Bots (Hide Bot on or off), each with a checkbox, its name and what lands on the server in a few words (`동시 4개 · 머지까지 · 꼼꼼하게 · 머지되면 워크트리 정리`).
2. `복사하고 <server>에서 마저 해요`: Skills & MCP (`스킬 12개 · MCP 3개`), Agents (which are on) and Profiles (their names), each with its follow-up line in the warning color: a store with an MCP server (`MCP 키 값은 빼고 복사 · <server>에서 다시 넣어요`, the operator's call of 2026-12-01), an agent on there that the server has not installed (`<server>에 설치 안 됨: Grok · 설치한 뒤 켜요`), and profiles with keys (`키 값은 빼고 복사 · <server>에서 다시 넣어요`), since a key's value never leaves its computer.
   Skills & MCP is the window's computer's whole store as one item: a skill from git arrives by its address, which the server installs with its own git and then follows; a folder skill arrives as its files; an MCP server arrives without its key values, and keeps the on and off it had there.
   It reads as the same once the server holds each of those items as a copy would leave it, compared without any key value.
3. `복사하지 않아요`: one line, `에이전트 로그인, GitHub 로그인, 봇, 휴대폰 · 기기 연결, 알림`, and one line why (sign-ins and pairing are each computer's, notifications ring where the operator is). Language and shortcuts already follow the window, so they are not items.

An item the server already has the same is dimmed, says `· 이미 같아요`, cannot be chosen and is left out; the footer says so (`잠들기: 이미 같아서 빠졌어요`, or a count past two), every other item starts chosen, and the primary button counts the chosen ones (`8개 복사`) and is disabled at none.
Copying shows the dialog's result in place of the preview: while the first write runs its title says `<server>에 복사하는 중…` alone, then `<server>에 복사했어요` with one success line (`✓ 7개 복사됨` and the items' names under it) and each failed item on its own line with Retry, which copies that item alone and keeps the result in front with one pending line while it runs.
A failed Skills & MCP names, under it, each item that did not arrive on its own line with the store's own reason (`release-notes · 읽을 수 없어요. 비공개일 수 있어요`, a git skill the server's git could not read, or `설치하기에 너무 커요` past what one copy carries), and the rest of the store counts as copied, said in a last line with its counts (`나머지도 복사했어요 · 스킬 3개 · MCP 2개`); a link that dropped, a window's computer that did not answer in time or no longer lets the server in fails the row as `<server>에 연결이 끊겨서 못 했어요`, and one with no kit to read its store, or a store this build cannot read, with the failed line every item has (the codes are in [ADR 0057](../adr/0057-install-kit.md)), never a row left waiting.
`<server>에서 할 일` follows when the server reads something left to do, each from a fact it already knows and gone once it is done: an agent the copy turned on that reads as signed out, with its definition's sign-in command to run there and Copy; a code host signed out, with its sign-in command and Copy, as the GitHub page shows it; a profile whose keys have no value there, with the keys' names and `프로필 열기`, which closes the dialog and opens that profile's edit dialog on the Agents page; and an MCP server the copy brought whose keys have no value there (`MCP github 키 비어 있음`), with the keys' names and `MCP 열기`, which closes the dialog and opens that server's keys on the server's Skills & MCP page, where its cells say the key has no value until it is typed.
While an agent's sign-in line is shown the result keeps the server's provider probe running, as the Hide AI and Agents pages do, so the line goes once the agent signs in there whichever page is behind the dialog; the page asks for the probe while any part of it reads it and stops only when the last one closes.
A failure the operator cannot act on stays in the diagnostic log; the screen sends no usage event, since the server's core counts the copy.

### General

General has the Appearance group, the Sidebar group (`사이드바`) and, under them, the Opening group (`열기`).
Sidebar (`SidebarGroup`) holds one `Switch` per hideable sidebar section (`바로가기` and `봇`), waiting for a live connection and sending `sidebar_sections_set`; hidden sections are restored here and nowhere else, and `목록` cannot be hidden so it has no switch ([Sidebar](sidebar.md#sidebar-hierarchy)).
Appearance contains Language, Color theme, Mode, Accent, Interface text, Terminal text, Terminal font and `도구 아이콘의 숫자`; Accent shows its swatches and no hex value (PRD settings-left-nav B5; hide-color-theme B1).
Interface text, 11 to 17 pt with 13 the default, sizes every text outside the terminals and the editor's code, the sidebar included.
Text outside the terminals and the editor's code is drawn in faces the app ships, so every system draws the same letters: Inter for Latin, and Pretendard, made to sit beside Inter, for Hangul and for circled numbers and letters (① to ⑳, Ⓐ), which it draws at 125% so the digit inside reads at the smallest size; Inter's own ① is nearly twice the capital height and stops at ⑨.
Kana and Han characters, and any character neither face has, come from the system's own face for the language Language chose, so a Han character takes the form its reader expects.
On macOS that text is drawn with grayscale smoothing, so light text on a dark ground keeps the face's weight; the terminals keep the system's smoothing.
Terminal text, 10 to 24 pt with 14 the default, is every terminal's size; it carries one note that a single pane is sized with Larger text and Smaller text in that pane (⌘= and ⌘- on macOS) and the editor's text with the same keys in a document.
A pane's own size multiplies Terminal text, so moving the slider resizes every terminal and keeps a zoomed pane that much larger than the rest; each terminal takes its new rows and columns at once.
The core keeps both sizes in its ui state, where they survive a reload and a relaunch, and refuses a size outside its range into the diagnostic log, keeping the last one.
`도구 아이콘의 숫자` is a switch, on by default, that shows or hides the gray numbers on the tool rail's Project and Hide AI icons; the core keeps it in its ui state beside the other appearance choices, it waits for a live connection as Language does, and the icons' hints and accessible descriptions say the counts either way.
Terminal font is a text field for the name of an installed font, empty by default with `Default monospace` as its placeholder; leaving the field or pressing Enter sends it, Escape puts the stored name back, and the core keeps it in its ui state beside the sizes, refusing a name that is untrimmed, longer than 128 characters or holds a control character into the diagnostic log.
Every terminal draws in that font first, then in the default monospace font, and its note says that Nerd Font icons are fitted to the font's cells; a name this machine does not have turns the note into a warning that terminals use the default font.
Whatever the font, Nerd Font icons come from the bundled Symbols Nerd Font Mono shrunk to one cell, and a chosen font that has its own icons keeps them.
Korean, Japanese and Chinese text is drawn by the system's fallback at the terminal's own size, not enlarged to fill its two cells: filling them left too little room between rows to read.
Color theme chooses the palette every window draws in, Hide or Neutral, as a segmented toggle like Mode's, each name led by a small swatch of its brand color, the same in Light and Dark (Hide the owl mark's blue-grey, Neutral a grey), and no color code; it waits for a live connection, as Language does.
Hide is the landing page's Owl Field palette and the default, including for an install that never chose; Neutral is the grey chrome.
Both have their own sixteen terminal colors, each readable at 4.5:1 on its background, and the choice changes the sidebar, tabs, pane headers, terminals, editors, sheets and popovers at once, keeping a terminal's content, scroll position, half-typed line and selection.
Status colors, the accent choices and what uses them, the destructive color, and the diff, PR and file icon colors are the same in both.
The status marks' colours (the turn's warning dot, the working grey, the green and the plain dot) are the same in both, while quiet text beside them, such as a read request line, follows the palette's `--subtle-foreground`; a quiet row's faint ring follows the palette's `--muted-foreground`.
Mode is the former Theme row unchanged: System, Light or Dark, each color theme having both.
The choice is the core's, one for every window attached to it, and survives a restart of the app or of hided; the first paint, the desktop window before the page draws and the host status page are Hide Dark, and a paired phone draws the operator's color theme in its own light or dark.
A stored value this build does not know opens Hide with only the `ui_state.color_theme_unknown` diagnostic.
Opening has one row, `링크를 클릭하면` (`When you click a link`), a segmented toggle of `Hide에서` (`In Hide`), the default, and `기본 브라우저` (`Default browser`), with the note `⌘-클릭은 반대로 열려요` naming this system's key (Ctrl off macOS); it waits for a live connection, as Language does (operator decision 2026-12-04).
It decides where a plain click on a web address opens, in a terminal, a conversation, a bot thread, an issue or a mission's report alike, and the modifier always opens it the other way; a file, an HTML file and a folder open in Hide whatever it says, and a choice that names where it opens (a link menu's Open in Hide or Open in default browser, a help link, ⌘-click on a pull request's mark) keeps its word ([terminal.md](terminal.md), Terminal links).
The choice is the core's (`ui_state.link_open`, set by `link_open_set`), one for every window attached to it, and survives a restart; a stored value this build does not know opens Hide with only the `ui_state.link_open_unknown` diagnostic, and the phone, which has no browser display, ignores it.

### Privacy

Privacy is the last Settings tab and holds Send usage statistics, enabled by default and disabled while disconnected.
Its short note says that counts of connections, agent and mission starts, device and phone connections and practice chapters are collected with the app version and operating system, and that conversations and code are not sent.
The core persists the choice, shares it between windows and preserves it against stale generic UI saves.
Turning it off discards waiting events and prevents new ones; a request already in flight may finish, and turning it back on never replays disabled events.
Product analytics has no autocapture, session recording, person profiles or location enrichment; [the architecture contract](../ARCHITECTURE.md#product-usage-statistics) owns the PostHog US destination, exact wire fields and worker limits.

### Notifications

Notifications holds every notification Hide sends, in two groups (PRD settings-left-nav B6).
The first, named for this machine and only in the desktop app, has one switch in the existing row group, `Notify me when an agent needs me`, for 내 차례; a finished turn is never a notice, so there is no Done switch (operator decision 2026-12-03, mission-126), and a saved Done choice from before is dropped as the file loads.
It defaults off before the wizard's choice; the wizard turns it on, and `Not now` leaves it off.
Each toggle sends one event and persists through the core's existing UI-state writer; a repeated choice publishes nothing and a stale generic UI save cannot replace it.
While the switch is on, the group shows what macOS allows with `Open System Settings` when it blocks Hide or `Send a test` when it allows, or a `Test notification` row on Windows and Linux.
The note says notices come only for what is in 내 차례, only while no Hide window is in front, several at once as one, and that the app icon shows the 내 차례 number (First run above).
A notice goes to one place (PRD device-connect-iroh D-60, B59): this computer's windows get a new one only while the computer is in use, by the same rule, and a computer that is on and not in use gets none, so the same question never rings here and on a phone.
A line rings where the operator is when it rings: one rung on this computer never reaches the phone when the operator steps away, and only lines that ring after that go to the phone; a line that rang while no one was at the computer is not announced again when someone returns.
Between paired computers the same rule picks one of them (B59, B71): work of a machine no one is at rings on the computer in use that may open that machine, the one used last when there are several, worded as that computer's own notices are, and a click opens that agent as pressing its row in the sidebar lists does: that machine's screen comes forward with the agent's pane chosen, as an SSH device's agent opens on its pane, and in a window that draws no other computer's screen (a browser tab, an older desktop app) it selects that machine's tile (`openComputerAgent` in `web/src/actions.ts`).
That machine's mission, automation, Hide Bot question or several lines at once open the same way on its screen, as their own click opens them there: the mission, the automation, the thread to reply in, or 내 차례 (`openComputerLine`, the screen's `open` work), and its tile where no screen of it can be drawn.
A computer that does not show it within 5 s is passed over for the next one, and the phone of the work's machine rings when no computer showed it; when the operator has seen the work, the notice is taken back wherever it was shown.
A row that arrived from another machine never rings on its own.
The second, Phone, has one switch, `컴퓨터를 쓰는 동안 폰 알림 쉬기`, on by default.
Its two description lines are `컴퓨터를 쓰고 있으면 폰으로 알림을 보내지 않아요. 10분 넘게 자리를 비우거나 화면이 잠기면 폰으로 보내요.` and `알림을 받을지는 폰 앱의 설정에서 정해요.`
On rests phone pushes only while an attached desktop host reports keyboard or mouse input anywhere on the system within ten minutes, unlocked and awake, at least one attached desktop window has Needs You notifications enabled (`app_closed`), and no later admitted phone action has taken over.
The most recently used device wins: a written reply or key from any phone (including a connected device's pane), an answer, approval or wake admitted for dispatch, or a successful start permits subsequent new phone notifications.
A new authenticated, well-formed answer, approval or wake counts as phone use even when the core refuses its meaning, such as an old mission question key, a stale Done or wake, or a refused merge; this does not make that action succeed.
Reading or opening the app, authentication or format refusals and duplicate request IDs do not count.
Computer input reported after a pause of at least five seconds, or a return to in use, rests phone pushes again; continuous typing adds no reports to the existing one-second poll.
Within one second the computer wins; when typing continuously while also using the phone, the phone stays in charge until the next pause and resumed input.
This memory is lost on daemon restart and does not change the switch's wording; where two computers that each run Hide can connect, this computer's windows get no new notice while the phone is in charge.
Ten minutes without input, locking or suspending the computer, closing the last desktop window, or disabling Needs You notifications in every attached window permits phone pushes.
A root with no eligible pending notice sends no phone notification for a wait that begins while phone pushes rest, even when resting ends before its settle window closes.
It remains in the phone app's list and badge count; only a new wait or declaration after resting ends can notify, after the existing settle window.
A candidate first observed while delivery is allowed uses the routing state at the end of that window, including a device change during it.
A root that no longer waits sends nothing, and turning the pause switch off does not replay discarded notices.
Within an existing SETTLE window the lead accepts one notice for a root that still waits even if its original A resolved and only rested B remains, and wording may use the current representative subject instead of A (the same class as hide-private#873).
Off always permits pushes (`always`), subject to the phone’s own receiving choice and viewing suppression.
A saved old `off` becomes `app_closed`; whether a phone receives notifications belongs to that phone’s Settings.

### Usage settings

Usage follows Notifications in the App group, with a gauge mark and the localized Usage title.
The page walks the shared adapter declaration so all eight agents appear even before a read.
An agent with limit support has one card: its mark and name with Hide, then a row for each declared account window with its current value and a pin switch.
A window the account reports as not offered has no row or switch.
A window that could not be read keeps its row with `Unavailable`: a pin already on it can be switched off, and with no pin its switch is disabled.
When a fresh reading marks a window not offered, the core removes its saved pin so an invisible row cannot hold a chip slot; an unreadable window and loading, failed and retained readings preserve choices, and an unreadable window takes no new pin.
The initial choices are the weekly window for Claude and Codex; the core stores the choices for every connected window and retains them across restart.
At three pins, an unselected switch is disabled with “The sidebar shows at most three chips. Switch one off to pick this one.” beneath that row; removing a pin enables it again.
Every window switch stays in one right-aligned column beside the first line of its label; a long value wraps below the label, including unavailable and refused-fourth-pin rows.
Hide folds the card to its header, Hidden and Show, preserves the pins, and removes the agent from chips and the popover.
The three agents without supported limits appear in No limit reading with a reason from the adapter declaration, without Hide or switches.
Grok's weekly reader is not built, Pi and omp count toward their signed-in account.
The page reuses the settings group, row and switch parts; loading is an ellipsis and a missing reading is Unavailable, never an invented zero.

### GitHub settings

GitHub is the GitHub row: its description, whether `gh` is signed in, and Check again, which asks the core to read GitHub again for the registered projects (PRD settings-left-nav B8).
The core reads GitHub with its own machine's `gh`, so in a window on another machine a signed-out `gh` is named on the core's machine ("Not signed in to gh on Mac mini") with the command that fixes it there (Run on Mac mini, `gh auth login`, with Copy) in place of `gh`'s own reason; the same holds on the core's screen shown in another computer's window, whose operator sits there; in the core's own window the row says it plainly ("Not signed in to gh") with the same command under Run in a terminal (PRD core-host-node-move B15, B1).
`gh`'s own reason stays in the core's log on every machine; a missing `gh` has no one command that installs it on every system, so its row names the state only, and so does a `gh` older than Hide's commands need (`gh가 오래됐어요. 업데이트하세요`), which the PR list and the phone's PR screen say in the same words.
Hide has no GitHub sign-in of its own, so there is no connect or reconnect action beyond that read.

### About

About shows the `hide` version.
A closed Details disclosure holds the rest: the process, lifetime, state file, page connection, the terminal engine's state and message, the environment rows, the recent diagnostics and Copy diagnostics (PRD settings-left-nav B9).

In the desktop app, an Updates row and a preview switch sit under the `hide` version (web owner `AboutTab.tsx`, `web/src/updates.ts`; host owner `desktop/src/main/updater.ts`; PRD auto-update D-20 to D-22, B25 to B28):

| State | The row says | Action |
| --- | --- | --- |
| Up to date | `Up to date · checked <how long ago>`, which moves with the clock while About is open, or `Not checked yet` | `Check now` |
| Looking | `Checking…` | none |
| Downloading | `Downloading <version> · <percent>` | none |
| Ready | `<version> ready · installs when you quit`, or on Linux `<version> ready · restart to install` | `Restart now` |
| Failed | `Couldn't check for updates` or `Couldn't update`, with the reason in the app's log | `Check again` |
| Off | `Updates are off in development builds`, or on macOS `Move hide to Applications to get updates` for an app on the disk image or in a folder it cannot write | none |

The updater also looks when a window of the app takes the keyboard an hour or more after its last look, so an app left open does not keep an update a later release has passed.
On macOS and Windows, closing the last window while an update is ready quits the app, which installs it; the core and its agents keep running. A Linux package installs only through Restart, which asks for a password.
A ready update stays ready while a later check looks; a newer release that check finds is downloaded in its place, so the row shows that download, the ↑ button, the dot and Help's update leave meanwhile, and they return with the newer version once it is ready, with its card opening once, since the updater keeps one pending update.
`Get preview versions (rc)`, with a note that turning it off never goes back to a lower version, is off at first, kept in the desktop profile, and cannot be turned while updates are off.
`Check for updates…` in the app menu (macOS) or the Help menu (Windows, Linux) opens About and looks at once.
A browser tab and the phone show neither row.
Under them, in every window of a computer whose Hide is not built from source, `앞으로 자동으로 맞추기` (`Keep matched to the computers that open this one`) is a switch with the note `이 컴퓨터를 여는 컴퓨터가 더 새 버전이면, 이 컴퓨터도 바로 그 버전으로 업데이트해요.`: this computer's own choice, kept by its daemon in its peers folder and read from its core (`navigator.own_updates`), which a computer that opens this one turns on or off here too, through the rail's gear on this computer's screen, as from the update box of its own `?` Help ([A paired computer on an older Hide](devices/rail.md#a-paired-computer-on-an-older-hide), operator decision 2026-12-08, issue 3786).

### Models by purpose

`용도별 모델` (`Models by purpose`) follows `에이전트` in the machine group.
It opens with `Desk, 미션, 에이전트가 다른 에이전트에게 일을 맡길 때 이 목록을 참고해요.` and holds one group, `일 맡길 에이전트와 모델`: the agent items the operator wants work handed to, at most 16 (kept as `conductor_settings.candidates`): each row's agent item, its model from that item's own list (the start panel's line to type a name in, kept once it closes, when there is no list to read; the default marked as in the [Start panel](start-usage.md#start-panel)), its effort automatic or fixed, and what it is for; an agent this machine has not installed is dimmed with `설치 안 됨`.
The agent cell is the start panel's item list for this machine, named the same way (PRD agent-profiles-phase2 D-01, D-06, B7): every agent Hide starts, its built-in item first and then the profiles this machine lists for it (`Claude Code`, `Claude Code · work`, `Claude Code · opengateway`), so the same agent can take several rows that differ by item; with no profile on the machine the cell names the agents as before (B1).
Picking another item clears the row's model and effort, which were the other item's; the built-in item is kept as a row was before profiles, so an older row reads as the agent's built-in item (B14).
The model cell lists the picked item's models by the names its agent shows (a gateway profile's `deepseek` or `glm` names), and the agent's own list where the profile's could not be read (B8, B9).
A row whose profile this machine no longer lists is dimmed as `Claude Code · 없는 프로필` with `프로필이 지워졌어요` in place of its other cells and its item is in no list to pick again; picking another item mends the row, and nothing removes it by itself (B15).
Profiles are managed in Settings › Agents, in the agent rows: the cell has no profile control of its own (B24).
The list is a reference, not a limit: an agent reads it as `candidates` in `hide agent catalog` and takes the row whose purpose fits the work unless the operator named one, and Hide refuses no plan and no spawn for being outside it ([delivery.md: Missions](../delivery.md#missions)).
Desk's agent menu does not draw the list; Desk's agent reads it when it starts a session.
The group's footer reads `비워 두면 설치된 에이전트 중에서 알아서 골라요.`
A row's purpose is a text field with a menu beside it of the wording Hide suggests (`범용`, `어려운 작업`, `간단한 작업`, `리뷰·검증 전용`); a pick fills the field with that text, which stays free text the operator can write over, and the core keeps the text only: no role is stored, and a mission reads the text as it always has.

### Skills & MCP

Skills & MCP is a page of Settings' machine group, after Agents, and shows one machine's store of skills and MCP servers at a time (PRD skill-mcp-manager; layout C, then the visual the operator approved on 2026-11-20).
Under the page title one muted line says what the page is for (`Add once, for every agent on <machine>`), and at its right stand `n updates` while a check found newer versions, the machine picker when Hide knows more than one machine, and the primary Add; a store reaches another computer only as an item of the settings copy above.
Each kind is one table, with no other view and no box: its small uppercase title and count head the name column, hairlines separate the rows, and spacing separates the sections.
Each cell column is headed by its agent's logo alone (`AgentMark`, on its plate where the logo manifest says), named in its hint; a skill row has one cell per skill folder (Claude, Shared, Antigravity), and Shared's head is the overlapped logos of the installed agents that read that folder (Codex, Grok, Pi, omp) with `Shared` under them, whose hint names them and says that Grok and omp read the Claude folder as well; when only one installed agent reads it, the head is that agent's logo alone.
An MCP row has one cell per agent, since each agent keeps its own MCP file.
Only agents installed and switched on in Settings › Agents have a cell.
Above the tables, `Hide 스킬` (`Hide skills`) lists the three skills Hide installs for every agent that is on (`hide`, `hide-mission`, `hide-issue`), each with its mark, what it is for and the help it points at; they are the kit's own, come and go with each agent's switch in Settings › Agents, and have no remove or switch here, so the group's note says they cannot be removed.
A row is a 32-pixel icon tile, the name, the short version as a small pill (the tag, else the commit's first seven characters, `folder`, `remote` or `npm latest`) with a dot when a newer version was found (B36), and one muted line under the name: the item's description, else what names it without a path (a server's package, image or host, a skill's repository or folder name); where it comes from is shown only when the row unfolds.
A GitHub skill's tile is its owner's picture as the store keeps it, never loaded from the web by the screen ([ARCHITECTURE.md](../ARCHITECTURE.md), the store), and the GitHub mark until one is kept; another git host, a folder, a package and a remote server have their own marks.
A cell shows its state and nothing else, and is no switch: ✓ in a soft lime circle for applied, a faint hollow ring for off, — for not supported (its hint says by which agent), ! in a soft red circle for failed, and a hand in a soft amber circle for a copy of the same name Hide did not write; a cell on that an agent session started before still runs without says `From new sessions` in its hint.
A legend under the tables names the marks and says that a logo's hint names its agent.
Each row has one switch at its end, which turns the item on or off for every agent; the switch column has one width in both tables, so they end at the same edge; a row on somewhere but not everywhere draws its switch on, and pressing it turns the item on everywhere (D-40).
`hide skill off <name> --kind <kind>` can still leave a row partly on, which its cells show.
A press anywhere on a row but its switch unfolds it below itself, and a second press folds it; the unfolded band is indented under the name, with one column of labels: a skill's source (a path with home as `~`, its front shortened before the last name and the whole path in its hint, and `using the last copy` when a followed folder is gone) and its file count; a server's command or address and its keys as `NAME ••••••` with Change, which opens a dialog that takes new values and never shows the old ones; for a row partly on, which agents it is off for and that the switch turns it on for all.
Then `Problem`, one line for each cell that needs a press: the agent's logo, its name and a few words for the kind of failure (`The config file is not valid, so Hide left it as it was`, `Hide could not change it`, `Not in place yet`) with the file, and Retry, the kit's own sentence going to the diagnostic log; or a copy Hide did not write with Take over, which makes that copy the item once its confirm is applied.
Then one row of quiet buttons: `Update` when a newer version was found, `Show files`, `Open folder` or `Open source`, and Delete.
Delete goes on a second press, the first turning it into `Confirm delete` in red in place and a press elsewhere putting it back; it takes the item out of every agent at once and leaves a notice with Undo, which brings it back whole; the undo list under the tables, folded behind its count, keeps the newest twenty, and bringing back a name the store holds again says it cannot come back while an item of that name is in the list.
A delete whose agent-file cleanup fails keeps the row switched off with the failed cell and the refusal, so the operator can repair the file and delete again; it offers no Undo for an item that has not left the list.
`Only in agents` lists, in the same row style, what agents hold that Hide did not write, each with `Apply to all`, or a choice of whose copy when the copies differ.
Apply to all and Take over first show what comes in, in the install confirm's style (B20): a skill's copy is read like a folder added, with its source, skill name and description, and the agents it goes to; a server's is shown as MCP 추가's confirm shows one (B9), with the command and arguments or the address, its keys' names and never a value, and the agents it goes to, all read from that copy's own place, not from the store's server of the same name.
A server Hide cannot read says so and offers no Apply; Cancel takes nothing in, and only Apply does.
If the chosen copy changes after the confirm was read, Apply refuses it without replacing the stored item or changing agent settings; close and reopen to confirm the new copy.
The confirm shows the reading its own request made: another pane reading the same or another source at the same time never changes what it shows.
Add takes a GitHub address, a git URL or a folder, reads it, and opens one confirmation with Source, Skills (names and descriptions), and Agents; several skills are a checkbox list with available skills checked by default, one skill has no checkbox, and Install N skills follows the checked count and is disabled at zero, with no separate selection step; anything else is read as an MCP paste (a command, an address or a README's JSON), whose fields the operator checks, the command and each of its arguments a field of its own as the paste was read, so an argument with a space in it stays one, and whose key values are typed into hidden fields on this screen only.
A paste that yields no server opens these same fields empty for manual input (B8).
An update opens with the old and new version and the commits' subjects, and takes nothing until confirmed; `n updates` walks every item a check found newer and checks again as it opens; opening the page also checks every git item once, even while no update is known.
An agent's `hide skill add`, `hide skill update`, `hide mcp add` or `hide mcp edit` stands as that agent's person's turn, `Install confirm · <name>` ([status-model.md](../status-model.md#a-persons-turn-an-agent-declares)), and 확인하기 opens this page on that machine with the same confirm, whose Install or Cancel the command waits for; the page also lists the confirms waiting on it at its head.
Each such confirm also stands in the window's lower right corner as an important notice with its line (`스킬 설치 요청: <name>`) and 확인하기, which opens the same confirm and takes the notice away; the notice stays until the confirm is answered or gone, so an operator who is in another screen is not left to find it in 내 차례 (`web/src/storeAskNotice.ts`).
Before the machine's first report the page shows three quiet rows, and a machine with nothing yet says `Nothing on <machine> yet` with Add.
A machine that is not connected shows its last tables dimmed with no control and one line saying so; a store whose MCP keys' secret was lost keeps its last tables read only, says that nothing can change and links the start-over by hand ([agent-hooks.md](../agent-hooks.md#when-the-mcp-keys-secret-is-lost)).
Test owners: `web/e2e/skills-mcp.spec.ts`, `web/e2e/skills-mcp-cli.spec.ts`, `web/src/settings/SkillsTab.test.tsx`, `web/src/settings/skillsMcp.test.ts` and `hide-kit/src/store/avatar.rs`.

### Mission

Settings › Mission (`미션`; the tab was named Conductor until the skill and the map became hide-mission), in the machine group after Hide AI, keeps what a Conductor plans with on this machine (PRD software-factory-conductor D-31, B48, B49).
The page's words call the agent that runs a mission the mission (`미션이 알아서 골라요`, `미션이 하는 일`) and never Conductor, a name it does not introduce; it says `워크트리` and `브랜치` for what the cleanup removes and keeps, `검증` for the section's review and run check (`리뷰`, `실행 확인`), and `생각 깊이` for a model's effort, as Desk's agent bar does.
`동시 실행 상한` is how many agents one mission runs at once, reviewers and verifiers included and the Conductor not counted, from 1 to 16; `기본 범위` is how far a mission goes when the operator does not say, up to ready pull requests or through the merge.
`머지되면 워크트리 정리` (Clean up a worktree once merged), right under them and on by default, is a switch with one line under it: `작업이 도착 브랜치에 머지되면 그 워크트리와 빌드 캐시를 지워요. 브랜치는 남기고, 고치던 파일이 남아 있거나 쓰는 중이면 그대로 둬요.`
On, a done node whose pull request GitHub reports merged, or a done `direct` change whose branch Hide read in the mission's destination, has that branch's worktree removed with its build cache when its tree is clean and no agent pane or running program is in it, the branch always kept; a worktree that holds changes or is in use stays, is named in the diagnostic log and stays in the project's disk cleanup (`머지됨 N → 정리`), and nothing is removed while GitHub's answer is missing ([hide-private missions.md: What Hide settles in a mission by itself](../delivery.md#missions)).
Off, missions delete nothing. Unlike the values below, the switch applies to every mission at once, a running or closed one included.
`일 맡길 에이전트와 모델` is one row with a link, `용도별 모델 열기 · N개`, that opens Settings › 용도별 모델 ([Models by purpose](#models-by-purpose)), where the list the Conductor chooses workers and checkers by is kept; this page has no table of its own.
`검증` holds one control, and the checkers are chosen by the same list.
`검증 강도` is a new mission's verification strength, `빠르게`, `보통` (the default) or `꼼꼼하게`, one segmented choice with what it has the Conductor do, how often a node is reviewed again and the work it suits under it, as `hide mission help` states the rules.
The page has no switch for which kind of agent checks: the Conductor always prefers a checker of a different kind of agent than the node's worker when the list has one, by `hide mission help`; a setting kept with the switch that once chose it reads without it.
It is only the default: the Conductor proposes each mission's strength in its plan and changes it when the operator says so, before or during the mission, and the map's head shows it ([A mission's map](overview.md#tasks-card-tabs-and-the-pr-list)).
A setting kept before strength (the review and verify defaults) reads as `보통`.
Every edit sends only the field it changes and the core checks the result; a refusal shows inline, and a mission already created keeps the cap, scope and strength it was created with.

### Hide AI

Settings > Hide AI is the agent Hide runs behind the scenes (labels, worktree names, Project Memory analysis), separate from the agents the operator runs (PRD settings-cleanup D-14 to D-18, B33 to B47).
Every value is the core's `status.background_ai`; the tab sends `ai_settings` events, one per intent, and an edit is pending until the snapshot carries it, so a choice the core refused simply returns to what the snapshot says.

- **Use Hide AI** is a switch on its own at the top.
  Off, Hide makes no model call: agent titles show each session's own text, worktree names are typed, and Project Memory analysis waits while saved Memory search keeps working.
  Everything below it dims and is out of reach (`inert`), and the stored values stay as they were, so turning it on resumes with them.
- **Memory** stands under it in the same group: Memory for every project, on unless the operator turned it off (operator decision 2026-12-29).
  A project's or a bot's own switch turns off that one alone; while this one is off no conversation is read, no card is given or found, and those switches are held off and say where.
  Until the operator answered once, a corner notice and the Hide AI tool, in place of its tabs, say what Memory sends and to which logins, with `알겠어요` and `끄기`; one answer, or a press on this switch, settles both, and nothing turns on before it.
- **Runs on** has an Agent select and a Model select.
  The Model select of an agent that is asked by name starts with `알아서`, which is what it shows until a model is picked: Hide asks each piece of work of the model that fits it, under one line saying so.
  The Agent select lists agent items, named as the start panel names them (PRD agent-profiles-phase2 D-01, D-06, B16): each agent's built-in item, then the profiles its machine lists for it (`Claude Code`, `Claude Code · work`, `Claude Code · opengateway`); with no profile anywhere it names the agents alone, as before (B1).
  It lists only items the core would accept (`selectable`: installed, signed in as that item's account, a Hide AI backend, a call that cannot change files) with each official mark, a profile item's wearing its profile badge as in the start menu (`AgentMark`), and the chosen item stays in it with its state even when it has a problem; the same row shows its state as symbol and words (Signed in, Not signed in, Out of usage until 3:10 PM).
  A chosen item whose profile its machine no longer lists stays as `Claude Code · 없는 프로필`, which cannot be chosen again, with no state of its own; Hide AI passes over it, and nothing removes it but the operator (B21).
  An agent signed in on a connected device is listed beside this machine's as its name and the device's, such as `Claude Code · WSL Ubuntu`, and choosing it runs Hide AI there on the device's own login (PRD wsl-device B11, B12).
  A first run takes an agent signed in on the core's machine before a device's, and a choice the operator made never moves on its own, not even when the same agent signs in here later.
  While the chosen device is not connected its row reads Unavailable, nothing wakes the device for Hide AI, and its work resumes once the device is back (B13); it cannot be chosen again until then.
  The Model select lists what the item reported, by the names its agent shows (a gateway profile's `glm-4.6`), each once, the item's default wearing the start menus' dot ([Start panel](start-usage.md#start-panel)) and checked while none is stored, and a press on it storing none where the agent can be asked without a model, and a marker "Fixed list" when an older peer reports that catalog form; a profile whose list could not be read offers its agent's list (B9); the stored model is always offered, and a list that failed to load leaves it in place with one line.
- **Details** folds what is looked at now and then, closed whenever the tab is drawn (operator decision 2026-12-29): who answers in Runs on's place, the usage limit, Agent summaries and Worktree names, each described below.
  Its one line says who stands in first, when anyone does, and the limit ("If it can't answer: Codex · Up to 90% of a week").
- **If <Runs on> can't answer** lists the items the operator added, in the order added, each with a number, its mark and state, its own model select and a remove ×; there is no switch and no reordering, so an empty list is no fallback and a different order is a remove and an add.
  Another item of the Runs on agent may be one, such as `Claude Code · opengateway` under `Claude Code · work` (B16); an entry whose profile is gone is dimmed as `Claude Code · 없는 프로필` with its model disabled, and keeps its remove ×.
  `+ Add agent` opens a menu of selectable items not yet used; installed agents Hide AI cannot use yet are listed under "Hide AI can't use these yet", dimmed, each with its reason (not signed in, can't guarantee it only reads, not supported yet), and an agent that is not installed is not listed.
  Its note explains that exceeding the configured usage threshold, signing out, exhausting provider usage or provider unavailability tries the next listed agent.
  Only an empty list adds that Hide AI waits for Runs on to become available again.
  With nothing to offer the button is disabled.
  Choosing a listed agent as Runs on takes it off the list.
- **Usage limit** (PRD hide-ai-usage-limit D-01 to D-09) is one select of 80%, 90%, 95% or No limit under the fallback list, 90% by default and for an install that never chose; a stored percent that is none of them is still shown.
  One value covers every agent: the row says "Up to 90% of each agent's week" and a note says that past it Hide AI moves to the next agent in the list while work the operator starts (worktree names, issue review) still runs.
  The select shows the core's value, so a choice stays as it was until the core accepts it.
  The Runs on and fallback rows add the week to the state when the weekly usage read gave a figure ("Signed in · 86% this week"), and an agent at or past the limit reads "Past your limit · 93% this week · resets Mon 9:00"; an agent with no figure shows none and is never held back, and the Add agent menu shows the state alone.
- While another item answers, one line under Runs on reads "Using Codex · Claude Code is out of usage until 3:10 PM" (or "is past your 90% limit until Mon 9:00"), naming both items by their names, "Using Claude Code · opengateway · Claude Code · work is signed out", or the gone item itself, "· Claude Code · 없는 프로필" (PRD agent-profiles-phase2 B18), and disappears when Runs on answers again.
  With the list empty and Runs on unable to answer, the Agent row says why and that Hide AI is paused; with every listed agent past the limit it reads "Hide AI is paused · every agent is past your 90% limit this week", agent labels already made stay as they are while no new one is made (a turn that ends meanwhile shows its session's own text) and Memory analysis waits, and both resume on their own when the limit is raised or the week turns; nothing else on screen changes, and a failure the operator cannot act on stays in the diagnostic log.
- With no agent signed in, one line says "Sign in to <first agent that is on> to use Hide AI" (or to turn an agent on in Agents when none is); it appears only after every agent has been probed, and Hide's other features keep working without AI.
  Under it, the agent's own sign-in command from its definition (`[sign_in]`) stands with Copy, after `Run in a terminal` (or `Run on <core's machine>` from a window on another machine, or on this machine's screen shown in another computer's window, where the operator sits at that computer), as the GitHub page shows `gh auth login`; an agent whose definition declares none keeps the line alone.
- Hide AI runs the core machine's agents unless the operator chose a device's, so in a window on another machine, and on the core's screen shown in another computer's window, every sign-in state and line above names the core's machine ("Not signed in on Mac mini", "Claude Code is signed out on Mac mini", "Sign in to Codex on Mac mini to use Hide AI"); the agents have no one sign-in command, so the fix is the machine in words, as the move's Hide AI check says it; on the core's own machine nothing names a machine, and a device's agent is already named with its device (PRD core-host-node-move B15, B1).
- Under the limit stand Agent summaries (the `agent_summary` switch of `ai_settings`: off, no agent label is asked for, the one being made is dropped, and every surface names each agent by its session's own title or its provider with no AI line or written question; on again, the kept labels return at once and each pane's current turn is asked for) and Worktree names (the same `issue_settings` value the Issues tab held).

### Copying this computer's settings onto a server

The Settings of a computer that runs its own Hide (a server), shown in the window of the computer that opens it, can take that window's computer's settings once; nothing follows them afterwards (mission-121).
The server's core asks the opening computer's core for them on the two cores' stream ([ADR 0041](../adr/0041-peer-connection.md#the-two-cores-stream)), and only a view the opening computer seats sends the ask (`settings_copy_ask`): the server's own window, a phone and a tool send none, and the view learns which machine it shows from its one `viewer` frame.
The copy is offered only while that computer is connected, opens the server, and both builds named `settings_copy` in their hello (`navigator.peers[].settings_copy`); an older Hide on either side is offered nothing and the screen says no new sentence.
What is copied as it is: Appearance (palette, mode, accent, interface and terminal text, terminal font, the tool-icon numbers switch), Mission (how many at once, the default scope, clean up once merged, verification strength), Models by purpose, Hide AI (on or off, the item it runs on with its model, and the fallback list, every item run on the server itself), Sleep after, Link the issue in pull requests and Bots (Hide Bot on or off).
What is copied and finished on the server: which installed agents are on, and each agent profile by its agent and name with its program and its variables' names, never a value, written through the server's node as `hide agent profile` writes them; a folder under the copied computer's home is written `~/…` by the rule every path between machines follows (`hide_platform::path::wire_relative`), so it names the same place under the server's, and a folder anywhere else crosses as it is, which the server's node makes there or refuses (a path that is not absolute there, such as a Windows folder on a Mac), failing the profiles item.
Never copied: any sign-in (an agent's, GitHub's), bots, phone and device pairing, notifications, the interface language and shortcuts.
The preview (`status.settings_copy[<key>]`, `offered`) lists each item the other computer said with `same` when the server already has it so, which the screen dims, and an agent on there that the server has not installed is named under `not_installed`.
The server reads the answer one item at a time: an item, or a value inside one, that a later build added and this one does not read, or one past what a copy may carry (a variable name holding `=`), is left out of the preview and logged, and the other items are still offered.
Each chosen item is written by the method its own Settings page's event uses (`settings_copy_apply`), Appearance by the one setter every Appearance control's event calls, so each keeps its own checks; an item its owner refuses ends `failed` alone, the others are still written, choosing it again tries again, and why is in the log, not on the screen.
An item ends `copied` when it reads afterwards as the other computer has it; the agents' switches are queued with the server's kit, which finishes them.
After a copy the server lists what is left to do there, each from a fact it already reads, and a fact it does not read lists nothing: a copied agent it reads as signed out, with the line its definition names to sign in (`[sign_in] run`, `contracts/agent-adapters.json`); a copied profile's variable with no value there; and a code host one of its checkouts reads as signed out, with that host's sign-in command.
Each line goes once its fact reads otherwise, and only as that fact is read again: the server reads the agents' sign-ins once right after the copy and then only while its Settings shows the agents, as it always does, and a code host's sign-in when its GitHub page checks again.
One usage event counts a copy that was applied, `hide_settings_copied` with how many items were copied and how many failed, and nothing of what they were.
