# Terminal lines, links and image attachments

- Code: `web/src/terminals.ts`, `web/src/PaneView.tsx` (the card of a terminal that could not be restored), `web/src/lastScreens.ts`, `web/src/composedText.ts`, `web/src/inputMethodEdits.ts`, `web/src/terminalBellLines.ts`, `web/src/terminalLinks.ts`, `web/src/terminalLinkProvider.ts`, `web/src/projectPaths.ts`, `web/src/linkOpen.ts`, `web/src/attachments.ts`, `hide-core/src/runtime/attachments.rs`, `hide-host/src/attachments.rs`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

### Input while a device is offline

The existing device-canvas band (`panes.workspace.stale`) and offline pane mark explain the disconnected situation once.
The band says “{{device}} is not connected. Showing the last state it reported; nothing is sent until it reconnects.” in English and “{{device}}에 연결되어 있지 않아요. 마지막으로 받은 상태를 보여 주고 있고, 다시 연결될 때까지 아무것도 보내지 않아요.” in Korean.
A pane already shown as offline accepts no new key, text paste, clipboard or file drop at the page, before reading or staging files, so those actions create no downstream hold or second refusal notice.
The three desktop key sources share one typed entrance; a creation request uses the local core's new pane rather than the old terminal that still holds focus.
Input accepted before the page learned of the disconnect, including a clipboard read still under way, keeps its original target and order and receives the downstream outcome even if the terminal is disposed.
The composed text goes first, followed in typed order by every other input, whether xterm sends an ordinary key or the shell sends a chord, paste or typed text; none is held.
A new local pane's creation request accepts text even while the old device pane still holds browser focus and is offline.
The link-drop window and command input still require the node's existing holds and refusals.
The phone retains its existing offline input error because it does not show this device-canvas band.

### Coming back to a terminal

