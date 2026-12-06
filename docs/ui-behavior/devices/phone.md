# The phone companion

- Code: `web/src/settings/PhoneRows.tsx`, `web/src/settings/ExternalToolsTab.tsx`, `web/src/mobile/HostList.tsx`, `web/src/mobile/demoSocket.ts`
- Index: [devices.md](../devices.md)

## Mobile companion

Every phone connects the same way on macOS, Windows and Linux: open the QR from Add device › 폰 and scan it with the phone (mission-127).
The phone and the computer are the only endpoints that can read their messages; Hide's relay cannot read the content it forwards.
No Hide account, login, payment or Tailscale setup appears in this connection flow.

The phone app is the one at `app.withhide.dev`, which the iOS and Android apps carry; a computer serves no phone page of its own.
Inside the iOS and Android apps, a computer that named its tailnet door in its last hello is tried there first for up to 3 s, and otherwise, or when that fails, the same session goes by the relay; a door that failed is not tried again for 10 minutes, or until the phone is back online or in the foreground, and the phone shows nothing of which road it took.
The hosted start page shows the paired-device list; choosing a device opens the bundle matching its phone protocol at `/p/<n>/`, and until it opens the page shows the blinking owl over the device name, `연결 중…` and 다른 기기 고르기 (`DeviceConnecting`, `web/src/mobile/HostList.tsx`).
With exactly one saved device that has not refused this phone, the start page skips the list and opens that device as if its row had been chosen, so the phone app opens on it at launch (`hostToOpen`, `web/src/mobile/hosts.ts`); two or more devices, or one marked 연결 해제됨, keep the list.
That device's own screen reaches the list through the header's device sheet and the Settings tab, which keep 기기 추가; the demo stays on the list and the first screen only.
Every way back to the list, 다른 기기 고르기 on the `연결 중…`, version and refusal screens and leaving the demo, lands on a list that does not open the device again: the start page's own `연결 중…` shows it in place, and the others open it at `/?list=1`; an address that names a device (a link or a notification tap), a pairing link and 기기 추가 (`/?add=1`) go where they did.
A QR opens the shared device-first page described below, with an escaped, wrapping device name, a short line about viewing and replying to agents, 연결, the encryption assurance and five-minute expiry guidance.
Its code leaves the address before connection and is never stored.
Expired and already-used codes retain the device's existing `code_expired` wording, and four paired phones retain the existing limit guidance.
An unsupported device uses the shared version guidance below, with the device name, labelled phone app and device protocol versions, and 다른 기기 고르기.

