# Ask with a hotkey: the press, the pick and the small window

- Code: `desktop/src/main/ask/`, `desktop/src/main/tray.ts`, `desktop/src/preload/ask.ts`, `desktop/src/preload/pick.ts`, `desktop/static/pick.html`, `desktop/static/pick.js`, `desktop/static/pick.css`, `web/src/hostAsk.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## The switch and the resident app

Desktop owner: `desktop/src/main/ask/hotkey.ts` (`AskHotkey`), `desktop/src/main/menu.ts` (`askHotkeyItem`), `desktop/src/main/tray.ts`, `desktop/src/main/index.ts`.

Ask with a hotkey lets the operator press a chord anywhere, pick what is on the screen and ask Hide about it.
The chord is ⌘⇧Space on macOS and Ctrl+Shift+Space on Windows.
It is off until the operator turns it on with the checkable `⌘⇧Space 단축키로 묻기` item under Settings in the app menu (Windows: the same item in the tray's menu too); the choice is kept in `ask-hotkey.json` in the profile and taken again at the next launch.
When another app already holds the chord, the item stays unchecked, the stored choice is off, and a system notification says so (`ask.hotkey_taken` in the host log); nothing else changes.
The app stays running when its last window closes on every system, so the chord answers with no window open: on macOS the Dock icon opens a window again, and on Windows and Linux a tray icon does, with `Hide 열기`, the switch and Quit in its menu.
Quitting from the menu or the tray still quits, and a ready update is installed when the last window closes on macOS and Windows, as quitting would (a Linux package's install asks for a password, so it waits for the operator's own quit).
Linux has no chord this round: no menu item, no reader in its package ([INSTALL.md](../INSTALL.md#what-each-system-supports)).

## The press and the pick

Desktop owner: `desktop/src/main/ask/askHost.ts` (`AskHost`), `desktop/src/main/ask/pick.ts`, `desktop/src/main/ask/capture.ts`, `desktop/src/main/ask/coords.ts`, `desktop/static/pick.*`.

A press reads the screen as it is at that moment, like a screenshot: the windows front to back (agent-desktop's `list-windows`) and one picture of every display, taken by the app before anything of its own is drawn.
Everything a pick attaches comes from that moment, so nothing has to follow what the apps do after it.
Then a dim covers every display, the frontmost window stays clear with a thin accent edge, and the small window opens beside it (Doop page 단축키로 묻기, frames ① and ⑧).
Hide's own windows (the main window, the overlay, the small window) are never picked.
Which window stands in front of which is the screen's own order: on Windows the order agent-desktop lists, on macOS CoreGraphics' on-screen list read by the system's `osascript` (numbers only), since agent-desktop's macOS list is not in stacking order and may name no window as focused.
The overlay's windows are made when the switch is turned on and kept hidden between picks, so a press shows them in about 0.2 s; made at each press they took about 2 s on Windows, and a drag in that time reached the app under them.
They are made again when a display is added, removed or changed, and go when the switch is turned off.

| Operator does | What happens |
| --- | --- |
| Types | The letters go to the small window from the first key: the overlay never takes the keyboard (a non-activating panel on macOS, a window that cannot be focused on Windows), only the mouse |
| Moves over another window | It is outlined, with its app's name and `누르면 창 전체` |
| Clicks another window | That window is picked: it stays clear and the small window's chip names it |
| Drags | The rectangle is picked as a region (dashed edge, its size beside it); its window is the one the drag started on |
| Presses Escape | The overlay and the small window both go; the small window is hidden, not closed, so what was typed is there at the next press |
| Presses the chord again while picking | Nothing; the pick that is up stays |

While the overlay is up, the apps under it neither scroll nor resize, by design: the pick is of the moment of the press.
Escape belongs to the pick while it is up, wherever the keyboard is, and is released when the pick ends.
The pick ends when the page says the question went out (`endPicking`): the overlay goes and the small window stays for the answer.
A press with no core attached does nothing but log `ask.refused`.
Every press is an `ask.press` line in the host log, and the small window's keyboard an `ask.window_focus` line, so a press that changed nothing on the screen still shows there.
A second launch of an unpackaged build with `--hide-ask-press` presses in the running one, for a live check that cannot type the chord; a packaged app ignores it.

## Reading the pick

Desktop owner: `desktop/src/main/ask/agentDesktop.ts`, `desktop/src/main/ask/bundle.ts`.

Each picked window is read once per press by the agent-desktop CLI the app ships (pinned in `contracts/agent-desktop.json`, [BUILD.md](../BUILD.md)), run by the app itself as a short child, at a depth of 60, since a chat app's composer sits 24 to 26 levels down.
The app never runs it from an agent pane, whose program macOS would hold responsible for the permission instead.
The read becomes one bundle (`web/src/hostAsk.ts`, `AskBundle`): the app and window title, the page's address when an address field shows one, the element with the keyboard and its draft, the text in reading order with its role and its bounds on the screen and in the window, the elements that can be pressed or typed into with their refs and actions, whether each piece showed on the screen at the press, and the picture of the window or the region cut from the press-time capture (no shadow, its scale given).
A region adds its rectangle in screen and window coordinates and keeps only what lies in it, each piece marked `full` or `partial` with the share it covers; a partly covered element is given whole at confidence 0.5, since this round reads no word positions.
A list the app reports rows of says how many were read of how many, and a list inside web content says it holds only what the app has loaded, since a virtualized list has more beyond it.
Past its caps (16,000 characters of text, 80 elements) the bundle drops what did not show first, then the oldest lines, and counts each drop.
A window whose text cannot be read in time is still sent, with its picture alone and `text: unavailable`.

## Permissions

Desktop owner: `desktop/src/main/ask/askHost.ts` (`missingPermissions`, `askPermissions`).

macOS asks for nothing at install or launch.
The first press of a launch that lacks Accessibility or Screen Recording asks macOS for both at once and shows a notification naming what is missing and where to allow it; until both are granted, every press says the same and does nothing else.
Windows needs no permission.

## The small window

Desktop owner: `desktop/src/main/ask/askWindow.ts`, `desktop/src/main/ask/askHost.ts` (`showAsk`), `desktop/src/preload/ask.ts`. Web owner: `web/src/hostAsk.ts` (the contract) and the page that reads `?ask=1`.

The small window is the shell's own page on the core's address, with `ask=1`, the interface language, the host and the OS in its query and the token in its hash as the main window has it.
It opens 380 px wide to the right of the picked target, else to its left, else just inside its right edge, top-aligned and kept on the screen, above the overlay while the pick is up.
Its page reaches the host only through `window.hideAsk`: `onUpdate` for each state of the pick (`reading`, `ready` with its bundle, `failed` with `permission` or `read`), `endPicking`, `close`, `setHeight`, which the host keeps between 120 and 640 px and on the screen, and `openHide`, which brings Hide's window forward, made again when the operator closed it, as the Dock's or the tray's Open Hide makes it, with Hide Bot's room, where the small window's conversation is kept (the shell's `open_hide_bot` command, held until the shell holds a live snapshot, as a notification's click is).
What the page draws (the input, the chip, the answer) is its own.
