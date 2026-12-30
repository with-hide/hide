# Shared parts, motion and the connection

- Code: `web/src/mobile/layout.tsx`, `web/src/mobile/mobile.css`, `web/src/mobile/App.tsx`, `web/src/mobile/PageStack.tsx`, `web/src/mobile/stack.ts`, `web/src/mobile/slide.ts`, `web/src/mobile/edge.ts`, `web/src/mobile/appBack.ts`, `web/src/mobile/viewport.ts`, `web/src/mobile/appKeyboard.ts`, `web/src/mobile/keptTop.ts`, `web/src/mobile/link.ts`, `web/src/mobile/OfflineText.tsx`, `web/src/components/ui/sheet.tsx`, `web/src/components/ui/sheet-pull.ts`, `web/src/components/ui/press.ts`, `mobile/`
- Index: [phone-app.md](../phone-app.md)

## The phone app

The app follows the phone's light or dark choice, draws text a quarter larger than the desktop, and keeps every control at least 44 points tall.
The app's own background, seen for a moment behind the keyboard and before the first screen, is the page's in its default color theme.
The iPhone's keyboard and what stands over it move as one, up and down, with no gap, no overlap and no step back between them, while the head stays in place (operator, 2026-12-26):

- A reply box, an agent's, a bot's, over the terminal and over a View alike, rides on the keyboard with what stands over it, and the words over them ride along while they stand at their end; while older words are read they stay where they are and the box passes over them.
  iOS draws nothing new of a page for the first tenth of a second and more that its keyboard comes up, so the app carries a picture of them in the keyboard's own animation (`carry` in `mobile/ios/App/HideShell/Sources/HideShell/ShellViewController.swift`), and the page tells it what that is as a finger comes down (`tellRiding`).
- A sheet opened on its field rises in one motion to its place over the keyboard, which it knows from the last one (`web/src/mobile/appKeyboard.ts`), and closed it goes down together with the keyboard; the page under it keeps its height and its bar all the while.
- Where the press itself turns the page to something else, the keyboard leaves by itself and the page has all the room at once.

In the iOS app every screen keeps clear of the notch, the home indicator and the keyboard, and the page itself does not rubber-band or zoom.
In a browser and a Home Screen app the page is as tall as what the keyboard leaves of the screen, so the reply bar stays above it there too, and a detail read at its bottom keeps its newest line in view above the reply bar when the keyboard comes up; one scrolled up to older lines stays where it was.
That holds however the conversation was opened, the first time, on its kept copy, at a place come back to that shows the end as well, or with words that came meanwhile, and through every step of the iPhone's keyboard, since the box counts from its end ([Scrolling a conversation](conversation.md#scrolling-a-conversation)).
In the apps the page is as tall as its web view, which the app itself makes shorter for the keyboard, and takes no height from the visual viewport: Chromium takes the keyboard off that once more until the two agree, and the iPhone tells it a frame late, which lifted a sheet twice (`followVisualViewport`, `web/src/mobile/viewport.ts`).
While a field being written in has the keyboard, the page stays at its top whenever the browser moves it, before, with or after the keyboard's resize (Safari often pans a few hundred milliseconds after it), so every raise of the keyboard, the first or a later one, after a list scroll or on another agent, shows the header, the newest line and the reply bar above the keyboard, and the page is back in place when it goes down.
Every screen scrolls in a box of its own rather than as the page (`data-phone-scroller`, `PageStack.tsx`), in the apps, a Home Screen app and a browser alike (operator decision 2026-12-24): a list bounces at its ends in the iOS app and keeps its place under another screen, and in return a browser's toolbar no longer folds away for a list, as it never did for a conversation.

## Parts every screen shares

A finger on a button or a row is answered at once and fades over a quarter of a second once it leaves (`web/src/components/ui/press.ts`, operator decision 2026-12-24): a row and an icon take the fill a mouse's hover has, and what has a fill of its own or is words alone dims; a mouse sees what it saw before.
A long press in the apps selects no head, tab, button, list or row and opens no callout on one, while a conversation, a terminal's lines, a result and what is written in a field stay selectable (`mobile.css`).

Every sheet from the bottom is one kind of sheet (`SheetContent side="bottom"`): it comes up over the dimmed screen in 0.44 seconds and goes the same way, showing what it held until it is gone, with a grip on its top edge and no close button; a screen reader has `닫기`.
A finger pulls it down from anywhere on it, and let go past 30% of its height, or flung down, it closes; let go earlier it settles back (`sheet-pull.ts`).
A list inside keeps its own scroll: a pull that starts while the list is scrolled down moves the list, and one that starts at its top moves the sheet; a field and a slider keep their own drag.
A press on the dim, a swipe from the left edge in the apps and Android's back close it too, and however it closes, the keyboard of its field starts to leave with it.
The button that opened it has the focus again, for a keyboard and a screen reader, and wears no ring where a finger closed the sheet; a sheet closed by a key leaves the ring as before, and the next key brings it back (`useReturnFocus`, `web/src/components/ui/layer.ts`, every menu and dialog too).
Its title, side room, room at the foot and height are the sheet's own, the same in all of them: it is as tall as what it holds, up to a finger's height under the top of the screen, then scrolls under its head, and in a browser it stands over the keyboard.
As it goes, what is under it takes a press at once, the button that opens it again included; a sheet closed as it rises, or opened again as it goes, turns from where it stands.

