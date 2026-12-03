# A device's two ways, over SSH or as a server

- Code: `web/src/settings/DeviceWays.tsx`, `web/src/settings/switchWays.ts`, `hided/src/pairing_ssh.rs`
- Index: [settings-language-devices-agents.md](../settings-language-devices-agents.md)

## How a device is connected

A device row carries one outline mark beside its name for how it is reached, `SSH`, `WSL` or, once it was switched, `서버`; a computer paired by a link carries none.
On this computer's own window a marked row opens when it is pressed, and a row opened stays open until Settings › Devices is left; any other window shows the mark and opens nothing.
Opened, the row shows the two ways as two cards side by side, `서버로 연결` first, the way Add device recommends, and `SSH로 바로 연결` (`WSL로 바로 연결` for a distribution), one above the other when the row is narrower than 32rem (operator decisions 2026-11-26, 2026-11-28; `DeviceWays`, `web/src/settings/deviceWays.css`); a device added over SSH stays on SSH until its `서버로 연결` is pressed.
The card in use carries `지금` and an outline, which moves to `서버로 연결` while a switch runs.
Each card leads with the reason to choose it, what this computer's sleep does: `이 컴퓨터가 잠들면` over `미션과 자동화도 멈춰요` in the warning colour, and `이 컴퓨터가 잠들어도` over `<기기> 기기가 켜져 있으면 거기서 계속 돌아요` in the success colour, which promises only what a device that is on and reachable does, never that a mission goes on through this computer's sleep by itself (operator decision 2026-11-28).
Under it a small picture shows where Hide runs, this computer beside the device: Hide on this computer and `작은 도구` on the device, or Hide on both.
Rows `에이전트`, `미션 진행` and `자동화` follow, and one beat of eight seconds shared by both cards closes this computer's lid halfway through: as it sleeps the direct card's rows turn from `돌아가요` to `하던 일은 계속해요`, `멈춰요` and `멈춰요`, the server card's to `계속 돌아가요`, and the device's Hide pulses.
A fourth row, `<기기>에서`, does not move: `Hide 화면이 없어요` on the direct card and `앱을 깔면 바로 써요` on the server card.
Then one line of when to choose the way (`이럴 때: …`), and on the server card `대신 메모리, 상시 지침, 폰 연결은 그 기기에서 따로 해요`.
The direct card's foot says `그 기기엔 작은 도구만 깔려요`; the server card's foot holds what that machine was read as, with the `서버로 연결` button beside it, or under it when the words take more than one line.
The picture and the rows move only while the row is open, on screen and in a window that shows, and with reduced motion they rest on the asleep moment; a screen reader hears the asleep words and one sentence for each picture.
A WSL distribution runs on this PC and sleeps with it, so its cards draw no sleep line, picture or rows and each says its one sentence of what it is for instead (`가볍게 써요. …`, `그 기기에도 Hide를 두고 따로 쓸 때. …`); a switched distribution is known by its connection inside the one machine (`Peer.path` `local`), so one that is not connected draws the SSH card's picture.
A Windows device shows one faint line in the cards' place and nothing to press, in 1.2.12 (operator decision 2026-11-24): `Windows는 아직 버튼으로 서버로 연결할 수 없어요 · 서버로 쓰려면 그 PC에 Hide를 설치하고, 이 기기를 뺀 뒤 기기 추가에서 연결해요`; `hide device switch` leaves it with the same words ([INSTALL.md](../../INSTALL.md), What each system supports).
Opening the row reads the machine once over the device's own login, an `ssh` that asks nobody, and changes nothing there (`pairing_look_switch`); the place says `확인하는 중` until it answers, what was read stays while the row is open, and opening it again reads again.
A device that is not connected is not read and says `연결되면 확인해요`.
What was read decides the button, in one place hided owns (`pairing_ssh::Condition`), which `hide device switch` passes too:

| The machine | Button | The line at the server card's foot |
| --- | --- | --- |
| Mac, automatic login on | on | `자동 로그인 켜짐` |
| Mac, automatic login off | on | a warning, `자동 로그인이 꺼져 있어요 · <기기> 기기가 재시동되면 그 Mac에 한 번 로그인해야 다시 연결돼요`, and `방법` |
| Mac, FileVault on | on | the same warning with no `방법`, since macOS offers no automatic login there |
| Mac, nobody logged in to its desktop | off | `<기기>에 로그인한 사람이 없어요 · 한 번 로그인한 뒤 다시 눌러 주세요` |
| Linux, lingering on | on | `linger 켜짐` |
| Linux, lingering off | on | `linger 꺼짐`, then `연결할 때 Hide가 켜 봐요` |
| Linux, only an administrator can turn it on | off | `linger 꺼짐 · 관리자만 켤 수 있어요`, the command to run there with its copy button, and `다시 확인` |
| No systemd (a WSL distribution) | none | `이 배포판에는 systemd가 없어서 서버로 연결할 수 없어요` |
| Its SSH login asks for a password, a passphrase or an answer | none | `SSH 로그인 때 비밀번호를 물어서 서버로 옮길 수 없어요` |