In the hosted app, the header's device chip opens the shared bottom sheet, titled 기기, where each saved device is one row of two lines: its name on one line, cut short when long, and under it the state's dot and word with, at the right, its 내 차례 and 작업 중 counts as two small numbers in the desktop's style (내 차례 in the hold colour, 작업 중 grey), or its last successful contact when offline.
Each row leads with the device's icon in a small rounded tile, a laptop for a paired computer; the device being viewed is outlined and its word is 지금 보는 중, with no extra line.
A device whose protocol differs from the open bundle shows a warning dot and both versions in its state's place, with no counts; selecting it asks the root loader for its matching bundle or update guidance.
Neither the root list nor a bundle's picker authenticates to an incompatible device to read its status.
Choosing another device replaces the page and closes the old connection; drafts and pending actions do not move between devices.
기기 추가, the sheet's last row, opens 컴퓨터 추가 under a back arrow (Doop P1): three steps, `컴퓨터의 Hide에서 설정 › 기기 › 기기 추가 › 폰을 누르세요.`, `나온 QR을 아래 버튼으로 찍으세요.` and `컴퓨터 이름을 확인하고 ‘연결’을 누르세요.`, the big `QR 스캔` button, `QR 링크 붙여넣기` as one small row under it that opens a link field and 연결 on one line in place, so the keyboard never covers 연결, and one quiet line, `SSH 서버는 컴퓨터의 Hide에서 추가하면 그 컴퓨터 밑에 저절로 보여요.`, since a phone never reaches an SSH server on its own.
Its back returns to the list, or to the first screen when no device is kept; 다시 연결 and the demo's way to a real computer open it too, and so does `/?add=computer`, which an older bundle still opens.
The start page has no computer to ask its language, so the add page speaks the phone's own language choice, else the language the last computer this phone showed chose (kept in this browser as `hide.phone.macLanguage`, absent while that computer follows its system), else the phone's language: the same language the app spoke.
The browser holds at most sixteen devices: a full browser says so above `QR 스캔` before anything is scanned, and a new device is refused while a kept one can still reconnect; a failed storage write is reported inline.
기기 지우기 is a device row's menu, opened by a long press (or a right-click or the menu key), never a button on the row; it asks for confirmation before removing that browser's saved connection and its notification subscription; scanning a fresh QR connects it again.
A device that refused this phone's credential (`revoked`) stays listed as a dimmed row marked 연결 해제됨, with the one line 7일 동안 쓰지 않았거나 이 기기에서 해제했어요 and 다시 연결, which opens the QR scanner, and 기기 지우기 in its long-press menu.
The browser keeps that device's name and room but not the refused credential, opens no status check, reconnect or notification worker for it, and a link to it shows the revoked guidance without dialing; a fresh QR from the same device clears the mark.
When a device is unreachable, the list stays dimmed and the list, detail and start sheet say `<device>의 Hide가 꺼져 있거나 잠자고 있어요 · 다시 시도 중`, with no Tailscale wording.
The existing automatic reconnect resumes when the device answers.

The first hosted pairing offers the home-screen hint until dismissed, once per browser storage, and keeps the existing 알림 켜기 action, denied-permission line and Safari-tab installation line.
Each saved device owns its own notification subscription; tapping a notification selects that device and opens its agent even when another device was last shown, on 볼 것 while the agent has a View to look at, as its 볼 것 row does.
The hosted app asks for no account, login or payment and loads no external script or analytics.
The list, conversation, reply, quick keys, start and wake behavior is the same on either road.

### Settings › Devices' phones

