# The first screen, the start sheet, Settings and notifications

- Code: `web/src/mobile/StartScreens.tsx`, `web/src/mobile/loader.tsx`, `web/src/mobile/ScanQr.tsx`, `web/src/mobile/StartSheet.tsx`, `web/src/mobile/StartWords.tsx`, `web/src/mobile/AgentChoice.tsx`, `web/src/components/agent-chip.tsx`, `web/src/mobile/SheetPages.tsx`, `web/src/mobile/start.ts`, `web/src/mobile/SettingsScreen.tsx`, `web/src/mobile/SettingsParts.tsx`, `web/src/mobile/push.ts`, `web/src/mobile/appPush.ts`, `web/src/mobile/appNotices.ts`, `hided/src/mobile/push.rs`
- Index: [phone-app.md](../phone-app.md)

## Pairing and the first screen

The QR opens a quiet device-first page: the hide wordmark, a device icon and wrapping device name, one short line on what the phone can do, and a compact secondary 연결 button.
The five-minute expiry and, on the hosted app, end-to-end encryption note sit below the main content.
Pairing refusals use the same layout and keep their existing recovery actions.
연결 opens the list and a one-time hint to keep hide on the Home Screen; an expired or spent code says so, a fifth phone is told the limit and to revoke one on the Mac, and a page opened with no code or credential says to scan the QR from Settings > Devices > Add device > Phone.

A protocol mismatch uses the same device-first layout, the two version numbers with labels, and a secondary action to choose another device.
Home-screen and notification prompts are plain rows separated by spacing, without repeated filled accent buttons or enclosing cards.

