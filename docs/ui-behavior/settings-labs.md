# Settings: Labs

- Code: `web/src/settings/LabsTab.tsx`, `web/src/settings.ts`, `web/src/askHotkey.ts`, `desktop/src/main/ask/hotkey.ts`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## Labs

Settings › 실험실 (`Labs`, the App group's last page, `labs` in `SETTINGS_GROUPS`) holds features a person turns on themselves before they are everyone's (operator decision, 2026-12-15).
Every full Settings window lists it: the desktop app on each system and a browser tab.
Its first row is `태스크 보드`, off at first: the core's own switch (`ui_state.task_board`), so a turn of it shows in every window and no connection dims it ([The task board](task-board.md#turning-it-on)).
Its second row is there only in the macOS and Windows desktop app's own window, since the chord is that app's: `Hide & Peek`, one line of what it does that names the chord (`어느 앱에서든 ⇧⌘Space 키를 누르고, 콕 집어서 Hide에게 물어봐요.`), and its switch, off at first ([Ask with a hotkey](ask-hotkey.md#the-switch-and-the-resident-app)).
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

Check: `web/src/settings/LabsTab.test.tsx` (the board's switch, Hide & Peek's row left out where no app has it, the chord recorded, refused, restored and taken), `web/src/settings/ShortcutsTab.test.tsx` (the Hide & Peek line), `web/src/settings/AppNotes.test.tsx`, `desktop/src/main/ask/hotkey.test.ts` (the switch and the chord kept), `desktop/e2e/ask-labs.spec.ts` (nothing of it in the app before it is turned on or after it is turned off, the registered chord following the one picked on the page, and what was learned about an app deleted from the page).
