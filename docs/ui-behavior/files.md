# Explorer, editor preview and file documents

- Code: `web/src/explorer.ts`, `web/src/ExplorerTree.tsx`, `web/src/explorerOpened.ts`, `hide-core/src/changes.rs`, `hide-core/src/runtime/editor.rs`, `hide-core/src/runtime/html_views.rs`, `web/src/Editor.tsx`, `web/src/components/DocumentFormSwitch.tsx`, `web/src/viewers/FileViewer.tsx`, `web/src/editor/markdownLive.ts`, `web/src/editor/lineEnds.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Explorer file management

The home folder, when it is a project (PRD home-folder-project B8-B11), lists its top level without names starting with `.` and without `Library` (macOS) or `AppData` (Windows), and every other folder lists as in any project; opening a hidden path by typing it or from a link still works, and Removing the project removes only its registration.
⌘P in it finds files under home but none under those top-level names or under another registered project's folder, whose files are found when that project is in front, with the same 50,000-file cap and the same note when the list is partial.
The Projects tab draws no size for it and starts no measurement, and the Project tool draws no disk line for a folder project.
A pane in a folder inside another registered project sits under that project, not under the home folder, in the sidebar, the tabs and `hide session`; a pane in a folder no project holds sits under the home folder once it is registered.

Web owner: `web/src/ExplorerTree.tsx`, `web/src/explorer.ts`. Core owner: `hide-core/src/changes.rs`.

The tree has one place on every screen: the list column at the viewer's left (operator decision 2026-12-12, mission-152, Hide Bot thread 105).
On a Workspace it is the viewing column's list column, which the list column head's folder, the rail's folder and ⇧⌘E turn on and off together, and the head's fold beside the folder takes away with the column folded to its rail ([The right lane](workspace.md#the-right-lane)); in a Hide Bot thread it is the left's column, which the thread's `파일` opens ([A Hide Bot thread's list](hide-bot-thread-list.md)).
Both draw the same parts: the list column (`DeskListColumn`), its head (`ListHead`) and this tree.
A file the viewer beside the tree already shows as a file tab, or as its page for an HTML file, reads `열림` (`Open`) at its row's right end, its hint saying a press goes to that tab; a press, single or double, opens it as any row does, which brings forward the tab of it used last rather than opening another ([Views](views.md), B3), on a Workspace's desk and on Hide Bot's alike; a file is marked by its machine, its checkout and its path (`openedFiles` in `web/src/explorerOpened.ts`), never by a View id, which repeats on another desk.

A row reads as it does in VS Code: one indent per level with a hairline under each ancestor's chevron, a chevron on a folder that turns down while it is open, the item's mark, then its name.
The mark is the one the Material Icon Theme draws for that name (`web/src/fileIcons.ts`): a whole file name such as `package.json` first, then its longest extension, then a plain file; a folder has its own mark, open or closed, and a plain folder one otherwise.
Under the light theme a mark the theme draws differently on a light background takes that variant.
The same marks stand beside a file in ⌘P, on a View tab and on a History row.
A changed file's name takes its status mark's color; a folder's name stays plain and its dot carries the state.

Clicking, double-clicking or pressing Enter on an HTML file (`.html`, `.htm` or `.xhtml`, case-insensitive) opens it directly in a Browser View through the same device-scoped file boundary as Open in Browser, as every open of it does (An HTML file's one tab, below).
Other file kinds keep their editor preview and pin behavior.
The tree's context menu on a file row is Open to the side (and Open in Browser, then Open source for an HTML file), a separator, the reveal, a separator, Cut, Copy, Paste (only while the clipboard holds an item) and Duplicate, a separator, Copy Path and Copy Relative Path, a separator, Rename, a separator, Move to Trash.
Open source opens HTML as an ordinary editor tab, and Open to the side keeps its editor behavior.
A folder row has New File and New Folder in place of the opens.
Each item shows the chord that does the same, as the operator has it bound, at its end.
The item set the menu offers is a presentation decision a test can check directly (`explorerMenuItems` in `web/src/explorer.ts`), not something the platform decides implicitly.

The root row, the line above the tree, stands for the checkout's root; the list column's head above it already names the project, so the line reads the checkout's branch and its folder (`main · /Users/me/projects/hide`), the folder alone for a checkout with no branch, cut from the start so the folder's own name stays at 165 points, with the whole path in its hint (mission-152).
A right-click on it, or on the blank room under the last row, opens the root's menu: New File, New Folder, a separator, the reveal, a separator, Paste (only while the clipboard holds an item), a separator, Copy Path and Copy Relative Path.
It never offers Cut, Copy, Duplicate, Rename or Move to Trash.
The room under the last row is one row tall and always there, so the root's menu can be reached however long the tree is.
While the pointer or the keyboard is on the root row it shows four icon buttons, VS Code's pattern: New File and New Folder, which begin a name in the root as the menu items do, Collapse All, which folds every open folder and is disabled while none is open, and Refresh.
Hidden, they take no width, so the line's text is never cut to a letter or two in the list column; they show all the time where there is no hover.
The Git mark stays on the line at all times.

Copy Path puts the item's whole path on the clipboard, in the checkout device's own spelling, and Copy Relative Path the path below the checkout root (`.` for the root itself).
⌥⌘C and ⌥⇧⌘C (Windows and Linux: Alt+Shift+C and Alt+Shift+H) do the same on the selected row, or on the root when none is selected, while the tree holds the keyboard.
They are registry commands (`copy_path`, `copy_relative_path`) listed in the shortcut sheet as Explorer only, rebound in Settings, Shortcuts, and answered by the tree rather than the window, so a terminal keeps those keys.
A clipboard that refuses the write goes to the diagnostic log, and nothing else changes: neither command touches a file, so there is nothing to undo.
Collapse All changes only the tree's expansion, which the next press on a folder restores.

Cut, Copy, Paste and Duplicate work on one item, the selected row or the row the menu opened on.
Cut and Copy (⌘X and ⌘C, Ctrl+X and Ctrl+C on Windows and Linux) put the item in the Explorer's own clipboard, which holds one item and names the checkout and device it came from.
Copy of a file also writes its absolute path to the system clipboard, so another text field or app can paste that path.
Pasting it into a terminal in this window inserts a quoted path, or uses binary attachment ingress for an image, just as dragging that file does.
That file treatment applies only while the system text still matches this window's copied file; ordinary copied text and the explicit Copy Path and Copy Relative Path commands retain plain-text paste.
Cut and folder Copy remain internal file operations, and a terminal paste never moves or duplicates the original file.
A cut item is drawn faded until it is pasted.
Paste (⌘V, Ctrl+V) puts the item in the selected folder, in the folder of the selected file, or at the root when nothing is selected; the menu's Paste on a folder row pastes into that folder, on a file row into its folder.
The folder a paste lands in opens, and the new item is selected.
A copy is a new item and never replaces one: when the name is taken in the destination the host picks the next free `name copy.ext`, then `name copy 2.ext`, and so on (a folder `src` becomes `src copy`), so pasting a copy into its own folder and Duplicate give the same result.
Duplicate is Copy and Paste in the item's own folder, with no chord.
Pasting a cut item moves it (`path_move`) and empties the clipboard; pasting it into the folder it is in does nothing.
A copy repeats on every paste.
A folder is copied with everything under it, in one `path_copy` the checkout's host makes: it builds the copy in a hidden working folder inside the destination and renames it into place, so the copy appears whole or not at all, and a failed copy leaves nothing behind.
A link, a socket or any other file that is not a plain file or folder refuses the whole copy with the name of what it met.
One copy holds at most 5,000 items and 256 MiB; the host measures before it writes, and a copy past either is refused with nothing copied.
A paste works inside one checkout of one device: pasting an item that came from another checkout, or another device, is refused with that line, and a folder cannot be pasted into itself or below itself.
A copy's failure, and a drop's, is a wrapping line under the root row, not under a row, because it concerns a whole folder whose open rows a line there would cover; it is red like a refused name's line and holds the page's own reason or the core's.
Cut, Copy, Paste and Duplicate are not undone inside the app, as a rename and a move are not: a copy only adds an item, so its undo is Move to Trash on the new item, which is selected when the paste lands, and the Trash restores it; a cut item pasted is moved back the way a drag moves it back.

Files and folders dragged in from the operator's file manager are copied into the checkout.
They land where a drag inside the tree lands (see the drag below): a folder row takes them into that folder, a file row into the folder that holds it, and the root row or the empty room under the rows at the root, and the receiving folder is tinted the same way.
Folders come with everything under them, and a name already used in the destination becomes `name copy.ext`, never a replacement.
The window reads the bytes with the browser's file API and hands them over the connection it already has; a path from outside every registered checkout never reaches the core, and the same route serves a checkout on another device, whose helper writes the files into its own checkout.
Each file is uploaded to hided's staging, as a terminal attachment is, and one `path_import` event names the staged files; hided is the only maker of the core's `path_import`, and the core reads the staged files itself and has the checkout's host write the items under a hidden working folder, so a drop lands whole or not at all.
A drop holds at most 500 items, 20 MiB a file and 40 MiB in all; the window checks the counts and the sizes before it reads a byte, and a drop past a cap adds nothing and says so in that failure line.
An upload that hided refuses, a file that cannot be read and an entry that disappears mid-drop end the same way.
A drop is undone like a copy: it adds items, the first is selected, and Move to Trash takes them away.

The reveal is one action, `reveal_external`, on Explorer rows, History rows, View tabs and sidebar project and checkout rows (`web/src/revealExternal.ts`).
A History row's menu is Open to the side, a separator, then the reveal of the row's file.
It hands the file or folder to the desktop host, which shows it selected in its parent folder in the OS file manager (`shell.showItemInFolder`) and opens nothing.
Its label is the host's OS's name for that: `Reveal in Finder` on macOS, `Reveal in File Explorer` on Windows, `Open Containing Folder` on Linux, and `Show in File Manager` elsewhere; the host reports its OS through the preload bridge, and the shell never guesses it.
A plain browser tab has no file manager to hand anything to, so no menu lists the item there.
On another device's files the item is listed disabled with `Only for files and folders on this computer.`; a History row for a deleted file lists it disabled with `The file was deleted.`
The host refuses a path that is not absolute or no longer exists, and records the refusal or the reveal in its log without the path; nothing is shown on screen.

Delete has two entry points, the menu item and a delete shortcut while the tree holds the keyboard, and both end in the same confirmation: an alert asking to move the item to Trash, telling the operator everything in a folder goes too, and that the item can be restored from Finder, with Cancel as the default action and Move to Trash as the destructive one.
Nothing reaches the core without that alert; Cancel and Escape send nothing.
The delete shortcut is scoped to the tree so a pane command cannot be rebound onto it, and it never reaches the terminal by mistake.
The item goes to the OS Trash, never to a permanent delete; the selection moves to the next sibling, else the previous one, else the parent, decided by the tree and carried in the same event so the cursor lands in the same frame as the removal.
The event also carries the item's identity as read when the prompt opened, and the core refuses an item that was replaced at that path while the modal was open, so what leaves is what the modal named.
A failed move keeps the item and puts the reason on the row under it, the way a refused name is shown.

New File, New Folder, and Rename take the name in the row itself: a draft row is inserted at the top of the target folder, or the item's own label becomes the field.
Enter sends, Escape and any other loss of focus cancel, and an unchanged rename closes the field without asking anything.
An empty name, a name with a path separator, and a name already used in that folder are refused before the round trip; the field stays and the reason is one row directly under it.
The field draws on an elevated surface so it reads as an input among labels; nothing else about the row changes.

The filesystem change is the core's: one event carries the request, the core refuses paths outside the focused checkout and any overwrite, runs the exclusive call off the runtime mutex, and settles one operation slot.
The tree reads a finished slot to re-read only the folders it touched, keeping every loaded folder and its expansion, and a failed slot to place the reason under the row the change started from.
Changes run one at a time in the order they were asked: a change asked while another runs, such as a trash pressed right after a drop, waits and starts when the one before it settles.
At most four wait, and a fifth is refused into the diagnostic log; a failed or refused change drops the ones waiting behind it into the log too, so nothing runs past a failure the operator has not seen.
The slot shows only the running change, and the next one starts in the same step that settles the one before it, so the tree can see a change working and then the next working without the first ever finished.
The tree then skips that change's own re-read, and its folders are refreshed the way a change made outside hide is, by the folder watch and device stamping; the selection still lands on the last change's item, because the core sets it on every success.
A folder being re-read, after a settled change, a change the watcher saw, or the refresh button, keeps its rows drawn until the new listing lands; it never empties for the round trip.
A device folder whose re-read is refused keeps those rows under its could-not-be-listed reason until Retry, or until the helper is ready again; a local subfolder whose re-read is refused keeps them until the next change reads it again.
The selection moves to the new or moved item because the core sets it explicitly; expanded folders and open file tabs inside a renamed folder follow it.

A drag moves one item inside the tree.
Dropping on a folder puts the item inside it, on a file puts it beside that file, and on the root row or the empty area puts it at the root, so an open folder takes a drop anywhere over its rows.
The whole receiving folder is tinted, its row and every open row under it, in the accent tint a pane move's target uses so it reads apart from the selection; the root is tinted as the whole tree and its row.
The item's own folder, the item itself, a folder inside the item, and an item from another checkout show no tint and accept nothing.
The drag never leaves a copy that a different app (such as Finder) could read as a file.

The filter field is the Explorer's first row.
Typing narrows the tree to the files hided's file index matches, the index and ranking ⌘P uses, each under its ancestor folders with every folder open, so a match inside a folder the tree never listed is found and its place stays readable; a folder is shown because a file under it matches, and the index answers at most 80 files, as ⌘P lists.
The filtered tree opens and selects files as the tree does, but pressing a folder only selects it, and New File and Rename end the filter first.
The filter never reads or writes the expansion the core keeps: clearing the field, Escape, or switching checkout shows the tree as it was.
While the index is being built the tree says so, and a checkout whose files cannot be listed says why, in the words ⌘P uses.

Git status decorates each row with one status mark: Modified, Added, Untracked, Renamed, and Conflict render as `M`, `A`, `U`, `R`, and `!` with a semantic color and a matching status name in tooltip and accessibility help.
A folder with any changed descendant renders a dot mark; the mark describes derived folder state and never relabels the folder as a modified file.
Deleted descendants still mark an existing ancestor folder but never create a file row that no longer exists.
Clean and unavailable decoration both reserve the slot.
The checkout's Git status is a mark in the Explorer's root row, so its answer never moves a row the operator is aiming at.
The core reads Git for the checkout in front only, so a tree of another checkout, as Hide Bot's desk shows, draws no Git marks and no spinner, since no answer is coming for it.
While the first answer is on its way the mark is a small spinner.
When a read failed for a reason the operator can repair, such as a `git` that cannot run or a repository Git cannot read, or when the decorations are kept from an earlier read after the latest one failed, it is a warning `!` badge whose tooltip gives the reason.
A folder that is not a repository has nothing to repair, so it draws no mark and the diagnostic log records it (`changes.unavailable`).
The decoration is not a control and cannot intercept file open, disclosure, inline editing, drag, keyboard navigation, or the context menu.

Git state comes from the root-scoped History projection.
Rename keeps both previous and current relative paths, conflict remains an independent status, and folder state is derived from the complete changed set rather than only loaded outline children.
The tree's visibility (`ui_state.explorer_shown`, which the core sets from the front Workspace's lane, `WorkspaceViewSnapshot::shows_explorer`) reuses the History reader's bounded refresh outside the runtime mutex, whatever the tool column shows; a connected device's tree is watched while it shows (`device_target_from_rest` in `hided/src/watch.rs`).
Switching Workspaces replaces the decoration root, and no per-row, hover, selection, or scroll path starts Git.

## Editor preview tab

Core owner: `hide-core/src/runtime/editor.rs` (`place_editor_tab`, `promote_editor_tab`), `EditorTabSnapshot.preview`. The web Workspace's one-preview-per-View-area model is the same idea applied per area; see [Web Workspace](workspace.md#web-workspace).

A single click on an Explorer file other than HTML, or a History row, opens it in the checkout's one preview tab (VS Code's model): the strip draws the title in italic, and the next single click replaces the tab in the same slot instead of adding one.
The core owns the preview flag and decides replacement and promotion; the shell only says what the click meant.
Promotion happens in the same slot, on four triggers: a double-click on the Explorer row, a double-click on the tab title, the first edit, and Keep Open; a drag to a new slot promotes as well.
A dirty tab is never replaced: the core promotes it where it sits and opens the new preview beside it.
Every other entry point - opening a file by path, Reopen Closed Tab, a Markdown or terminal link, a file the Explorer just created - opens an ordinary tab, and a single click on a file that already has a tab focuses it without touching the slot.
A replaced preview tab is not a close: its document, mode, and wrap state are dropped and nothing enters Recent Closed; closing the tab yourself records it as any file tab.
Editor tabs stay ephemeral, so the preview flag is never persisted.
The tooltip and the accessibility label read `name · Preview` while the tab is one and drop the suffix on promotion; the tab's colors, close button, and its Recent Panels row are the ordinary tab's.

## An HTML file's one tab

A checkout's HTML file opens as its page wherever it is opened: a terminal's link, the Explorer, a path chip in a conversation, a View in a session's list, Desk, and an agent's `hide file open`, decided in one place in the core (`page_of_file` in `hide-core/src/view_layout.rs`, operator decision 2026-12-04); which file is HTML is one list, `HTML_EXTENSIONS` in `hide-platform/src/path.rs` (`.html`, `.htm`, `.xhtml`, in any case), which the agent hooks' opener guard reads too, and whose one twin in the window and the desktop host is `HTML_EXTENSIONS` in `web/src/address.ts`.
An open that asks for its source shows its text instead: the Explorer's Open source, a terminal's Open source at the link's line, ⌘P, Open to the side, a draft brought back, a file the Explorer just made, and `hide file open --source`.
The file has one tab, its page or its source, never both: the View's 서식 | 원문 switch, the one part a Markdown document uses (`DocumentFormSwitch`), turns that tab between the two in place, where it stands, focused, with the agent that opened it (`view_show_as`), and an open of either form turns the tab the file already has, an agent's included: its `hide file open` and `--source` turn the View the file has rather than placing a second one (`agent_turn_to_page` and `agent_page_to_turn` in `hide-core/src/runtime/html_views.rs`).
A source with unsaved work does not turn into its page, which would show the saved file: the switch says to save first, and an agent's open of the page is refused `source_unsaved` before anything moves.
⌘-click (Ctrl off macOS) still hands the file to the system's default application ([terminal.md](terminal.md), Terminal links).

## File document toolbar and Markdown

Web owner: `web/src/Editor.tsx`, `web/src/viewers/FileViewer.tsx`.

The central file surface uses one document toolbar, preserving the tab strip and Explorer.
The current folder and filename give context; Find uses the platform's native find bar, Wrap changes the source text container, and reveal actions target Explorer and Finder.
Unsaved drafts and the existing read-only/conflict notices remain visible in every mode.
Diff tabs retain their own viewer, with the same Wrap toggle.

The core names each open file's kind (text, markdown, image, pdf, binary), and the overlay picks the adapter from it; the toolbar is the same bar in every kind, with controls a kind cannot use taken away rather than left dead.
A PDF (recognised by its signature whatever its name) shows in a continuous, width-fitted, text-selectable, non-editable view.
Its toolbar keeps the breadcrumb and the two reveals, shows Find disabled with the reason that Find is unavailable for PDF, and hides Wrap, the Markdown mode group, and Unsaved, which a PDF can never earn.
A PDF that cannot be decoded, cannot be read, or is password-protected shows a `PDF unavailable` state with the reason under the same toolbar.
An image hides Wrap as well; a file that is not UTF-8 shows a `Preview only` state explaining the file type cannot be shown as text, and keeps Wrap disabled beside a disabled Find.
An image opens whole inside its display and never larger than its own pixels; an image that does not decode shows the `Image unavailable` state.

An image or a PDF zooms the way a browser page does, from 25% to 800% of the size it opened at.
A trackpad pinch, or a mouse wheel with Ctrl held, zooms around the pointer, so the point under it stays there while the content can still scroll that far.
While its display holds the keyboard (after a click in it), ⌘= and ⌘- step through Chrome's zoom levels around the middle of the display and ⌘0 returns to the size it opened at; the same chords size a text document's text and a terminal's, as before.
A zoomed document scrolls with the trackpad or wheel, and a zoomed image also moves under a drag, with the grab cursor while it can.
A PDF page is drawn again at the scale it is shown at and the screen's pixel density once the pinch or keys have rested, so it stays sharp; until then the page already drawn is stretched.
Only the pages in view and one view either side are drawn, ten at most, and a page that leaves gives its drawing back.
The zoom belongs to the display showing the file: nothing on screen reports it, another display of the same file keeps its own, and opening a file, or a preview moving to another file, starts at the fit.

Markdown files show the centered Live/Source choice, and Live is the default; an HTML file's View shows the same switch, the one part both use (`DocumentFormSwitch`), as below.
Both are editors over the same draft: Live draws the formatting in place and hides the markup on every line the caret is not on (the way Obsidian's Live Preview does); Source is the monospaced editor with its line-number ruler and Wrap toggle.
Live reads as a page: the interface's sans-serif font at 15 px on a 1.4 line, 1.6 in a Korean, Chinese or Japanese interface, one column 540 to 840 px wide (the display less 80 px each side) centred in the display, Korean words kept whole where a line wraps, no line numbers and no current-line band.
The room between blocks is the blank lines that part them, each drawn at the height of what it stands for (`gap`, `web/src/editor/markdownLive.ts`): 1em between two blocks of words, two thirds of that under a heading, 2em after a list or a table, and above a heading the room its level asks (3em, 2.5em, 2em, then 1.667em), the wider of the two where both ask; a second blank line is 1em, and a heading takes no room of its own.
Headings take the text colour at weight 600 and differ by size alone (26, 20, 17 and 15 px, then 13 px for the fifth and sixth, the sixth muted), with no line under any of them.
List items stand 5 px apart behind a mark in the words' colour (a disc, a circle, then a square by depth); a done task is crossed out and muted; a quote stands behind a 4 px bar in the muted text colour; inline code is its fill alone; a fenced block's corners are 8 px and its lines denser; a table stands in a hairline frame with 8 px corners and a filled header row in the text's weight 600.
A leading YAML frontmatter block shows in its own pane above the body, up to eight lines tall before it scrolls inside itself, as a list of properties lined up with the body's text: the `---` lines, the colon after each key and the quotes around a value are hidden, keys sit in a muted column, a one-word value (`draft`, `high-risk`) is a chip and a path is monospaced.
While the pane holds the keyboard, the line the caret is on shows its source, so editing a property edits the text the file holds.
The core owns mode and wrapping per open file tab, and wrapping per open diff tab; another tab has independent choices, returning to a tab restores them, and a new tab, close/reopen, or app restart starts Live with wrapping on.
A save changes only what was edited: every line nobody touched keeps the end the file gave it (`\r\n`, `\n` or a lone `\r`; `web/src/editor/lineEnds.ts`), on every system, in Live, in Source, in the frontmatter pane and in each View of the document, and an undo gives a removed line its own end back.
A new or pasted line ends as the line it was made at does, else as the one above it, else as the file's first line did, and in an empty file with `\n`; a file with mixed ends stays mixed, and a last line without an end gets none.
Only when another View edited the document in between does a line an undo brings back take its neighbour's end instead of its own.
A file whose line ends another tool rewrote is followed as any change on disk, and a stored draft that differs from the saved file in its line ends alone holds no edit and is dropped.
Autosave captures its file identity when scheduled so a subsequent tab selection cannot redirect the write.
Closing a file tab carries that tab's matching pending save in the same close intent, and the tab remains open with a visible error if the exact path and contents cannot be saved.
The editor retains only its latest unacknowledged draft while older core snapshots arrive, preventing a snapshot echo from moving the caret or replacing newer input.

In the Live view, the line holding the caret, and every line a selection crosses, shows its source; a fenced code block is one unit, so a caret anywhere inside it shows both fences.
Markup hides again the moment the caret leaves, with no animation.
Headings hide their hashes; bold, italic, and strikethrough hide their delimiters, and emphasis is read as CommonMark with the [CJK-friendly amendment](https://github.com/tats-u/markdown-cjk-friendly/blob/main/specification.md), so a run closed after punctuation with Korean, Chinese or Japanese right behind it is still bold (`**원칙 지도(18번)**도`), by the one grammar every Markdown surface reads, the phone's and the plain-words preview's included (`web/src/markdownSyntax.ts`); inline code and fenced blocks use the editor's monospaced font, inline code on its own ground inside a hairline and a fenced block as one box with a hairline around the whole block, never one per line, its opening fence drawn as the block's head row with the language and `복사`, as Desk's answers draw it (Doop N 1 나); the code lines wrap as the editor's other lines do; unordered markers draw as a bullet and ordered markers keep their digits; the view, an editor and a read-only text drawn by it alike (Desk's answers, the session beside Desk, an issue's body), draws an item's lead as a mark of one width and hangs the item's wrapped lines under its words, nested items one step further in (`listItem`, `web/src/editor/markdownLive.ts`), and a task's checkbox stands in its mark's place; on the line the caret is on the editor keeps the lead as text the caret goes into, in the same box, so the words do not move; a quote indents behind a bar and hides its `>`; a link shows its text in the accent color with the brackets and URL hidden, its words kept when they are an address themselves, a bare address and an `<address>` read as links too, and words in brackets with neither an address nor a definition of that label (`[░░░░]`, a terminal's bar) are no link and stay as written, as CommonMark reads them; struck words are crossed out and muted; a `---` line between blocks draws as a rule across the column and shows its source under the caret.
Footnotes and inline HTML other than `<img>` (`<br>`, `<kbd>`, `<sub>`) are not drawn: they stay monospaced source, editable in place, and a parse the view cannot use leaves the whole document monospaced with the reason in a notice while typing continues.
A GFM table at the top level of the document is drawn as a table, read-only, by the renderer the phone and a pull request's card draw tables with (`web/src/mobile/markdown.tsx`): a header row in the subtle text colour and medium weight, a hairline under it and between rows, no outer frame (a file document draws its own frame and header, as above), and each column aligned as the delimiter row says (`:---` left, `:---:` centred, `---:` right, `---` left).
A table takes the width its text needs, up to the column; past that each cell wraps inside its own column: a word of prose stays whole, Korean words included, while inline code, a link and a bare address break anywhere, so a long path, hash or URL wraps inside its column; only a long token in plain prose can make the table wider than the column, and then the table scrolls sideways inside its own box, never the page: the table never widens the column it sits in, so every other line still wraps at the column's edge (with-hide/hide#3858).
A cell draws its emphasis, code, strikethrough, links, an escaped `\|` as a pipe (inside code too, as GitHub reads it), and `<br>`, `<kbd>`, `<sub>` and `<sup>`; an empty cell keeps its column, a short row is filled with empty cells, and a cell past the header's count is not drawn, as GitHub draws it.
Like a Mermaid diagram it is one unit: a selection anywhere in it, edges included, shows its source, a plain press on it puts the caret at its first line, and the table is drawn again the moment the caret leaves, so a table's text is selected once its source shows; a link in a cell opens as below, a relative file inside the checkout as a tab, and a picture in a cell is a link to its own address, as a pull request's body draws it.
A table inside a quote or a list item stays source, and a table is drawn however many rows it has, inside the 256 KB Live bound; the read-only Live text of an issue body or a Desk reply draws a table the same way and never shows its source, so text inside a table there cannot be selected by dragging.
An HTML block at the top level of the document is drawn as its rendered HTML, a Markdown image `![alt](src "title")` and an inline `<img>` as the image, and the Live text of an issue body (read-only, never revealing source) draws them the same way.
Like a fenced code block, a block is one unit: a selection anywhere in it, edges included, shows its source, and an image shows its source while the caret is on its line.
A file opens with the caret at 0, which the operator did not put there, so a block or image there stays drawn until the operator first moves the caret or edits; every other mark follows the caret from the start.
An HTML block inside a quote or a list item, a comment, and a block with nothing visible left after cleaning stay source.
A fenced block at the top level of the document whose language is `mermaid` is drawn as its Mermaid diagram, centred and never wider than the column, in the interface's colours, and drawn again when Light, Dark or the colour theme changes; it is one unit like an HTML block, so a selection anywhere in it shows its source.
Mermaid loads the first time a document has a diagram to draw, the diagram takes no room until it is drawn, and one Mermaid cannot read (or longer than 50,000 characters) shows its source as a code block under one muted caption line, `그림으로 그리지 못함: <Mermaid's first line of explanation>`, and a diagnostic-log line.
Mermaid runs at its strict security level and its picture is cleaned by DOMPurify again before it is drawn, so a label cannot run a script or load anything; a fence inside a quote or a list item, or with nothing between its fences, stays code.
An empty Markdown file is an empty Live editor with the caret in it.
In the editor links open on modifier-click only (⌘ on macOS, Ctrl elsewhere, so Ctrl-click on macOS and the Windows key elsewhere open nothing), a Markdown `[text](url)` link, a reference link at its definition's address, an `<address>`, a bare address (a `www.` one over https and an e-mail address as `mailto:`), a link in a table cell and a link in drawn HTML alike, an address inside a link's words opening that link: HTTP(S) and `mailto:` handed to the operating system as a ⌘-click on any link is ([terminal.md](terminal.md), Terminal links), a relative file inside the current checkout as a tab, and anything else (a path outside the checkout) as a diagnostic-log line; a plain click places the caret, and a drawn link never navigates the page.
A read-only text drawn by the same view (`reveal: false`: a session's conversation, beside Desk or in a pane, Desk's own conversation, an issue's body, a mission's report) draws an `<address>` without its `<` and `>`, as the phone does, draws a link it has nothing to open for (a file path in a text with no checkout, an undefined reference) as its words, and opens every one of those links by the terminal's link rule ([terminal.md](terminal.md), Terminal links): a plain click inside Hide, as a browser display of the Workspace in front or, in a bot's room, of the desk of the thread it shows, or the room's own outside a thread (the default browser where no Views are in front), and ⌘-click (Ctrl off macOS) in the default browser; a link is drawn blue and underlined with a hand pointer over its words, and the plain click opens only on the words drawn as a link and only when the press stayed put, so a drag, wherever it begins, the second click of a double-click, a shift-click and a click beside the words open nothing (`clickOpens` in `web/src/editor/markdownLivePlugin.ts`, the link rule `enclosingLink` in `web/src/editor/markdownLive.ts`, which the phone shares).
Drawn HTML is cleaned by DOMPurify on an allowlist (paragraph, heading, list, table, `<a>`, `<img>`, `<details>` and the like; `align`, `width`, `height`, `alt`, `title`, `colspan`, `rowspan`): no `script`, `style`, `iframe`, `object`, `form`, event handler, inline style or script URL survives, and a link keeps only an http(s), `mailto:`, `#fragment` or relative address.
A link in drawn HTML opens as above (a relative file inside the checkout opens as a tab) and never navigates the page itself.
Images load from three places only.
A relative path (or one starting with `/`, taken from the checkout root) resolves against the document's folder and loads through the same file-bytes path an image View uses, so it works for a checkout on a connected device, and only inside the checkout in front; a path that leaves it, or a file that is not a png, jpg, gif, webp, avif, bmp or svg, is not loaded.
An `https:` address loads in the browser with no referrer.
A `data:image/*` address loads because it names its own bytes and opens no connection; it counts against the byte cap.
`http:`, `file:`, protocol-relative and every other scheme are not loaded, and an issue body, which has no folder, loads `https:` and `data:` images only.
An image that is not loaded, fails, or has not answered in 8 seconds (the request is cancelled) shows its alt text (its file name when it has none) in the muted caption size, with no banner; until then it takes no room.
An `https:` image and an image of the checkout are each a link to their own address, drawn or as their alt text, as a pull request's body draws a picture: a press opens it as any link opens (below), a read-only text on a plain click and the editor on a modifier-click, a checkout image as its file's tab; one inside a link opens that link and is no link of its own, and a `data:` image is none (`drawImage` in `web/src/editor/markdownLivePlugin.ts`).
A file that opens at its first line stays there while blocks and images above the fold are drawn and load; the first wheel, key, touch, caret move or edit ends that.
One Live text loads at most 64 images, 32 MiB of file and data bytes and 8 MiB for one file; past a cap the image shows its alt text and the diagnostic log records the crossing once.
A drawn block or image keeps its DOM, and its image, while the edit is outside it.
A document over 256 KB opens in Source with Live disabled and a notice that Live preview is off for files over that size, because Live re-parses the whole document after each edit.
That re-parse runs off the main thread, one at a time, with a burst of keystrokes coalescing into at most one more; attributes are re-applied only over the region whose plan changed.
No re-parse lands while an IME composition is marked, so composed input is not interrupted.

In both modes a Markdown document answers list-editing keys the same way: Enter after an item's text starts the next item with the same marker or the next number; Enter or Backspace on an empty item removes its marker and leaves the list; Tab and Shift-Tab move an item one level, with a numbered item counting in the column it joins and the column it left renumbering from 1; a lone `1. ` line stays as typed on Enter because it may be text.
None of this runs while a composition is marked, and a task box is not treated as a list item.
The text that results is ordinary Markdown, with nothing hidden or special in it.
