# Ask with a hotkey: the press, the pick and the small window

- Code: `desktop/src/main/ask/`, `desktop/src/main/tray.ts`, `desktop/src/preload/ask.ts`, `desktop/src/preload/pick.ts`, `desktop/static/pick.html`, `desktop/static/pick.js`, `desktop/static/pick.css`, `web/src/hostAsk.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## The switch and the resident app

Desktop owner: `desktop/src/main/ask/hotkey.ts` (`AskHotkey`), `desktop/src/main/menu.ts` (`askHotkeyItem`), `desktop/src/main/tray.ts`, `desktop/src/main/index.ts`.

Ask with a hotkey lets the operator press a chord anywhere, pick what is on the screen and ask Hide about it.
The chord is ⌘⇧Space on macOS and Ctrl+Shift+Space on Windows.
It is off until the operator turns it on with the checkable `⌘⇧Space 단축키로 묻기` item under Settings in the app menu (Windows: the same item in the tray's menu too); the choice is kept in `ask-hotkey.json` in the profile and taken again at the next launch.
When another app already holds the chord, the item stays unchecked, the stored choice is off, and a system notification says so (`ask.hotkey_taken` in the host log); nothing else changes.
The app stays running when its last window closes on every system, so the chord answers with no window open: on macOS the Dock icon opens a window again, and on Windows and Linux a tray icon does, with `Hide 열기` and the switch together, then a line and Quit with `Ctrl+Shift+Q` beside it, the app menu's chord (Doop ⑦).
Quitting from the menu or the tray still quits, and a ready update is installed when the last window closes on macOS and Windows, as quitting would; the pick's own windows waiting hidden (the overlay, the small window between picks) do not count as open (`desktop/src/main/resident.ts`). A Linux package installs only through Restart, which asks for a password.
Linux has no chord this round: no menu item, no reader in its package ([INSTALL.md](../INSTALL.md#what-each-system-supports)).

## The press and the pick

Desktop owner: `desktop/src/main/ask/askHost.ts` (`AskHost`), `desktop/src/main/ask/pick.ts`, `desktop/src/main/ask/pickPage.ts`, `desktop/src/main/ask/capture.ts`, `desktop/src/main/ask/coords.ts`, `desktop/static/pick.*`.

A press takes the screen as it is at that moment, like a screenshot: the windows front to back (agent-desktop's `list-windows`) and one picture of every display, taken before anything of the app's own is drawn, and every window's own picture in one capture started at the press.
The overlay and the small window show once the list and the displays are in, and the window pictures come in behind them (on Windows a dozen took about 3 s, and the first keys went to the app behind while the press waited); the overlay is kept out of every capture, and the small window until the pictures are in (`setContentProtection`).
A window pick's picture is that window alone as it was drawn at the press, whatever stood in front of it, cut to its visible frame (on Windows the system's picture holds the invisible resize border too) and never enlarged past the window's own pixels; an element pick cuts that same press-time window picture further to the element's visible bounds; a window the press took no picture of has none, never a cut of the screen with other windows in it; a region's picture is the screen there at the press.
The front window's accessibility tree is read immediately at the press, so an app slow to its first read is woken then (on macOS an Electron or Chromium app builds its tree on that read, through `AXManualAccessibility` / `AXEnhancedUserInterface`, about 2 s; on Windows UI Automation has no such switch and the first read is simply slower), while the small window already has the keyboard; other pickable windows are read lazily on first hover, which is where a background app's first read starts (KakaoTalk on Windows: 2.8 s) so slow background trees (measured > 400 ms warm on Windows Slack/Aside and large macOS pages) never stall the serial reader queue ahead of what the pointer visits. Each bundle records when its tree was read (`readAt`) beside the press (`capturedAt`), since what changed in between is in the text and not in the picture.
Then a dim (`--scrim`, following the OS light/dark theme) covers every display, the frontmost window stays clear with an outside 2 px `--primary` edge (`--radius-lg` on macOS, `--radius-md` on Windows) and its primary tag (`<앱> · 창`), and the small window opens beside it (Doop redesign ①).
Hide's own windows (the main window, the overlay, the small window) are never picked, and a pick offers the 16 frontmost windows at most (the rest are counted in the log); pictures are kept only for those.
A capture that has not answered in four seconds holds no press, and while one hangs no other of its kind starts, so a stalled capture never stacks up or gives a later press its picture.
Which window stands in front of which is the screen's own order: on Windows the order agent-desktop lists, on macOS CoreGraphics' on-screen list read by the system's `osascript` (numbers only), since agent-desktop's macOS list is not in stacking order and may name no window as focused.
The overlay's windows are made when the switch is turned on and kept hidden until a press, so a press shows them in about 0.2 s; made at each press they took about 2 s on Windows, and a drag in that time reached the app under them.
Leaving a display's overlay (for another display, or the small window over it) drops that overlay's outline. When a pick ends (Escape, send, close), the shown overlay windows are destroyed rather than hidden and reused (on Windows a non-focusable transparent overlay stops receiving left-button `mousedown` after hide/show), and fresh hidden overlay windows are pre-created immediately for the next press while the switch stays on.
They are made again when a display is added, removed or changed, and destroyed without re-creating when the switch is turned off or the app quits.

| Operator does | What happens |
| --- | --- |
| Types | The letters go to the small window from the first key: the overlay never takes the keyboard (a non-activating panel on macOS, a window that cannot be focused on Windows), only the mouse |
| Moves over an element | Hit-tested in memory against the press-time tree (smallest visible meaningful element containing the point, ties to the deepest, unnamed window-sized layout wrappers skipped, inner text absorbed into atomic controls/headings/paragraphs, DIP scale-corrected on 125%/150% displays): outlined with a 1.5 px `--primary` border, `--primary` at `--opacity-selected-fill`, and a quiet tag beside it (`<종류> · <짧은 이름>` for named controls/headings/links/images, else `<종류> · 누르면 이것만`) |
| Clicks an element | The element the overlay outlined there, in the front window or another, becomes the picked target (the page names it and its window, and the app does not test the point again in other units, so at an edge at 125 % or 150 % the click picks what was outlined; an element that left its window's list before the click, or that Windows' frame leaves nowhere on the screen, voids the pick, and the chip asks to pick again rather than send the earlier pick or the window): it stays clear with its primary tag, the small window follows beside it, and the chip names the element |
| Moves over another window without loaded/exposed elements | Triggers a one-time lazy snapshot of the window the overlay names there and outlines the window with its app's name and `누르면 창 전체`; apps exposing no elements fall back silently to window/region picking |
| Clicks another window (outside elements or with none) | That window is picked: it stays clear and the small window's chip names it |
| Drags | While dragging, the dragged rectangle becomes the live clear cutout (dashed edge, `W × H` size tag beside it); releasing picks it as a region whose window is the one the drag started on |
| Presses Escape | The overlay and the small window both go and the keyboard goes back to the app that had it (on macOS the small window is a panel that never made Hide the active app; on Windows the window under it is brought forward); the small window is hidden, not closed, so what was typed is there at the next press |
| Presses the chord again while picking | Nothing; the pick that is up stays |

While the overlay is up, the apps under it neither scroll nor resize, by design: the pick is of the moment of the press.
Escape belongs to the pick from the press until the pick ends, wherever the keyboard is: one pressed while the screen is still being taken cancels the press, and nothing shows.
Every end of a pick (Escape, the small window's close or its `endPicking`, the switch going off, quit) stops what is still being read for it.
When the overlay or the small window's page cannot be shown, the pick ends, a system notification says so, and the next press makes them again.
The small window follows the pick: another window or a region places it beside the new target by the same rule, on the display the new target is on.
A quit waits, at most three seconds, for the pick's children to exit and the reader's state to go, in the same wait the browser control's cleanup holds; a stop that runs out of time is logged and the next start clears what it left.
The pick ends when the page says the question went out (`endPicking`): the overlay goes and the small window stays for the answer.
A press with no core attached does nothing but log `ask.refused`.
Every press is an `ask.press` line in the host log, and the small window's keyboard an `ask.window_focus` line, so a press that changed nothing on the screen still shows there.
A second launch of an unpackaged build with `--hide-ask-press` presses in the running one, for a live check that cannot type the chord; a packaged app ignores it.

## Reading the pick

Desktop owner: `desktop/src/main/ask/agentDesktop.ts`, `desktop/src/main/ask/bundle.ts`.

Each window is read once per press by the agent-desktop CLI the app ships (pinned in `contracts/agent-desktop.json`, [BUILD.md](../BUILD.md)), run by the app itself as a short child, at a depth of 60, since a chat app's composer sits 24 to 26 levels down.
The app never runs it from an agent pane, whose program macOS would hold responsible for the permission instead, and hands it only the account's folders, PATH and language, not the rest of its environment.
agent-desktop keeps each snapshot's refs (with the names and values it read) in a state folder: each pick's is `agent-desktop-<n>` beside the profile's files, which agent-desktop creates itself, since it refuses a folder whose access list lets in another account and on Windows a folder the app made inherits its parent's, which may.
The app removes a pick's folder once its last read has exited; one a file is still held in is tried again for about 3 s, then logged without its path (`ask.reader_cleanup_failed`); a quit removes every folder of its run once the reads have exited, and logs and leaves one that stays; the next start clears what any run left.
On Windows the window list's bounds include the invisible resize border, so the app asks the system's PowerShell for each window's visible frame (DWM's extended frame) once per press, in parallel with the read and within four seconds; the bundle's window bounds and every `window` rectangle are measured from that frame, and a window it gave none for keeps the list's bounds with `frame: approximate`.
The read becomes one versioned bundle (`web/src/hostAsk.ts`, `AskBundle` v2): the app and window title, the page's address when an address field shows one, the element with the keyboard and its draft, the text in reading order with its role and its bounds on the screen and in the window, the elements that can be pressed or typed into with their refs and actions, whether each piece showed on the screen at the press, and the picture (the window's own, the picked element's crop, or the region's, with the screen area it shows, its scale, where it came from, when it was taken and whether it shows all of the pick).
An element pick (`kind: "element"`) adds `picked` with its role, name, optional ref, reading-order text subtree, screen and window bounds, whether it was `fullyVisible`, its subtree in `pieces`/`elements`, and the window's URL when present; browsers (Chromium/Aside) expose web elements (heading, paragraph, link, button, table, list, image description, landmark) through the accessibility tree without requiring a browser debugging port.
On Windows Chromium's tree lists a heading as text with the subrole `heading`, which the pick reads as the heading, and lists no paragraphs.
Text is named `문단` only where the tree gives the paragraph role, and `글` otherwise: the reader never says how many lines a text holds, so the pick never calls it one line (Conductor decision, 2026-12-15).
A region adds its rectangle in screen and window coordinates and keeps only what lies in it, each piece marked `full` or `partial` with the share it covers; a partly covered element is given whole at confidence 0.5, since this round reads no word positions.
A list the app reports rows of says how many were read of how many, and a list inside web content says it holds only what the app has loaded, since a virtualized list has more beyond it.
In a region, an element with no place on the screen cannot be shown to lie in it and is left out (`dropped.unplaced`); a region where nothing is left and with no picture is `failed` with `read`.
Past its caps (16,000 characters of text, 80 elements) the bundle drops what did not show first, from the top of the text and the end of the elements, then the oldest lines and the last elements, and counts each drop; a text past its own cap keeps its start within the cap, and the cut is counted.
A window whose text cannot be read in time is still sent, with its picture alone and `text: unavailable`; with neither text nor a picture the pick is `failed` with `read`.

## Permissions

Desktop owner: `desktop/src/main/ask/askHost.ts` (`missingPermissions`, `askPermissions`).

macOS asks for nothing at install or launch.
The first press of a launch that lacks Accessibility or Screen Recording asks macOS for both at once and shows a notification naming what is missing and where to allow it; until both are granted, every press says the same and does nothing else.
Windows needs no permission.

## The small window

Desktop owner: `desktop/src/main/ask/askWindow.ts`, `desktop/src/main/ask/cardPointer.ts`, `desktop/src/main/ask/askHost.ts` (`showAsk`), `desktop/src/preload/ask.ts`. Web owner: `web/src/hostAsk.ts` (the contract) and the page that reads `?ask=1`.

The small window is the shell's own page on the core's address, with `ask=1`, the interface language, the host and the OS in its query and the token in its hash as the main window has it.
Its system window is see-through and casts no shadow of the system's, whose drawing adds a black line around the window on macOS; the page draws the card, its corners, edge and shadow, and the system window is larger than the card by the room that shadow takes (`CARD_SHADOW`).
That room belongs to what lies under it: the window takes the mouse only while the pointer is over the card, and hands every other mouse event to the window below (`CardPointer`, `setIgnoreMouseEvents`), whichever app has the keyboard.
The host reads where the pointer is every 40 ms while the window shows, and once as it shows, so the first click on a card that came under a still pointer is the card's; the page says only where its card stands and whether a press on it is still held, which keeps a selection dragged out of the card the card's (`card`, `useCardBox` in `web/src/ask/WindowCard.tsx`).
The page cannot follow the pointer itself: macOS tells the page of a window without the keyboard nothing of it but where it came into the window (measured 2026-12-15).
A page that did not load or crashed is not kept: the pick ends and the next press makes the window again.
The screen mini's window is the same.
The card is 382 px wide with its edge and opens to the right of the picked target, else to its left, else just inside its right edge, top-aligned and kept on the screen, above the overlay while the pick is up; only the shadow's room may reach past the screen's work area.
Its page reaches the host only through `window.hideAsk`: `onUpdate` for each state of the pick (`reading`, again with the press's picture once that is in, `ready` with its bundle, `failed` with `permission`, `read` or `gone`), each naming which pick of the press it is of and the app's icon once the system gave it, `endPicking`, `close`, `setHeight`, the card's height, which the host keeps between 60 and 640 px and on the screen, `openSettings`, which ends the pick (its overlay stands over every window) and opens macOS's Accessibility settings, and `openHide`, which brings Hide's window forward, made again when the operator closed it, as the Dock's or the tray's Open Hide makes it, with Hide Bot's room, where the small window's conversation is kept (the shell's `open_hide_bot` command, held until the shell holds a live snapshot, as a notification's click is).
What the page draws (the input, the chip, the answer) is its own.
