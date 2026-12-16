# Ask with a hotkey: the press, the pick and the small window

- Code: `desktop/src/main/ask/`, `desktop/src/main/tray.ts`, `desktop/src/preload/ask.ts`, `desktop/src/preload/pick.ts`, `desktop/static/pick.html`, `desktop/static/pick.js`, `desktop/static/pick.css`, `web/src/hostAsk.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## The switch and the resident app

Desktop owner: `desktop/src/main/ask/hotkey.ts` (`AskHotkey`, `AskSwitch`), `desktop/src/main/menu.ts` (`askHotkeyItem`), `desktop/src/main/tray.ts`, `desktop/src/main/index.ts`.
Web owner: `web/src/settings/LabsTab.tsx`, `web/src/askHotkey.ts`.

Ask with a hotkey lets the operator press a chord anywhere, pick what is on the screen and ask Hide about it.
The chord is ⌘⇧Space on macOS and Ctrl+Shift+Space on Windows.
It is off until the operator turns it on in [Settings › 실험실](settings.md#labs), the one place that offers it while it is off (operator decision, 2026-12-15: only people who turn it on themselves have it, until it is steady enough for everyone); the choice is kept in `ask-hotkey.json` in the profile, its one owner, and taken again at the next launch, so someone who had it on keeps it.
While it is on, the checkable `⌘⇧Space 단축키로 묻기` item stands under Settings in the app menu (Windows: in the tray's menu too) and turns it off from there, and Settings follows; the item for the arrow a background press shows ([ask-window.md](ask-window.md#acting-inside-another-app-hide-app)) stands under it.
While it is off the app has nothing of it: no item in a menu, no tray icon, no chord, no window made ahead, no run of agent-desktop, no permission asked for, and `hide app` is refused `host_unavailable`, saying where it is turned on; turning it off takes the overlay and the small window away at once, and with them the arrow and every question that waits for the operator's word before Hide uses the screen (`AskSwitch`, the one switch all of it asks; `AskHost.turnOff`, `Takeover.off`).
When another app already holds the chord the switch goes back to off, stored off, and its row in Settings says why; at a launch, where no one is looking at Settings, a system notification says so (`ask.hotkey_taken` in the host log).
Only Windows says so: macOS gives one chord to two apps and refuses neither, so there the switch turns on (measured on 15.1).
A choice that cannot be kept (a full disk) holds until the app closes and is left in the host log (`ask.hotkey_store_failed`).
The app stays running when its last window closes on macOS, as a Mac app does, and on Windows and Linux only while the switch is on, so the chord answers with no window open (operator decision, 2026-12-15): on macOS the Dock icon opens a window again, and on Windows and Linux a tray icon does, with `Hide 열기` and the switch together, then a line and Quit with `Ctrl+Shift+Q` beside it, the app menu's chord (Doop ⑦).
With the switch off, Windows and Linux show no tray icon and closing the last window quits the app, as before the switch existed; turning the switch off with no window open quits it at once, and turning it on brings the tray icon (`staysWithoutWindow`, `desktop/src/main/resident.ts`).
Quitting from the menu or the tray still quits, and a ready update is installed when the last window closes on macOS and Windows, as quitting would; the pick's own windows waiting (the overlay, the small window between picks) do not count as open. A Linux package installs only through Restart, which asks for a password.
Linux has no chord this round: no Labs page, no menu item, no reader in its package ([INSTALL.md](../INSTALL.md#what-each-system-supports)).

## The press and the pick

Desktop owner: `desktop/src/main/ask/askHost.ts` (`AskHost`), `desktop/src/main/ask/pick.ts`, `desktop/src/main/ask/pickPage.ts`, `desktop/src/main/ask/capture.ts`, `desktop/src/main/ask/stack.ts`, `desktop/src/main/ask/coords.ts`, `desktop/static/pick.*`.

A press puts Hide's face beside the pointer at once, with `무엇을 볼까요?` beside it, and leaves the screen as it is: nothing dims and nothing is picked yet (measured 2026-12-15 with a still pointer: on screen within 0.1 s in 30 of 30 presses on macOS and on Windows).
The small window takes the keyboard at the same moment, folded: it draws nothing and lets every mouse event through to the overlay under it, so the first drag and the first key after the face shows are Hide's, never the app's under it.
What the press takes of the screen comes in behind the face: one picture of every display, the window list, and every window's own picture in one capture.
The order is each system's own (measured 2026-12-15).
On macOS the overlay takes the mouse first, drawing nothing, then the displays' picture starts and the face shows 40 ms after it, since macOS 15.4 and later put a window that asked to be left out of captures into them all the same, and a face shown at once was in 6 of 6 pictures; on Windows a capture holds the app for about 0.1 s, so the face shows first and the picture after it, the overlay left out of captures (`setContentProtection`), which Windows keeps.
The small window is left out of every capture of its press until the pictures are in.
On macOS the window list is CoreGraphics' own on-screen list, front to back, read by the system's `osascript` in about 0.03 s (agent-desktop's `list-windows` took 0.5 s and is not in stacking order); on Windows it is agent-desktop's, which is.
Once the list is in, the overlay draws a thin outline round the window under the pointer, and once that window's text is read, round the element under it; a window is read when the overlay first outlines it, so an app slow to its first read is woken then (on macOS an Electron or Chromium app builds its tree on that read, through `AXManualAccessibility` / `AXEnhancedUserInterface`, about 2 s; on Windows UI Automation has no such switch), and a window the pointer never visits is never read.
On Windows a small window is identified by the reader's normal response, even when the first read of just the browser frame was slow.
A large window takes one read unless the focused page is still an empty, zero-size placeholder inside the browser frame.
On Windows a newly opened Chromium window that is fully covered can keep returning just the frame, even after a fresh pick.
In Edge, uncovering the page once let the same reader see its fields without giving the browser focus, and they stayed readable when covered again.
Hide leaves the window where it is.
If the page is still missing at the deadline, Hide returns the frame marked incomplete.
An agent that gets only the frame after `hide app read` should tell the operator it could not read the page and ask them to uncover it before trying again.
A field missing from that read may still be on the page.
Other hidden pages do not delay a read.
A Chromium window on Windows with only a few parts, such as a sign-in form, reads as one whose page is not built yet: it is taken once it reads the same twice with a page of some size, in about a second the first time and as any window after that, and a small tree with no evidence of a focused page or a complete native window at the deadline is a failed read (`readWindowTree` in `desktop/src/main/ask/windowTree.ts`, the one way a pick, an act and a screen step read a window).
Each bundle records when its tree was read (`readAt`) beside the press (`capturedAt`), since what changed in between is in the text and not in the picture.
A window pick's picture is that window alone as it was drawn at the press, whatever stood in front of it, cut to its visible frame (on Windows the system's picture holds the invisible resize border too) and never enlarged past the window's own pixels; an element pick cuts that same press-time window picture further to the element's visible bounds; a window the press took no picture of has none, never a cut of the screen with other windows in it; a region's picture is the screen there at the press.
A click, a drag or the first key picks, and the face unfolds into the small window there with the caret in its box (`AskUpdate.folded`); only then does the rest of every display dim (`--scrim`, following the OS light/dark theme), the pick clear with a 2 px `--primary` edge (`--radius-lg` on macOS, `--radius-md` on Windows) and its primary tag (`<앱> · 창`), above the pick, or below a region or an element whose small window stands above it.
An edge that would fall outside its display, such as a full-screen app's or a maximized window's, is drawn just inside it, with the tag inside the window's top left, so all four sides and the name stay in sight; the picked rectangle and its picture stay what they are.
Hide's own windows (the main window, the overlay, the small window) are never picked, and a pick offers the 16 frontmost windows at most (the rest are counted in the log); pictures are kept only for those.
A capture that has not answered in four seconds holds no press, and while one hangs no other of its kind starts, so a stalled capture never stacks up or gives a later press its picture.
The overlay's windows and the small window are made when the switch is turned on, and the small window's page loaded from the core as soon as one answers, so a press only shows them: made at each press they took about 2 s on Windows, and a drag in that time reached the app under them.
Every pick uses the same overlay windows: one made again after each pick drew its first face 0.1 to 0.3 s later.
When a pick ends (Escape, send, close) the overlay lets the mouse through at once, its page draws nothing and says so, and then it is put away: macOS hides it, and Windows leaves it on its display, unseen (`setOpacity(0)`) and letting every mouse event through, since a non-focusable transparent overlay there that was hidden and shown again, or moved back from outside the displays, no longer got the left button's press (measured 2026-12-15), and showing a hidden one takes 0.17 s.
A press whose overlay has not shown, or whose small window has not drawn, within 8 s ends, gives the keyboard back and says so (`READY_DEADLINE_MS`); an overlay whose page went ends its pick the same way and is made again at the next press.
A display added, removed or changed in size or scale ends a pick under way and puts the small window away, since every place in the pick was of the displays before; a change of the work area alone (the Dock, a menu bar) does not.
So while the switch is on, Windows keeps an unseen window over each display; a game in exclusive full screen is not promised the hotkey ([INSTALL.md](../INSTALL.md#what-each-system-supports)).
Leaving a display's overlay (for another display, or the small window over it) drops that overlay's outline.
The overlay windows are made again when a display is added, removed or changed, and destroyed when the switch is turned off or the app quits.

| Operator does | What happens |
| --- | --- |
| Moves the pointer | The face follows it, on the pointer's other side at a display's right or bottom edge, and the window under it, then the element once that window is read, has a thin outline: a 1.5 px `--primary` border with a quiet tag (`<앱> · 누르면 창 전체`; an element's `<종류> · <짧은 이름>` for named controls/headings/links/images, else `<종류> · 누르면 이것만`, with `--primary` at `--opacity-selected-fill`). Elements are hit-tested in memory against the window's tree (smallest visible meaningful element containing the point, ties to the deepest, unnamed window-sized layout wrappers skipped, inner text absorbed into atomic controls/headings/paragraphs, DIP scale-corrected on 125%/150% displays); an app exposing no elements keeps the window's outline |
| Types without picking | The first key picks what is outlined at that moment, the element or the window, and the small window unfolds beside the pointer with that key in its box; the box is the one that had the keyboard from the press, so the first Korean syllable composes whole. With nothing outlined (the bare desktop, or before the window list is in) the words alone stay, and the box says `물어볼 곳을 골라 주세요` until a click or a drag picks; nothing is ever picked for them by guess |
| Clicks | What the overlay outlined there is picked, an element or its window (the page names it and its window, and the app does not test the point again in other units, so at an edge at 125 % or 150 % the click picks what was outlined; an element that left its window's list before the click, or that Windows' frame leaves nowhere on the screen, voids the pick, and the chip asks to pick again rather than send the earlier pick or the window). A click before the window list is in unfolds the small window there at once, and its window is decided later, once: when the list is in, and on Windows the windows' visible frames too (the list's bounds reach past what is seen), so one beside a window is never that window's. A click on no window picks nothing: what was picked stays, and a small window that only it unfolded folds again, its words kept |
| Drags | The face follows alone and the dragged rectangle is the live clear cutout (dashed edge, `W × H` tag beside it); an unfolded small window folds while the drag runs, its words kept. Releasing picks it as a region, whose window is the one the drag started on, else the frontmost it reaches into, else none: a region over the bare desktop is its picture alone; on Windows that waits for the visible frames, as an early click does. A drag begun before the window list is in is taken all the same |
| Clicks or drags again before sending | The new pick replaces the old one, after the chip's `✕` too: the words stay, the picture and the chip change, and the small window moves beside the new pick. It gives the small window the keyboard back if something took it, and nothing else does: a picture or a text coming in later never moves the caret |
| Presses Escape | The overlay and the small window both go and the keyboard goes back to the app that had it: on macOS the small window is a panel that never made Hide the active app, and on Windows it is minimized, which gives the foreground back to that app (hiding left the keyboard with the unseen window, and letting go of it handed it to whatever stood topmost); what was typed is there at the next press |
| Presses the chord again while picking | Nothing; the pick that is up stays |

While the overlay is up, the apps under it neither scroll nor resize, by design: the pick is of the moment of the press.
Escape belongs to the pick from the press until the pick ends, wherever the keyboard is.
Every end of a pick (Escape, the small window's close or its `endPicking`, the switch going off, quit) stops what is still being read for it.
When the overlay, the small window's page or the window list cannot be had, the pick ends, a system notification says so, and the next press makes them again.
The small window opens where the operator picked, on that display: over a window, from where the face stood beside the pointer; beside a region or an element, clear of it on the side nearest the pointer that has room for the card with its picture, so the card never changes sides as the picture comes in.
A quit waits, at most three seconds, for the pick's children to exit and the reader's state to go, in the same wait the browser control's cleanup holds; a stop that runs out of time is logged and the next start clears what it left.
The pick ends when the page says the question went out (`endPicking`): the overlay goes, the app under it takes the mouse at once, and the small window stays for the answer in the Space it was asked in; the chord starts a new pick.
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
The read becomes one versioned bundle (`web/src/hostAsk.ts`, `AskBundle` v2): the app and window title, the page's address when an address field shows one, the element with the keyboard and its draft, the text in reading order with its role and its bounds on the screen and in the window, the elements that can be pressed or typed into with their refs and actions (every control, every entry of a list and anything else the reader says takes a click, one with no name called by the words in it; a part with no name that fills an entry (90% of its width and height; the largest such part) is that entry, pressed where a click on it lands, a smaller one is listed by itself, a wrapper or a pane with no name is pressed through what it holds, and a line keeps a ref only for an element listed), whether each piece showed on the screen at the press, and the picture (the window's own, the picked element's crop, or the region's, with the screen area it shows, its scale, where it came from, when it was taken and whether it shows all of the pick).
An element pick (`kind: "element"`) adds `picked` with its role, name, optional ref, reading-order text subtree, screen and window bounds, whether it was `fullyVisible`, its subtree in `pieces`/`elements`, and the window's URL when present; browsers (Chromium/Aside) expose web elements (heading, paragraph, link, button, table, list, image description, landmark) through the accessibility tree without requiring a browser debugging port.
On Windows Chromium's tree lists a heading as text with the subrole `heading`, which the pick reads as the heading, and lists no paragraphs.
Text is named `문단` only where the tree gives the paragraph role, and `글` otherwise: the reader never says how many lines a text holds, so the pick never calls it one line (Conductor decision, 2026-12-15).
A region adds its rectangle in screen and window coordinates and keeps only what lies in it, each piece marked `full` or `partial` with the share it covers; a partly covered element is given whole at confidence 0.5, since this round reads no word positions.
A list the app reports rows of says how many were read of how many, and a list inside web content says it holds only what the app has loaded, since a virtualized list has more beyond it.
In a region, an element with no place on the screen cannot be shown to lie in it and is left out (`dropped.unplaced`); a region where nothing is left and with no picture is `failed` with `read`.
Past its caps (16,000 characters of text, 80 elements, and last 120 KiB of the text a conversation is handed, well under the core's 128 KiB) the bundle drops what did not show first, from the top of the text and the end of the elements, then the oldest lines and the last elements, and counts each drop; a text past its own cap keeps its start within the cap, and the cut is counted.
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
That room belongs to what lies under it: the window takes the mouse only while the pointer is over the card, and hands every other mouse event to the window below (`CardPointer`, `setIgnoreMouseEvents`), whichever app has the keyboard; folded, and while a drag runs, it takes none at all (`pass`).
The host reads where the pointer is every 40 ms while the window shows, and once as it shows, so the first click on a card that came under a still pointer is the card's; the page says only where its card stands and whether a press on it is still held, which keeps a selection dragged out of the card the card's (`card`, `useCardBox` in `web/src/ask/WindowCard.tsx`).
The page cannot follow the pointer itself: macOS tells the page of a window without the keyboard nothing of it but where it came into the window (measured 2026-12-15).
A page that did not load or crashed is not kept: the pick ends and the next press makes the window again.
The screen mini's window is the same.
The card is 382 px wide with its edge, opens where the operator picked (above) and stays on the screen, above the overlay while the pick is up, over a full-screen app too; only the shadow's room may reach past the screen's work area.
It unfolds from where the face stood (`--motion-ask-unfold`, still under reduced motion), and shows only once its page has drawn the press (`drawn`), so no earlier press's card flashes first.
Its page reaches the host only through `window.hideAsk`: `onUpdate` for each state of the pick (`choosing` while nothing is picked, `reading`, again with the press's picture once that is in, `ready` with its bundle, `failed` with `permission`, `read` or `gone`), each naming which pick of the press it is of, whether the card is `folded`, and the app's icon once the system gave it, `drawn`, `typed`, the first typing of a folded card, `endPicking`, `close`, `setHeight`, the card's height, which the host keeps between 60 and 640 px and on the screen, `openSettings`, which ends the pick (its overlay stands over every window) and opens macOS's Accessibility settings, and `openHide`, which brings Hide's window forward, made again when the operator closed it, as the Dock's or the tray's Open Hide makes it, with Hide Bot's room, where the small window's conversation is kept (the shell's `open_hide_bot` command, held until the shell holds a live snapshot, as a notification's click is).
What the page draws (the input, the chip, the answer) is its own.