`방법` opens a small window under the button with the three steps that turn automatic login on, on that Mac; closing it reads the Mac again, so the warning leaves once the setting is on.
Lingering is turned on only by the press: opening a row never changes the account, and a press that could not turn it on leaves the device as it is and shows the administrator's line, which stays until the account is read as lingering.
A read that failed for another reason says `조건을 읽지 못했어요` with `다시 확인`.
Pressed, the server card shows in place of its picture and rows the five steps hided runs, `조건 다시 확인`, `<기기>에 Hide 띄우기`, `두 Hide 연결`, `열린 터미널 넘기기`, `프로젝트 등록`, while the direct card keeps `지금` and says `다 끝나면 서버로 바뀌어요`; the ones behind are checked, the one under way turns and is the only bright one, and there is nothing to cancel.
The steps are the core's (`Device.switch_step`), so every window of this computer draws the same one, and a switch asked at a terminal draws them too.
The press is the consent to start a Hide on a machine that runs none, so nothing more is asked.
A switch the operator asked for wakes a distribution that is off, as its Reconnect or its choice in Add device does (B43); nothing else starts one.
A press that did not switch the device leaves it as it was and says why in one warning line at the server card's foot, with `다시 시도`: `<기기>에 Hide를 띄우지 못했어요 · 다시 시도해 주세요`, `그 컴퓨터의 Hide를 이 버전으로 업데이트하지 못했어요 · 다시 시도해 주세요` when the Hide there could not be updated before its pairing, a refusal the Add dialog words in its own words (one line for one refusal, such as `그 컴퓨터에서 Hide를 열어 주세요`), the same for the connection, which is also what a login that asked or ended during the press says (the password line is only the row's read, made before any press; `switch_cut` at a terminal), or, when another computer switched the device first and this one still runs terminals on it, `<컴퓨터> 컴퓨터가 먼저 <기기> 기기를 서버로 옮겼어요 · 이 컴퓨터의 <기기> 터미널 N개를 닫고 다시 해 주세요`; no switch closes a terminal.
That line stands until the next press, until the row is folded or opened again, whose read draws what the machine says now, the password line among them, or until the device's connection drops, which shows `연결되면 확인해요` instead.
When the new connection is confirmed the device keeps its id, its name and its place on the rail, its row is the paired machine's with the `서버` mark, open as it was, and its running terminals carry on.
A switch that paired the two machines and stopped before the device took the new connection still leaves one row and one tile, the device's: the paired machine has none of its own while it is that device (`Peer.helper_device`, which the core writes, read by `machinesWithOwnRow` in `web/src/pairing.ts`), in Settings, on the rail and in `hide device list`.
A machine that also opens this computer keeps its own row, since that direction is the operator's to see, pause and remove.
A device added over SSH, from Add device's `SSH로 바로 연결` or `연결`, a distribution's `추가`, or `hide device add --ssh`, is added and used over that login whatever its machine can do, a Mac nobody is logged in to and a Linux account that cannot linger among them, so an Add never ends without its device.
At a terminal `hide device switch <device>` passes the same read: it prints the warning of a Mac without automatic login and goes on, and for a machine the table leaves it answers why with the one thing to change; `--install` allows a Hide to be started on a machine that runs none, and without it the command names the machine and starts nothing ([INSTALL.md](../../INSTALL.md)).
Once a switch lands, the window that watched it says once, at the top of the opened row, `메모리와 상시 지침은 <기기>에서 새로 시작해요`, with how many of this computer's projects were registered in that machine's Hide under it and `확인`, which takes the notice away; no strip is drawn over the window, and a window that did not watch the switch says nothing.
The machine keeps the name its device had here, not the one it calls itself; the projects this computer had registered on the device are projects of that machine's own Hide from then on.
A terminal the new connection could not take up again is closed, never started again as a new shell: the machine's row then says `터미널 N개를 이어받지 못했어요 · AI 대화는 이어서 열 수 있어요` under its name, and each closed agent's conversation is under `보관됨` for `이어가기`; the line goes when that Hide restarts.
A switched machine's row opens on the same two cards with `지금` on `서버로 연결`, its condition at that card's foot and no button, and at the direct card's foot `돌아가려면 이 기기를 빼고 SSH로 다시 추가해요`; a Mac switched with automatic login off keeps the warning line there.
That way back keeps the terminals: removing the machine leaves its shells running there, on that machine's own screen as any removed computer's work is, and adding it again over SSH takes each one up in its pane, the same shell, with nothing restarted on either computer.
A terminal is taken up so only once the computer that switched it is no longer paired with that machine; while it still is, the terminals stay that computer's and the re-added device restores none of them.
A switched Mac that is not connected is read once over the login it was switched through, when Settings › Devices opens and when its row opens, and only a Mac read as having nobody logged in says `<기기>에 로그인하면 다시 연결돼요` under its name; one SSH does not reach either says only that it is not connected.