A list's head (에이전트, 미션, PR; `ScreenHead`) stays at the top while its list goes under it: once the list is off its top the head is lower, its title smaller, and what passes under shows blurred over a line; nothing in the list moves for it.
A page's head (`PageHead`) is two lines beside the back button, the title over one line of what the page is about, with its action at the right; on a conversation's page the two lines are one press that opens the rest ([An agent's page](conversation.md#an-agents-page)).
On a page that scrolls as one, a mission's, it is `large`: a low bar with back and the action that stays, blurred over a line once something passes under it, and under it the title in large with its line, which go up with the page; the bar then says the title small, with a turn mark that goes back up while the page asks something there.

A reply field (`Composer`) lights its send in lime while there is something to send, and a press on send, ■, 🎤 or anything else in its frame leaves the cursor in the words and the phone's keyboard up.
Its words run the whole width of the frame, at the size a conversation reads, and grow to six lines, or to a quarter of what the keyboard leaves of the screen where that is less, before they scroll by whole lines; its controls stand in one row under them: `+`, a bot's agent chip, whose effort leaves where the row has no room for it beside the model's whole name, then 🎤, ■ and send at the right (operator 2026-12-28).
While it listens, the words heard and their bar take that same shape.

With the phone's reduced-motion setting none of this moves: a press lights and goes out, a sheet and a screen open and close, and a head changes at once; what a finger holds still follows it.

The apps answer four things with one light tap under the finger (operator decision 2026-12-24): words sent (a reply, a post, a start, a hand-over), an answer or an approval, a merge, and a sheet as a pull closes it.
Nothing else taps, words that could not go out do not, and a browser or an app from before it stays still.

Every chip on the phone, a row's children chip and its mission chip, has the desktop chip's shape, a fill with small corners and a border only while a child asks the operator, and draws the desktop's face inside it: the mission's mark (✓ once done) and `k/n`, in 내 차례's colour for the operator's turn, and the missions tab wears the same mission mark.

## Moving between screens

A screen opened by a press slides in from the right in 0.4 seconds over the one it was opened from, which moves a little to the left and dims; going back takes it off the same way (operator decision 2026-12-24).
Another tab's list comes in as a short fade, and what nobody pressed for on that screen stands at once: a tapped notification, the app's start, another computer, the sample computer and the start pages.
While a screen comes in, a second press lands on nothing, so two presses open one screen.

The screens going back passes stay as they were left, up to three of them (`KEPT_UNDER` in `store.ts`: a list, a mission and an agent opened from it are the usual walk): where each was read, a mission's steps, and the words being written; an agent gone back to shows the conversation it had while the computer sends it again.
What was said meanwhile joins it at its end and nothing moves, the older pages read back to included (`rejoined` in `protocol.ts`); only where more was said than one page holds does it start again from its newest page.
An agent opened from a conversation goes back to that conversation, and one a notification opened goes back to the page under it.
A reply being written to an agent stays until the computer takes it, under another screen and after the agent is left alike, and leaves its field then whatever stands over it.
It passes with every word it showed, since the phone draws a message as the page's own elements and never in an editor (`DrawnPlain` in `web/src/MarkdownText.tsx`), which React would end with the screen it hides.
Until it is on view again such a screen draws nothing, holds no timer, takes no keyboard and asks the computer for nothing, and no screen reader finds it; a sheet or a find left open on it is closed.
The phone's store alone says where the person is; `PageStack.tsx` follows it, and a screen whose mission, bot, pull request or automation left gives way to its tab's list.

In the apps a finger that moves across from the left edge takes the screen with it and shows the one under it, as it was left; let go past the middle, or flung, it goes back, off at once while the page draws the screen under it anew, and let go earlier it settles and nothing has changed.
Over an open menu or sheet that swipe closes it instead, and from a View, the start settings and the add-computer page it goes back as the finger is let go, with nothing following it; a swipe starting inside the page, and a finger from the edge that goes up or down or has nothing to go back from, keeps the page's own scrolling or panning.
Android's system back goes one step in the same order, an open menu, an open sheet, the screen, and on a list with nothing open it is Android's own, which shows what is behind the app and leaves it.
A phone browser keeps its own back swipe, and nothing on the page follows a finger there.

A second press on the tab whose list is on view takes that list to its top, and so does a tap on the iPhone's status bar.

A list screen (에이전트, 미션, PR) comes back to where it was read from anything opened over it and from another tab, 모든 기기 too when the row pressed was another computer's; from then on only the person moves it, and the app opened again starts at the top (`web/src/mobile/keptTop.ts`).

The bar is on the lists only; a page has none, and its back, or Android's system back pressing it, returns where it was opened from, through one back record (`backTrail` in `store.ts`).

## Launch and reconnect

A notification cold start keeps the launch background until its agent can open, without showing the computer or agent list on the way.
An offline, refused or unavailable connection still shows its existing recovery actions.
Opening a computer the phone already keeps goes straight to its own app on one connection; only a computer that moved to another phone protocol reopens once at that one.
Coming back to the app after 45 seconds or more away reconnects at once over the relay, instead of first waiting for an answer on a connection the computer may already have let go; after a shorter time away, on a direct connection, or with a computer from before this, the phone asks the open connection and keeps it if it answers.

When hided is out of reach the last list stays and the app retries on its own: a dot by the title, then the list dimmed under one line ([A lost connection](../devices/phone.md#a-lost-connection)), without a network too.
A Mac that went to sleep shows it too: the phone asks hided when it has heard nothing for 20 seconds and counts it lost 10 seconds after an unanswered ask, and on returning to the phone it asks at once, or over the relay connects anew at once when hided has already let the connection go, so the connected state never outlasts a hided that has stopped answering by more than 30 seconds.