A terminal the operator comes back to shows the screen it was left on at once, never a blank one first, and then what its program shows now.
The last five tabs shown stay live behind the others; a terminal left longer ago, or on a connected device, is drawn from the last screen the window kept of it until the terminal answers.
That screen has no cursor, its links do not light up, nothing on it can be selected or pressed, and what is typed meanwhile goes to the program.
A terminal whose size changed since it was left starts empty as a new one does, since its rows would stand elsewhere, and so does one that ended, was replaced, or is on a device that is not connected.
The window keeps the last 32 such screens in memory only and never writes one to a file; how it does so is in [ADR 0048](../adr/0048-web-panes-tabs-attach.md#panes-tabs-and-the-attach-window-in-the-web-shell).

### A terminal that could not be restored

A pane whose terminal could not start or be restored says so in the terminal's place, with its folder, Retry and Close pane (`failed_terminal_id`).
When its shell ended before the conversation a restore brought back had settled, the card says that the conversation is kept and that Retry continues it (`conversation_kept`), so nobody closes it for a broken terminal; for every other failure it says to check the folder, then retry or close.

### Text an input method composes

A syllable still being composed is never lost: it reaches the pane it was typed in, once, before the keyboard leaves that pane and before any input of the next one.
That holds for a press on another tab, split, project or the bot's room, for a shortcut that moves the keyboard, for a window that loses it, and for a terminal taken off the screen, with every language an input method composes; what is sent is the text as it stands, as a text field would keep it.
A syllable begun before ⌘T goes to the pane it was typed in and one begun after it to the new tab, and a pane that closes takes its unfinished syllable with it.
`web/src/composedText.ts` sends all composed text, each composition once: one task after it ends, or sooner, before a key, a paste, a press in the terminal or the loss of the keyboard.
xterm's own read of it is replaced, since it comes a task later: on a busy page the textarea was already empty after a press elsewhere, and syllables typed fast were read twice, or only the last of several before an Enter.
macOS ends a composition a few milliseconds before a press reaches the page, and before Ctrl+Tab does; the first ⌘K or ⌘T only ends it, and a window that loses the keyboard ends none and gets no late text from the input method when it comes back.

### Text an input method changes outside a composition

A key an input method takes with no composition open (keyCode 229) reaches the program as the keys that make its change: a DEL, the byte Backspace sends, for each character it took away, then the characters it wrote.
Right after an input source switch the macOS Korean input method commits the first jamo on its own and replaces it with the syllable on the next key, so `ㄹ` then `로` reaches the program as `ㄹ`, DEL, `로`, never the line typed so far again (with-hide/hide issue 3788).
`web/src/inputMethodEdits.ts` takes such a key from xterm, whose own read of it sent the whole hidden textarea when a change was not an addition; a composition is `web/src/composedText.ts`'s to send, with what a key adds right after it.

### The doorbell's lines in a terminal

Hide types `🦉 <writer> <kind>: …` into a Claude Code, Codex or Grok pane to wake it for a letter, and the agent echoes it as a prompt row (`❯ 🦉 …`, `› 🦉 …`).
It is a letter between agents, not something the operator owes an answer to, so the pane draws that row, and the rows the agent wraps it onto, as blue-grey words (`--terminal-letter-text`) on a pale band (`--terminal-letter-band`), an opaque mix of the theme's background so the words keep 4.5:1 (`scripts/check-token-contrast.mjs`) and the band stays distinct from the Needs You amber; Needs You stays the place for what the operator has to do.
The shell reads only the shape of a row: it begins with the agent's prompt glyph, an owl and a space, and the rows indented under it begin with text rather than the agent's own output marks.
Pi and omp repeat no glyph, so a row that begins with the owl counts only when the line's own shape follows, a writer, a kind and a colon; the line of a letter with no first line stays as the agent drew it there.
It does not know who typed the row, so these limits stand: a line a person types in the same shape (`❯ 🦉 hello`, also while it is still a draft in the composer) is marked too, and a Grok row that its keyboard focus frames (`│ ❯ 🦉 … │`) is not marked until focus moves.
The selection limit below is the third.
A line that does not match the shape, such as `❯ 🦉가 뭐야?` or one with no prompt glyph, is drawn as the agent drew it.
Telling a typed line from a letter needs the core to mark the line it typed, which is not built.
The text and the copy are unchanged: the shell lays two decorations over the agent's own cells and rewrites nothing; where the agent paints its own background on a row, the band replaces it for that row.
The band is a bottom-layer decoration, so a drag selection (`term.select`) is painted over it and stays visible on a letter row, and the words are a top-layer foreground-only decoration, which the selection does not hide; `web/src/terminalBellLines.selection.test.ts` holds this against the WebGL addon's own cell color resolver.
Third limit: that holds for the WebGL renderer only. When the terminal falls back to xterm's DOM renderer (WebGL failed to start or its context was lost), the band is drawn over the selection, so selecting a letter row does not show the selection background on it; the copied text is unchanged. It is an emergency path, and showing the selection in both renderers needs an overlay designed apart from decorations, which is out of this feature's scope; no test holds this behavior, since it follows the renderer.
The prompt glyphs and the output marks that end a wrapped line are the agents' declarations (`Bell`, [delivery.md](../delivery.md#the-bell-line)), not a list in the web shell.
Web owner: `web/src/terminalBellLines.ts`, read after a frame by `web/src/terminals.ts`; cost contract: [PERFORMANCE_TESTING.md](../PERFORMANCE_TESTING.md#the-doorbells-lines-in-a-terminal).

### Terminal links

A terminal pane links what its program prints, whichever program it is: an http(s) URL, a path, and a link the program marked itself (OSC 8).
A plain-text path is a link only where it names something on the pane's machine, so a word that merely looks like a path draws nothing; the check runs when the pointer reaches a row, never per frame.
A relative path is looked for under the pane's folder and then under its checkout's root, `~/` names the home folder, and a location written after it (`:12`, `:12:5`, `#L12`, `(12,5)`) is where the file opens.
A link may be written against prose with no space: brackets and quotes of any script, sentence punctuation, and Korean, Japanese or Chinese words before or after it.
So `열어뒀어요(http://127.0.0.1:8391).`, `캡처는("/tmp/a.png")입니다`, `「docs/a.md」를`, `“https://example.com”`, `[label](src/a.ts)`, `{"path":"/tmp/a.png"}` and `--file=/tmp/a.png` each link only the address in them.
These places are found by the kind of character, a Unicode class, not from a list of marks: a link starts after an opening bracket or quote or an `=`, ends before a closing one, stops at sentence punctuation such as `,`, `。` or `、`, and a run of Hangul, kana or Han letters is cut once, where its script meets the link.
A run that touches `/`, `.`, `-` or `_` belongs to the name, so `docs/회의록에`, `회의록/a.md` and `한글.md` are checked only as written.
The original spelling is checked before treating punctuation, attached prose or a location as context: if `docs/a.md)에`, `docs/a.md)`, `(src/a.ts:12:5)` or `src/a.ts:12:5` is itself a file name, that complete name wins.
A drive path a Windows shell prints with backslashes, such as `C:\Users\example\AppData\Local\Temp\shot.png`, is a link like its `C:/` spelling.
Among the bounded spellings, the longest existing path wins, and of two the same length the one that keeps the token's start; a failed or budget-skipped longer check never establishes a shorter link.
A path ends at a closing bracket whatever follows it, so `docs/a.md)foo` links `docs/a.md` when only that exists, but never at an opening one, so `app/(auth)/page.tsx` never links `app/`.
In Korean prose such as `보드 보기 (docs/README.md)에 C안을 추가했습니다.`, only `docs/README.md` is underlined and clickable when that is the actual path.
A URL cannot be checked, so it is the longest spelling from its scheme whose brackets balance, which holds no quote and which does not end on sentence punctuation: in `PR #682 (https://github.com/o/r/pull/682)이 끝났습니다`, only `https://github.com/o/r/pull/682` is the link, `https://en.wikipedia.org/wiki/Mercury_(planet)` keeps its brackets, and `https://ko.wikipedia.org/wiki/서울이` links all of it.
Ranges follow the terminal's actual cells, including wide glyphs, combining sequences and wrapped rows.
A path or URL the terminal wrapped at its last column, or a TUI broke at its own margin and indented, is one link across its rows; a URL spans rows only where the terminal wrapped it, because it cannot be checked.
In a pane with no agent, a URL spans rows only where the program's text ran past the last column: one that fills its row exactly and ends with a line break stays one link, apart from a word starting the next row (hide-private issue 312); on Windows the pane cannot tell, and such a URL still joins ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
In an agent's pane a URL the agent marked as a link (OSC 8, as Claude Code and Codex mark theirs) ends where its mark ends: one that fills its row exactly stays one link, apart from a word starting the next row, and one the agent broke across rows is one link across them (hide-private issue 591); this holds on Windows too.
A URL the agent did not mark (one inside a code block, say) still joins the next row's first token at the last column, because an agent's screen breaks its own long lines with line breaks and a URL cut there would open only its first row.
A drag copy reads the same ends: a row the link or the pane says ended keeps its line break, and a URL the agent broke is copied whole.
Under the pointer a link is underlined and the pointer becomes a hand; a click on it is the link's and never reaches the program, and a drag across it selects its text and opens nothing.
Where a pressed link opens is this one rule for every link Hide draws, a terminal's, a conversation's, an issue's body's, a pull request's body's, a turn card's answer's, a mission report's and a file chip's alike, decided in one place (`linkWhere` in `web/src/linkOpen.ts`), with each surface reporting only what was pressed and whether the modifier was held (operator decision 2026-12-04); the phone, which has no browser display, leaves every link to its own browser, and Hide & Peek's small window, which has none either, every link and file to the system, as ⌘-click does ([ask-window/page.md](ask-window/page.md#the-small-window)).
A mail address (`mailto:`) no View shows, so any click on it, with or without the modifier and under either Opening choice, hands it to the system's mail app; the desktop host hands the system a web or a mail address and nothing else (`desktop/src/main/externalLink.ts`).
In a read-only text (a conversation, an issue, a report) a link is a link to a screen reader, named by its words, which its activation opens; it is not a tab stop, since a focusable link takes the press that starts a drag-selection of the words around it.
With Settings › General › Opening set to `기본 브라우저` a web address swaps the two: a plain click hands it to the default browser and ⌘-click (Ctrl off macOS) opens it in Hide as below; files and folders keep the rule as written ([settings.md](settings.md), General).
A click opens it in the front Workspace: a URL or an HTML file (`.html`, `.htm` or `.xhtml`, case-insensitive) as a browser display, another file in View at its line (an ordinary tab, not a preview), a folder revealed in the Explorer.
A file in another registered checkout opens the same way in the front Workspace and moves no checkout: the pane that printed it stays on screen, the Explorer keeps its tree and selection, and the file stays that checkout's document, so its own Workspace shows the same text and closing one view leaves the other.
A folder in another registered checkout brings that checkout forward to show it in its Explorer, as does any path while the Overview is on screen, on any machine: a checkout on a node or device comes forward once that machine's engine has moved there, and the file opens then; with no Workspace in front a URL goes to the default browser.
In a bot's room a click never leaves the room: a URL, an HTML file, a checkout's file and a file outside every checkout open on Hide Bot's desk as they open in a Workspace, and a folder, which that desk cannot hold, goes to the system as ⌘-click sends it.
Right-clicking a URL offers Open in Hide, Open in default browser and Copy link above the terminal's ordinary editing and pane actions.
Right-clicking an existing path offers Open, Open in default application, the host's Reveal in Finder/File Explorer/file manager and Copy path; an HTML file in a registered checkout, or outside every checkout where the window opens outside files, offers Open in browser and Open source instead of Open.
Open source opens that HTML file in View at the line its link names, turning its page's tab into its source where the file has one.
These choices use the exact target under the pointer, including an OSC 8 label, and keep that target after the pointer leaves it; Copy path copies its physical path without the line suffix.
Opening or dismissing the menu moves no checkout, opens nothing and sends no click to the terminal program; a late path check cannot reopen a dismissed menu or replace a newer one.
A right-click opens only the menu, never the link, also on Windows, where the menu comes after the button is released.
⌘-click (Ctrl off macOS) hands the link to the operating system: a URL to the default browser, a path to its default application or, for a folder, a Finder window, within the limits below.
In a connected device's pane, a URL on its loopback, LAN, shared or link-local range, a `.local` name or a name with no dot opens as a browser display in the front Workspace instead, through that device's network.
In Desk's room and with no Workspace in front it opens nothing; a public address on modifier-click still goes to this computer's default browser.
A plain click or `hide browser open` opens a public address as a device page too, through that device.
A file outside every registered checkout, such as `/tmp/shot.png`, opens on a plain click in the desktop app's own window on the core's machine as a read-only tab of the front Workspace, with an External (외부) badge beside its name (PRD outside-path-in-hide).
An image, a PDF and a video open in the viewers a checkout file uses, an HTML file as a browser display, and any other text, a script such as `.sh` or `.py` included, as read-only text at the link's line that saves nothing.
Holding the pointer on the badge shows the file's full path; there is no warning and no confirmation.
The tab splits, moves and closes like any View tab, the front checkout and the Explorer's selection stay as they were, and the file never appears in the Explorer.
A second click on the same file brings its one tab forward, reads the file again from disk and goes to the new link's line; a checkout's HTML file has one tab, its page or its source ([files.md](files.md), An HTML file's one tab).
A text file of 16 MiB to 256 MiB shows the too-large notice a checkout text file of that size shows; a file that cannot be read opens the tab's ordinary unavailable state with a Close button.
While the Overview is on screen the pane that printed the path brings its Workspace forward and the tab opens there.
The tab lasts as long as the operator keeps it: it survives a reload of the window and a restart of the app, and it is gone after hided restarts, when a click opens it again.
Past 64 outside files open at once the tab seen longest ago falls asleep, keeping its name and place, and showing it opens the file again from where it was; a file gone since says `파일이 없어요. 옮겼거나 지웠을 수 있어요.` with Close, and one that changed into something Hide does not show says so with Close ([Asleep and awake](../browser-displays/file-boundary.md#outside-pages)).
Another window, a browser tab of the web shell, the phone, or a window on another machine, opens no outside file: a click there goes to the operating system as before, and the tab another window opened shows dimmed with its name and the hint that only the window that opened it shows it, never its contents or its path.
A clicked file stays so in another computer's screen of this machine too, an HTML page's included; only an outside file an agent of this machine opened itself (`hide file open`, `hide browser open`) shows there and on the phone, read from this machine whether its window is open or not ([BROWSER_DISPLAYS.md](../BROWSER_DISPLAYS.md#a-page-in-another-computers-screen), Its outside files).
A program, an application bundle and an installer are only revealed; audio, a folder, a file over 256 MiB and any other binary go to the operating system on a plain click, as does a click when no outside file can fall asleep for it.
An agent on the core's machine opens the same tab with `hide file open <path>` (an HTML file as a page, `--source` for its text) or `hide browser open <path>` (an HTML file as a page): it lands in the active View area of the agent's own checkout as that agent's open, waits in Needs You as 볼 것 until the operator looks at it, and `hide view list` and `hide view show` show it as `external` with who opened it and nothing of the file.
What a click hands the operating system the agent is refused instead, with a reason and its next step (`file_missing`, `file_unavailable`, `unsupported_kind`, `not_html`, `outside_files_full`, `outside_file_no_window` with neither a desktop window nor a paired phone); an agent on a connected device is refused `outside_file_on_device` and copies the file into its checkout.
`outside_files_full` also shows the operator a notice in the window naming the file, since only closing an outside tab helps.
The operating system opens only a plain document (text, source, a PDF, an image, audio or video) or a folder whose name has no extension; anything else, such as a script, a program, a spreadsheet, an application bundle or an installer, is revealed in Finder, never opened.
A program's OSC 8 link takes the same routes with no confirmation dialog: `file://` and `vscode://file/` addresses are paths, any other scheme is not opened, and any other refused link goes to the diagnostic log.
A pane whose machine this window's desktop host cannot read (a connected device's, any pane of another computer's screen, and any pane in a page outside the desktop app) links the paths of that machine's registered projects alone: the machine that holds the file answers whether it is there, through the read its viewers use (`web/src/projectPaths.ts`).
Such a file or folder opens as a plain click opens it, HTML as a page included, and ⌘-click (Ctrl off macOS) does the same, since this computer's system has no such file; its right-click menu leaves out Open in default application and Reveal.
A path outside that machine's projects is never asked about: plain text of it is no link, and a click on one a program marked (OSC 8) opens nothing and says `Mac mini의 프로젝트 밖에 있는 파일이라 여기서 열 수 없어요. 폴더를 프로젝트로 추가하면 열 수 있어요.`, naming the machine as this window does.
There a `~/` path is a link only where the program marks it with the whole path, since this window does not know that machine's home folder.
One hover asks another machine about at most 64 paths (`PROJECT_CHECK_LIMIT`), four at a time, and a check that failed or never answered links nothing, a shorter spelling included.
A path with a space in it is a link only where the program marks it (OSC 8), since plain text gives no way to tell where it ends.
Web owner: `web/src/terminalLinks.ts` (detection), `web/src/terminalLinkProvider.ts` (the check and the routes), `web/src/projectPaths.ts` (another machine's check), `web/src/terminals.ts` (pointer-to-cell lookup), `web/src/PaneRelations.tsx` (target-specific menu), `web/src/actions.ts` (`openLink`, `openTerminalPath`), `web/src/editor/lineRequest.ts` (the line), `web/src/externalFiles.ts` and `web/src/ExternalDisplay.tsx` (an outside file's tab); desktop owner: `desktop/src/main/localPath.ts`, `desktop/src/main/externalFiles.ts`; daemon owner for an agent's open: `hided/src/outside_open.rs`, and for reading its file for a phone or another computer's screen: `hided/src/outside_files.rs`; core owner: `hide-core/src/runtime/view_areas.rs` (`external_open`, `external_grants`) and `hide-core/src/runtime/workspace_control.rs` (`open_external`).

## Terminal image attachment boundary

Web owner: `web/src/attachments.ts`, `web/src/PaneView.tsx`, `web/src/explorerDrag.ts`, `web/src/terminals.ts`. Core owner: `hide-core/src/runtime/attachments.rs`; device staging `hide-host/src/attachments.rs`.

Dragging an Explorer file onto a terminal focuses that pane and inserts the original absolute path as quoted text, without submitting it.
Image files instead read through the checkout's existing bounded file-bytes stream and enter the same binary attachment flow as an external image drop, retaining their original format and filename.
One Explorer image read is admitted at a time, capped at 20 MiB, and a page reconnection, receiving pane closure, or terminal transport generation change during that read discards the result.
Folders and files from another device show the forbidden drop cursor and insert nothing; moving files inside Explorer keeps its existing behavior.
Image acceptance and display remain the receiving program's responsibility, as for other terminal attachments.

Dropping local file URLs into a visible terminal focuses that receiving pane and starts one attachment intent through the existing ordered writer.
Paste captures PNG or TIFF clipboard images at the same ingress; pasted text goes to the pane as one paste, which reaches the program in bracketed paste exactly when the program turned that mode on, so a multi-line paste into an agent's prompt is never sent a line at a time, and keys keep their existing terminal behavior.
The core reserves the original pane and connection generation before asynchronous image preparation, file validation, or transfer, so later focus changes cannot redirect the attachment.
Clipboard images are normalized into private PNG files off the input thread, while the core owns transfer state, held input, retry, and cancellation.
Local files keep their original paths after validation; a device's attachments are staged through that device's link and insert only the resulting device paths.
Each path is a paste of its own, quoted (`typed_path` in `hide-shell/src/quote.rs`) and followed by a space, and the complete drop is enqueued once in file order; a program that turned bracketed paste on gets each path in its own paste frame, any other gets the quoted text as typed.
Spaces and apostrophes survive, and nothing in a name runs: a path from `/` has its shell expansion characters escaped, and a Windows path, this machine's or a device's, is typed as it is in double quotes, or in single quotes when it holds a `$`, a backtick or a typographic quote, which PowerShell and Git Bash read inside double ones (with-hide/hide#4376).
Paths containing control characters, symlinks, directories, and special files are refused with an actionable notice.
Nothing performs automatic Enter or replaces existing prompt text.
One transfer is admitted at a time, capped in file count and size; clipboard decoding is also capped by megapixels.
The original terminal's later input is held up to a fixed size, then explicitly refused rather than growing the queue or silently submitting an incomplete prompt.
Only a successful transfer to the original live generation releases the attachment followed by that held input.
A compact notice above the affected terminal shows preparation, upload, or failure and offers Retry where safe, or explicit cancellation that discards held input.
An original pane that closes or reconnects invalidates the intent; neither files nor old input are forwarded into a replacement session.
Files older than 24 hours are pruned on the next attachment attempt, not by a resident background cleaner, so successful local clipboard references remain readable after the paste.
Failed or cancelled transfers clean up only their own created files where the destination remains reachable, with deferred cleanup recorded diagnostically.
It inserts paths even when a provider cannot decode the referenced file; provider validation remains visible in its own composer.
Hide provides no thumbnail shelf, attachment membership, or synchronized removal; subsequent editing and submission remain native provider operations, and pasting a path is not proof of image acceptance.
Reintroducing a shared attachment shelf requires a supported provider contract for stable attachment identity, idempotent add/remove, native draft changes, and accepted submission events; both surfaces would have to reflect the same attachment membership, and the shelf would have to clear only after confirmed submission, preserving items on failure.
