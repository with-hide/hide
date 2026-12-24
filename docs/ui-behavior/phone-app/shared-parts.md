# Shared parts, motion and the connection

- Code: `web/src/mobile/layout.tsx`, `web/src/mobile/mobile.css`, `web/src/mobile/App.tsx`, `web/src/mobile/viewport.ts`, `web/src/mobile/keptTop.ts`, `web/src/mobile/link.ts`, `web/src/mobile/OfflineText.tsx`, `web/src/components/ui/sheet.tsx`, `web/src/components/ui/sheet-pull.ts`, `web/src/components/ui/press.ts`, `mobile/`
- Index: [phone-app.md](../phone-app.md)

## The phone app

The app follows the phone's light or dark choice, draws text a quarter larger than the desktop, and keeps every control at least 44 points tall.
In the iOS app every screen keeps clear of the notch, the home indicator and the keyboard, and the page itself does not rubber-band or zoom.
In a browser and a Home Screen app the page is as tall as what the keyboard leaves of the screen, so the reply bar stays above it there too, and a detail read at its bottom keeps its newest line in view above the reply bar when the keyboard comes up; one scrolled up to older lines stays where it was.
While a field being written in has the keyboard, the page stays at its top whenever the browser moves it, before, with or after the keyboard's resize (Safari often pans a few hundred milliseconds after it), so every raise of the keyboard, the first or a later one, after a list scroll or on another agent, shows the header, the newest line and the reply bar above the keyboard, and the page is back in place when it goes down.
Every screen scrolls in one box of its own rather than as the page (`data-phone-scroller`, `App.tsx`), in the apps, a Home Screen app and a browser alike (operator decision 2026-12-24): a list bounces at its ends in the iOS app and keeps its place under another screen, and in return a browser's toolbar no longer folds away for a list, as it never did for a conversation.

## Parts every screen shares

A finger on a button or a row is answered at once and fades over a quarter of a second once it leaves (`web/src/components/ui/press.ts`, operator decision 2026-12-24): a row and an icon take the fill a mouse's hover has, and what has a fill of its own or is words alone dims; a mouse sees what it saw before.
A long press in the apps selects no head, tab, button, list or row and opens no callout on one, while a conversation, a terminal's lines, a result and what is written in a field stay selectable (`mobile.css`).

Every sheet from the bottom is one kind of sheet (`SheetContent side="bottom"`): it comes up over the dimmed screen in 0.44 seconds and goes the same way, showing what it held until it is gone, with a grip on its top edge and no close button; a screen reader has `닫기`.
A finger pulls it down from anywhere on it, and let go past 30% of its height, or flung down, it closes; let go earlier it settles back (`sheet-pull.ts`).
A list inside keeps its own scroll: a pull that starts while the list is scrolled down moves the list, and one that starts at its top moves the sheet; a field and a slider keep their own drag.
A press on the dim and Android's back close it too.
Its title, side room, room at the foot and height are the sheet's own, the same in all of them: it is as tall as what it holds, up to a finger's height under the top of the screen, then scrolls under its head, and in a browser it stands over the keyboard.
As it goes, what is under it takes a press at once, the button that opens it again included; a sheet closed as it rises, or opened again as it goes, turns from where it stands.

A list's head (에이전트, 미션, PR; `ScreenHead`) stays at the top while its list goes under it: once the list is off its top the head is lower, its title smaller, and what passes under shows blurred over a line, while the line under the title goes with the list; nothing in the list moves for it.
A page's head (`PageHead`) is two lines beside the back button, the title over one line of what the page is about, with its action at the right.

A reply field (`Composer`) lights its send in lime while there is something to send, and a press on send, ■, 🎤 or anything else in its frame leaves the cursor in the words and the phone's keyboard up.
It grows to four lines and then scrolls by whole lines, its buttons staying beside the last one.

With the phone's reduced-motion setting none of this moves: a press lights and goes out, a sheet opens and closes, and a head changes at once.

Every chip on the phone, the children chip, a row's mission chip and the detail's mission and pull request chips, has the desktop chip's shape, a fill with small corners and a border only while a child asks the operator, and draws the desktop's face inside it: the mission's mark (✓ once done), `!` for the operator's turn and `k/n`, and the missions tab wears the same mission mark.

## Moving between screens

In the iOS app, a rightward swipe from the left edge uses the visible back control: a conversation, mission or pull request returns to its list, a View returns to the conversation or the list it was pressed in, and the start settings and add-computer pages return through their own back action.
An open sheet prevents a swipe from pressing a back control behind it; swipes starting inside the page keep their horizontal scrolling or panning.

The browser phone app keeps its existing navigation.

A list screen (에이전트, 미션, PR) comes back to where it was read from anything opened over it and from another tab, 모든 기기 too when the row pressed was another computer's; from then on only the person moves it, and the app opened again starts at the top (`web/src/mobile/keptTop.ts`).

The bar is on the lists only; a page has none, and its back, or Android's system back pressing it, returns where it was opened from, through one back record (`backTrail` in `store.ts`).

## Launch and reconnect

A notification cold start keeps the launch background until its agent can open, without showing the computer or agent list on the way.
An offline, refused or unavailable connection still shows its existing recovery actions.
Opening a computer the phone already keeps goes straight to its own app on one connection; only a computer that moved to another phone protocol reopens once at that one.
Coming back to the app after 45 seconds or more away reconnects at once over the relay, instead of first waiting for an answer on a connection the computer may already have let go; after a shorter time away, on a direct connection, or with a computer from before this, the phone asks the open connection and keeps it if it answers.

When hided is out of reach the last list stays and the app retries on its own: a dot by the title, then the list dimmed under one line ([A lost connection](../devices/phone.md#a-lost-connection)), without a network too.
A Mac that went to sleep shows it too: the phone asks hided when it has heard nothing for 20 seconds and counts it lost 10 seconds after an unanswered ask, and on returning to the phone it asks at once, or over the relay connects anew at once when hided has already let the connection go, so the connected state never outlasts a hided that has stopped answering by more than 30 seconds.