A phone is one more device: Settings has no page of its own for phones, and Settings › Devices lists them in a group `폰` after `컴퓨터` (operator review 2026-11-23; mission-127, Doop ① ② ⑦; `web/src/settings/PhoneRows.tsx`, the rules in `web/src/mobileSettings.ts`).
The group has nothing to turn on and no way to choose: every phone pairs with the relay's one QR, without a login, account or payment step.
The relay link runs only while a phone is paired or the QR window wants a code; with neither, no relay link remains and retry cannot create one.
The QR window's asking and the relay link being up are two facts: closed and opened again before the link it kept up has ended, the window gets its code on that link at once, and once that link has begun to end, from the next one, so it never stays at `연결 중…` while a link is up (`Mobile::release_relay`, `hided/tests/it/mobile_relay.rs`).
A phone an older Hide paired through Tailscale can no longer connect: its row says `QR을 다시 찍어 주세요` in the warning colour in place of its line, with `QR 보기` in the state's place, which opens the QR window, and keeps ⋯; it counts toward no limit and leaves by the seven-day revoke or `연결 해제`.
Each paired phone is one row drawn as every device is (`DeviceListRow`, Settings: Language, Devices and Agents): a phone icon, its name, a line under it with when it was last seen while it is away, whether notifications are on or off, and the days left before the seven-day revoke once it has been away a day, one state (`● 연결됨` or `● 연결 안 됨`), and ⋯ with `이름 바꾸기`, `연결 정보…` and, after a line, `연결 해제…`.
The pairing record carries no system of the phone's own, so the row shows none; the name it paired with comes from what the phone said it is (`iPhone`, `Android`).
`이름 바꾸기` opens the devices' rename field: `저장` keeps the operator's name beside the one the phone paired with in this computer's phone records (`mobile_rename`, saved before any list shows it), every list and `hide phone list` show it, and an empty field gives the phone its own name back; `hide phone rename <phone> <name>` does the same from a terminal.
`연결 정보…` says, in this order, `연결`, the road the phone's session came by while it is connected (`직접 · Tailscale` or `Hide 중계 (도쿄)`, from `phones[].road`), `마지막 연결`, `알림` and, once renamed, `연결할 때 이름`; the note under them says that only the phone and this computer can read the contents, and on the relay, or while no road is known, adds that the same Tailscale would connect the two without the relay; `연결 해제…` asks `<name> 연결을 해제할까요?` with `바로 끊겨요. 다시 쓰려면 QR을 새로 찍어야 해요.` and `연결 해제`, which closes that phone at once.
With no phone the group is one dashed row, `연결한 폰이 없어요.` with `폰 연결 ›`, which opens the QR window at once, on another computer's screen too.
Only while the relay is down or refused does one line over the phone rows say why, with 지금 다시 or 업데이트 where they help (`phoneProblem`); a relay still connecting, one that works, or one not running because nothing needs it says nothing there.
Tailscale is never a step: when this computer runs Tailscale, signed in with HTTPS certificates on, Hide puts its phone door on the tailnet (`tailscale serve` on port 47443, only while the relay link would run) and, once its own check through the door answers, tells each phone's app the address.
Any Tailscale trouble on the way, a foreign serve entry on that port included, is a diagnostic record only: the relay carries the phone and no screen says so.
The update action opens Settings > About; failures stay in that line without a banner or popup.
Opening the page makes no code and voids none.
Add device › 폰 opens the QR window: it shows the relay's one connection row (연결 중…, 연결됨 · Hide 중계 (도쿄), 중계에 닿지 않아요 · 다시 시도 중 with 지금 다시, 이 Hide가 너무 오래됐어요 with 업데이트, or the relay's capacity refusal reason) until the relay is up, then makes one code and shows the QR beside `폰으로 이 QR을 찍으세요`, `Hide 앱에서 ‘QR 스캔’을 누르세요.`, the App Store and Google Play badges, which open outside Hide, `앱이 없으면 폰 카메라로 찍고, 열리는 페이지에서 ‘연결’을 누르세요.` and `<m:ss> 뒤 만료 · 한 번만 쓸 수 있어요` (Doop ④); an expired code offers QR 보기 for a fresh one, a phone that pairs closes the window, and closing it takes the code with it.
Pairing spends the five-minute code; a fifth phone is refused on the phone with the limit.