The start page with no computer connected is a first screen that says what to do, in order (`web/src/mobile/StartScreens.tsx`).
It has `hide` with a gear at the right, the title `컴퓨터를 연결하세요`, one line (`Hide는 내 컴퓨터에서 도는 에이전트를 폰에서 보고 답하는 앱이에요.`) and three steps: `컴퓨터에 Hide 설치` (`맥, 윈도우, 리눅스` and a `withhide.dev` link that opens outside the app), `설정 > 기기 > 기기 추가 > 폰 열기` (`컴퓨터의 Hide에서 QR이 보여요`) and `아래 버튼으로 QR 스캔`.
At the bottom is the big `QR 스캔` button, and under it `체험해 보기` with its one line.
With two computers or more, or a computer whose connection was refused, the page is the list of computers it was; with one, it opens that computer ([Mobile companion](../devices.md#mobile-companion)).
In the app `QR 스캔` opens the camera at once; a browser has no native scanner, so it opens 컴퓨터 추가 ([Mobile companion](../devices.md#mobile-companion)).
The gear opens the same display and about rows as the Settings page, with `연결한 컴퓨터가 아직 없어요` under 연결된 컴퓨터, and a back arrow returns to the first screen; a language chosen there applies at once.
The demo's own Settings page is unchanged.

## Scanning the QR

The iOS app's scanner is a full-screen camera view (`HideScannerPlugin.swift`) with the title `QR 코드 스캔`, the line `틀 안에 QR을 맞추면 바로 읽어요`, a frame with the rest dimmed (only what is inside the frame is read), `QR은 어디 있나요? 컴퓨터의 Hide > 설정 > 기기 > 기기 추가 > 폰` at the bottom, and a close button at the top right.
The camera permission is asked when `QR 스캔` is pressed, never at launch.
Both apps' scanners close on the first code read: a Hide pairing link goes on to pairing, any other puts one warning line above the scan button, then `다시 스캔` (Doop P2, P3): `예전 방식의 QR이에요. …` for an older Hide's Tailscale QR (`/m/#pair=`), `Hide QR이 아니에요. …` for the rest; native code answers only which (`PairLink.refusal`), never the text.
When the camera is refused, or cannot be opened (another app holds it), the view is not black: it says `카메라를 쓸 수 없어요` with `QR을 읽으려면 카메라 권한이 필요해요. iPhone 설정에서 Hide의 카메라를 켜 주세요.` and a `설정 열기` button that opens the app's page in iPhone Settings, and the close button is there in every state.
The Android app's scanner is Google's code scanner, drawn by Google Play services, so the app has no camera permission and its words never name one.
Its screen is a Play services module the app asks for before the first scan (ADR 0061), and when it cannot open the warning line above the scan button says why, with the phone's own camera as the way out (its App Link opens the app): `스캐너를 준비하고 있어요. 잠시 뒤 다시 누르거나 폰 카메라로 QR을 찍어 주세요.` while the module is still coming, `Google Play 서비스가 없거나 오래돼서 스캐너를 열 수 없어요. 폰 카메라로 QR을 찍어 주세요.`, or `스캐너를 열지 못했어요. 다시 누르거나 폰 카메라로 QR을 찍어 주세요.`; 컴퓨터 추가, which has the paste row, adds `아래에 QR 링크를 붙여넣어도 돼요.`
`scanErrorOf` in `web/src/mobile/ScanQr.tsx` is the one place both apps' scanner answers are worded; an answer it does not know reads as the scanner failing on Android and as the camera message (`카메라를 사용할 수 없어요. 권한을 켜거나 QR 링크를 붙여넣으세요.`) on iOS.
The words are sent by the page, in the language and with the catalog it shows, so the scanner never disagrees with the page.
A browser draws the same view itself (`WebScanner` in `web/src/mobile/ScanQr.tsx`), dark whatever the page's theme, with the frame where the app draws it and only what is inside it read; it asks for the camera when `QR 스캔` is pressed, stops the camera when it closes, connects or the page is hidden, and answers any other code as the app does (`readScanned`).
A camera the browser refuses or cannot open says `카메라를 쓸 수 없어요` with `브라우저에서 이 페이지의 카메라를 허용하거나, QR 링크를 붙여넣으세요.` and a `QR 링크 붙여넣기` button that closes the view and opens the link field, since a page cannot open the browser's settings.

## The start sheet

The bar's `+`, 에이전트 시작, on every list, opens the start sheet in the desktop [Start panel](../start-usage.md#start-panel)'s order, with no title drawn (a screen reader hears one): where, one line of words (the project `›` the branch, after the device where it is another one, by its name filled in the other-device colour, or after the open computer's name alone, which opens nothing, where the phone keeps two computers or more), then the instruction as bare words, `에이전트에게 무엇을 요청할까요?`, which take the keyboard, then the files attached to it, then one line: a round `+`, who starts as one chip, 🎤 in the app, and a round send that turns lime once there is something to send.
The project word says `컴퓨터에서 프로젝트를 먼저 추가하세요` and opens nothing when the machine has no project, and no word shows before the targets arrive.
The project and branch words turn the sheet itself to their list, which slides in from the right under its name and `‹`, a row as tall as a finger with a check on the chosen one; a pick or `‹` slides the words back with the keyboard in them, and no sheet stands on the sheet.
The chip says what a start runs, the agent's logo with its model and effort (`Opus 5.6 · xhigh`), the default by what it runs as; where the agent's CLI does not say, the agent's name stands alone; an agent whose start takes no effort shows its model alone, and short of room the model's name is cut and the effort stays.
A press on it turns the sheet to `에이전트` the same way, one page with all three choices: a pick applies at once and the page stays, and `‹` is the way back.
The project list has a search field, then This Mac's projects, then each device's under its name, each project once with `브랜치 N` when it has more than one checkout; a device that is not connected is dimmed under `<device> · 연결 안 됨` and its projects cannot be chosen, and past 256 places the list keeps the ones used last and ends with one dimmed `외 N개` (en `N more`).
Choosing a project starts on its main checkout, and the sheet opens on the first project's main checkout.
The branch list has a search field and only the chosen project's checkouts, its main one first, marked `기본`, then the rest as the Mac lists them, each name on one line, cut short when long; a folder that is not a Git project has no branch word.
A Mac older than the project words sends each place whole, and the sheet lists each as a project of its own named `project · branch`, with no branch word.
The page's first row holds the agents the phone can start with their marks, and scrolls sideways; the models and efforts under it are the desktop panel's, by its own rules over the lists the computer sends (`start_catalog`'s `agents`): the same names in the same order for the chosen place's machine and profile, each model once with a check on the one a start runs, then the efforts as one strip under `생각 깊이`, the default of each wearing the desktop's dot, beside a model's name and under an effort's so no cell widens, with no strip for an agent whose start takes none.
The strip lights the default effort until another is chosen; choosing the default's own, or pressing the lit one, goes back to the default, which then follows the model.
All three are preselected from the choice the desktop and every phone share; changing the agent takes the model and effort last chosen for it, and nothing stands under the models while the list is being read.
An agent with no list to choose from has the desktop's line there instead, a finger tall, to type a model's name in, with why there is no list and that an empty line is the agent's default under it ([Start panel](../start-usage.md#start-panel)).
A computer from before these lists sends model ids alone and takes no effort: the page lists the ids with none marked, a second press on the chosen one choosing nothing again, and there is no effort strip; an older phone reads the lists' ids as before and starts with the agent's own effort.
Where the chosen place's machine is connected and lists agent profiles, an agent on the page names the profile a start there runs with (`Claude Code · 회사`), the project's choice or the machine's default as the core picks it, and ends in that account's weekly percent left, `—` where it is not known and for another device's accounts, by the desktop [Start panel](../start-usage.md#start-panel)'s rule; a machine that lists none, and an older computer, show the agents' names alone.
`+` attaches photos and files as a reply's does, with the same picker, thumbnails, uploads, limits and lines ([Files in a reply](reply.md#files-in-a-reply)); the send waits until every file is in, files alone are an instruction, and the agent's first words begin with the files' paths on the machine it starts on, a device's staged there first.
A computer whose start takes no files (its targets say no `files`) shows no `+`; where the chosen machine takes none (one whose own Hide dials this computer), `+` is off under `<device>에는 폰에서 파일을 붙일 수 없어요`, and a file already picked holds the send there rather than being left behind.
🎤 dictates into the instruction ([On the phone](../voice-input.md#on-the-phone)).
The send starts the agent there, and the phone lands on the 에이전트 list, where its row comes in.
The desktop does not follow a phone start: the visible tab and the keyboard stay where the operator has them, and the new agent only appears in the sidebar and the lists like any other.
Pressing the send again for the same text, files and choice after a lost answer sends the same request id, and hided starts one agent for it.
While hided is out of reach the sheet shows the unreachable line and keeps what was written; a refused start shows its reason inside the sheet and keeps the text and the files, which only a start that went clears; files the computer let go of with a lost connection go up again first.

## Settings

Settings is a page of its own (`web/src/mobile/SettingsScreen.tsx`) that `설정` at the foot of the device sheet opens ([The device sheet](list.md#the-device-sheet-and-every-computer)); it has a back arrow and no bottom bar, and it reads top to bottom as the computers this phone is connected to, 알림, 표시, 정보.
Each is a group as the desktop's Settings draws one (`Group`, `web/src/components/settings-rows.tsx`): its heading, a card of rows split by hairlines, each row one thing to read or press and a touch target tall, and a group's note under the card; a row carries a line under its name only where the desktop's has one, which on the phone is the notification row's.
연결된 컴퓨터 lists each paired computer as the device sheet's rows, split by the card's hairlines; a press switches to it, `기기 추가` opens 컴퓨터 추가, and a row's long-press menu offers 컴퓨터 지우기, which asks `컴퓨터 이름: 이 폰에서 연결을 지울까요? 다시 연결하려면 새 QR이 필요해요.` before it removes the computer from this phone.

In the demo 연결된 컴퓨터 holds three rows, the sample host with its `샘플` mark, `내 컴퓨터 연결하기` and `체험 끝내기`, with the note that nothing goes to a computer under the card.

The first screen's 언어 value reads `폰 따라가기` (the phone's own language) while no computer is connected, and `Mac 따라가기` only inside a computer; the camera view says the camera is already open (`카메라가 이미 열려 있어요. 닫고 다시 시도해 주세요.`) when another screen holds it; an Android scanner that cannot open is worded as the scanner paragraphs below say.
표시 has 언어 and 화면 as one-line values that open a bottom sheet to choose from, and under the card `이 폰에만 저장돼요`.
언어 offers Mac 따라가기, 한국어, English, 简体中文 and 日本語, each language named in itself; 화면 offers 시스템 따라가기, 밝게 and 어둡게.
Both start on the follow choice: Mac 따라가기 keeps the rule the phone already had (the core's language from the last agents frame, else the phone's own language), and 시스템 따라가기 keeps the phone's light or dark setting.
A choice applies as soon as it is tapped, with no reload, and in the iOS app a 화면 choice also sets the app's own light or dark style, so its status bar and keyboard follow.
It is kept in that browser's storage (one key, `hide.phone.settings`), so it survives a reload, and the start page that lists the paired devices reads the same key, so its first paint is already in the chosen language and theme.
Nothing is sent to the Mac: the desktop's language and mode, the phone protocol and the core are unchanged, and a different Mac's phone settings never move this phone's choice.
When the browser refuses the write, or its storage cannot be read, the page still works: a read failure shows the follow choices, a refused write keeps the choice for this visit and the note says `이 폰에 저장하지 못했어요. 앱을 닫으면 원래대로 돌아가요.`
The notification words follow the language in effect, so an explicit language also changes the words of the next notification.
정보 holds `개인정보 처리방침` (`https://withhide.dev/privacy`) and `지원` (`https://withhide.dev/support`), which open outside the app, then, in the iOS app, the app's version and build, and the phone protocol number.

## Notifications

The phone’s Settings offers `알림 받기`; a Safari tab without push is told to open Hide from the Home Screen first, and a refused browser permission shows "알림이 꺼져 있어요 · 설정 > 알림에서 hide를 켜세요".
A notification's title is the root's row title and, with a sentence, its body is `<translated row status> · <exact sentence> · <project>`; without a sentence it is the row's status word with the project (`승인 · <project>` in Korean), and a payload with no status code says the section (내 차례 or 읽을 것) in the phone's language.
The sentence is the core's chosen row detail, untranslated, and may appear in lock-screen previews according to the phone's setting (operator-approved update 2026-10-13); tapping the notice opens that agent's detail.
Every other line of 내 차례 rings the phones the same way, from the one ledger that rings an agent's (`hided/src/mobile/push.rs`), with the same moment to settle, the same rest while the computer is in use and the same close once the line leaves (operator decisions 2026-12-03): a Hide Bot thread's question is titled with the thread's first post and says `<bot> · <question>` (the bot's name alone for an approval that waits on the desktop), and a new question in the same thread rings again; a mission that is its own item of 내 차례 is titled with the mission; an automation that stopped for a person, and a once automation whose run ended, are titled with the automation, its ended run ringing once more.
These ring only a phone whose app opens them, as its notice registration says; an older app is rung for agents alone, since it would open such a notice as an agent that is not there.
Tapping one opens what its line opens: the thread with its card in sight, the mission's page or the automation's page; a question answered since still opens its thread.
Several lines that come at once are one notification, `내 차례 N건` over `<first line> 외 N-1건` as the desktop words it, and tapping it opens 내 차례; an app before mission-126 is sent the first line instead.
A notification whose line left 내 차례 closes when that computer's next notification arrives and when the app opens, on the list of computers or on a computer's page: the app asks each computer it takes notifications from for its list and, once that list came, closes that computer's notifications whose lines are no longer in it (by the computer's own set of what stands where it sends one, [status-model.md](../../status-model/row-presentation.md#phone-notices)), and never another computer's nor a notification that is no line's (a new phone's); a line its list could not carry (agents, missions or automations past the frame's caps, a record the computer could not read) keeps its notification; it is not closed at once, since the relay sends the apps no push that shows nothing ([INSTALL.md](../../install/systems.md#what-each-system-supports)).
The iPhone app's icon shows 내 차례's number, every computer's added, set when a notification arrives and when the app opens, those past the frame's caps counted; a computer whose count the app cannot know (a record it could not read, a computer from before it said how many it left out) leaves the number its last notification set.
The app keeps one count per computer, its cap counting those records: at most 32 (twice the 16 computers it pairs, so the counts of removed computers fit beside the paired ones), plus one for each of the app and its notification extension adding at the same moment, since the two add with no lock between them (33 with both); a new count past that first removes removed computers' counts, at most 32 a pass, and is refused when there is still no room, which leaves the number as it was, and a delete that fails never adds a count (`NoticeCounts.swift`).
The Android launcher draws its own dot or count of the notifications shown, and two computers' notifications of the same line stand side by side.
See [With and without Hide AI](../../status-model.md#with-and-without-hide-ai) for native question and plain-text question behavior, and cached-worker compatibility.
A revoked phone shows "이 폰의 연결이 해제됐어요. Mac에서 QR을 다시 여세요." and drops its own push subscription; a subscription it could not drop goes to the log, and the storage line appears only when browser storage failed.

알림 has the same `알림 받기` switch in the PWA and iOS app, with one line below for the current state.
Off says `에이전트가 내 답을 기다리면, Hide를 닫아 둬도 알려 줘요.` and On says `내 차례가 되면 알려 줘요.`
Turning it on asks the platform’s notification permission only from that press; while it waits, the switch is held and the line names the browser’s or iOS’s question.
The iOS app asks for banners, sounds and the icon number in that one question; an app allowed notifications before it asked for the number asks iOS for it once more when it connects, and never again, so a number the person turns off stays off; iOS shows no second question, and where it keeps the number off the person turns on 배지 in iOS Settings › Hide › 알림.
A browser without push holds the switch off and keeps the Home Screen guidance; a refused browser permission holds it off with the system-settings guidance.
When iOS refuses, the switch is off and held, the line says `iOS에서 Hide 알림이 꺼져 있어요.`, and `iOS 설정 열기` opens this app’s page there.
A registration failure shows `알림을 켜지 못했어요. 다시 시도해 주세요.` and allows another press; an older computer in the iOS app asks for a computer update.
The browser keeps its receiving choice on this phone across reloads and reconnects; without a saved choice it preserves the existing OS-permission behavior.
Turning it off tells the connected computer and removes subscriptions for every paired computer in this browser, while keeping the workers and their cached app usable.
A late registration cannot turn receiving back on; a cleanup failure says that not every notification could be turned off and offers the switch for another attempt.
While Off, reopening or reconnecting checks every paired computer’s subscriptions again, so a failed cleanup remains retryable after reload.
Returning to On restores each computer’s actual subscription when connected, even if that computer remembers receiving as On.
An unsaved browser choice shows the existing storage-failure guidance and survives visibility changes and reopening Settings until this page closes.
The iOS app removes this phone’s keys for every computer when turned off; removing a computer removes only that computer’s subscription or key.

In the demo the switch asks the same question and posts one sample notification on this phone, without actions: the first sample agent's title, then the status word, its question and its project, worded by the code that words a real notification; it names no computer, and no key is made and nothing is registered or sent.
In the iOS app a real notification tap opens its conversation, where the person can reply; long pressing a notification offers no Reply action, including the demo sample.
The browser demo keeps its notification row as `샘플` without a receiving control; only the iOS app can post the demo’s local sample notification.