The phone pause switch is on Settings > Notifications, and its choice survives a restart.
A phone is told only when an agent waits on the operator’s answer, a question, an approval or a block, never when it finishes (status-model.md, Phone notices).
A paired computer's screen in another window, and a linked computer's screen the older node link relays, draws the same group as this computer's own window, a paired computer's grant being already the owner's whole account (operator decision 2026-12-01; PRD device-connect-iroh D-70, D-76) and a linked computer reaching this one over the owner's own SSH login, where `hide phone pair` already runs: its phones' ⋯ with `이름 바꾸기`, `연결 정보` and `연결 해제`, and its QR, which the page's `+ 기기 추가` opens at once, with no choice of a computer, since that screen adds no computer; it watches the group as a window here does, so the code it shows is this computer's one code, shown on every window watching and ended when the last one watching leaves, that screen's connection dropping included; a phone paired from there stays paired when that computer is unpaired from this one, and nothing marks it apart.
A computer with no window pairs a phone from its terminal with `hide phone pair`, which draws the same QR in the terminal and says which phone connected, every line and every refusal (a window too small for the QR, a run inside Hide's panes) one sentence in the operator's interface language; `hide phone list`, `hide phone rename <phone> <name>` and `hide phone remove <phone>` are this group's list, 이름 바꾸기 and 연결 해제 ([INSTALL.md](../../INSTALL.md#connect-your-phone)).
When a new phone pairs, each phone already paired with this computer is told once, 새 폰이 연결됐어요 under the computer's name with the new phone's, whether or not the computer is in use, so a pairing the operator did not make is seen.
Each connected computer that may open this one is told once too: its window shows a notification titled 새 폰이 연결됐어요 with this computer's name and the phone's, whichever of its notification switches is on, even over a focused Hide window, and clicking it selects this computer's tile.

### Settings > Bots

Bots (봇) is a page of Settings' machine group, after Mobile, drawn from the core's `access` section (`web/src/settings/ExternalToolsTab.tsx`, `web/src/externalTools.ts`).
A bot is an AI or a program outside Hide's panes that works in Hide under a name, and this page is the only place one is made or approved: a bot waiting reaches no 내 차례, badge or notice, a request reaches the desktop's alone and never the phone ([A connection request](../workspace.md#a-connection-request)), and no `hide` command makes, approves, refuses, changes or disconnects a bot.
Every bot runs on the core's machine, so each line names that machine the way Settings names it.
Each bot is drawn as its owl on its tile colour, the same as its rail tile; a 전체 bot's owl wears a small lime square with a person in its lower corner, and a bot in its own space none.
Making a bot and the bots waiting for their AI are this machine's own window's alone: another machine's view of this one and the phone list the connected bots and make none.

봇 만들기, a secondary button at the head of 연결된 봇, opens the make dialog: the name the AI will use in Hide (영문·숫자·`. _ -`, 64자까지) with the owl it gets drawn beside the field as it is typed, and the two modes with one line each, 봇 공간 · 봇이 띄운 일은 봇 칸에 따로 모이고, 확인할 것도 봇이 받아요. 내 작업은 못 건드려요 and 전체 · 봇이 띄운 일도 내 목록에 들어오고, 확인할 것은 나에게 와요. 내 작업도 다룰 수 있어요, with 봇 공간 chosen, the narrower.
만들기 is off until the name is one the core takes; a name the core refuses says why under the field (같은 이름의 봇이 이미 있어요, the 16 bots full, four bots already waiting).
The core answers with the bot and a one-time code, and the dialog gives way to the sentence for the AI that will use it, `Hide의 <name> 봇으로 일해 주세요. <machine>에서 \`hide bot join <code>\` 명령을 실행하고, 연결되면 \`hide guide\`의 Bots 부분을 읽고 그대로 따라 주세요.`, where the machine is the core's by its own name, never This Mac, since the reader is on another machine's screen; 복사 copies it, and the note says 코드는 10분 안에 한 번만 쓸 수 있어요.
The sentence closes on its own once its bot no longer waits: joined, taken back, or gone with a restart.

연결 기다리는 봇 (with its count) lists the bots made here whose AI has not joined yet, at most four: the owl dimmed, the name with its mode as a pill, and `n분 남음` from the code's expiry; 문장 복사 reads the live code again from the core and copies the sentence, and 취소 takes the bot back.
A bot whose code ran out keeps its row and its name, holds none of the 16 places, and says 코드 만료 with 새 코드, which opens the sentence with a new code and ten more minutes.
The bot moves to 연결된 봇 when its AI runs `hide bot join` with the code; the codes live in the daemon's memory only, so a restart drops the bots still waiting.

승인 대기 (with its count) lists the requests a program put up itself with `hide bot request --name <name>`, one row per request: the owl the bot will get and the name it asked under, then the machine, the program that asked (or 알 수 없는 프로그램 when the system did not say) and when it asked.
Under them the same two modes, with 봇 공간 chosen; the approve button names the choice, 봇 공간으로 승인 or 전체로 승인, a secondary button beside 거절; the core's answer takes the request out of the group, and an approved one appears in the list below.

연결된 봇 · n / 16 lists the approved bots in the order they were approved.
Each row shows the owl, the bot's name with its mode as a pill (봇 공간 or 전체), and one line, its machine, its last use (moved at most once a minute) and `에이전트 N · 미션 N`, each piece kept whole when the line wraps; 모드 바꾸기, a menu of the two modes whose other one changes the mode from the bot's next command; and 끊기, which disconnects at once with no confirmation.
A bot in its own space that started agents or missions also says 끊으면 이 봇이 하던 일은 내 것이 돼요 under its line; a 전체 bot's work is already the operator's, so it does not.
With no bot connected the list holds 연결된 봇이 없어요 alone.

A row opens nothing: the counts are the whole of what it says about the bot's work, which the operator finds in the bot's cell on the device rail, by ⌘K and by the pane head's bot name (operator decision 2026-11-14).
The gallery draws the page from invented bots at `?scene=external-tools&state=pending|connected|invites|empty`, where making a bot answers with an invented code, and the rail's bot tiles alone at `state=rail`.

### Phone demo mode

Web owner: `web/src/mobile/demoSocket.ts` (the sample host), `demoData.ts` (its content), `Demo.tsx` (the marks and the host sheet's panel), `connection.ts` (`startDemo`, `leaveDemo`), `loader.tsx` (the entry); test owners: `web/src/mobile/demo.test.ts`, `web/src/mobile/demoScreens.test.tsx`.

A person with no computer running Hide can look around every screen of the phone app with sample data.
The start page that lists the paired devices ends with `체험해 보기` and one line under it, `샘플 데이터로 둘러보세요. 컴퓨터가 없어도 돼요.`; one tap opens the hosted phone at `/p/<protocol>/?demo=1`.
The entry is a plain row of the page, not a hidden switch, and it is there whether or not a device is paired.
The sample host is a socket the phone's connection opens in place of the relay's, so the store and every screen read the frames a real host sends and no screen branches on it.
It sends the lists, a conversation per agent, 볼 것 and the content of its Views, the start sheet's catalog and a card per pull request, and answers each request the way a Mac would, a moment later.
The list shows 내 차례, 읽을 것, 다시 볼 것 (one starred task), 작업 중 and 쉬는 중 in the core's order with a parent's children under it and 쉬는 중 folded behind `더 보기`, the first agent as the release mission's Conductor with its chip, and a working agent with its pull request's mark; an agent's detail shows its conversation, and a reply gets a sample answer in the same conversation.
The start sheet and the pull request's `맡기기` sheet add a sample row to 작업 중, which opens as a started agent's detail does; an answer to the mission's decision clears it, and `머지` takes the pull request off the list.
볼 것 holds one HTML page, drawn in the sandboxed frame, and one image.
An agent's 터미널 shows a sample pane in the terminal's colours: the request, the file it read and changed with the diff, the command it ran with its output, and its question or that it is still at work; the agent's own words follow the phone's language, and file names, commands and their output are code text.
The release mission's steps wait on each other, two side by side and two not begun after them, so its page shows the rail.
The sample agents are of a kind Hide has no adapter for, and no step names a worker, so a sample screen draws the neutral terminal mark and no vendor's name or logo (a store screenshot of the demo shows no other company's mark); the start sheet's agent word and list, which name the agents the phone can start with their marks, are the one place a product name or mark appears.
The sample text is the app's own and is worded in all four languages (`web/src/i18n/resources/mobileDemo.ts`), and it is worded again when the phone's language changes; pull request titles, branches and file names are code text and stay as written.
The demo opens no WebSocket and makes no request, so it works offline once the page is loaded; a first visit on the web with no network cannot load the page, while the iOS app carries it.
It writes no host entry, credential or notification subscription, offers no notification row, and a visit leaves only the phone's own language and theme choice, which the demo shares with the real app.
A visit adds at most 10 sample agents and 40 sentences to one conversation; past that the start sheet or the reply bar shows its ordinary failure line.
A slim bar, `체험 중 · 샘플 데이터` with `체험 끝내기`, sits over every screen of a demo.
`샘플` marks the host's name in the list's header, and the host sheet holds only the sample host, a note that nothing goes to a computer and nothing from the demo is kept, `내 컴퓨터 연결하기` and `체험 끝내기`.
`내 컴퓨터 연결하기` opens the real QR scan and paste page (`/?add=1`, with the camera permission), and `체험 끝내기` opens the start page, which has no trace of the visit.
