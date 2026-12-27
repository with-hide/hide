# Connect a phone or another computer

- Code: `hided/src/mobile/`, `hided/src/moved_core.rs`, `hide-peer/`, `hide-node/src/ssh/`, `hide-relay-protocol/`
- Index: [INSTALL.md](../INSTALL.md)

## Connect your phone

On macOS, Windows or Linux, open Settings › Devices, choose **+ 기기 추가** and then **폰**: it shows the QR once the relay is connected.
Every phone pairs with this one QR, and there is nothing to turn on first.
Scan that QR.
On an iPhone, install the App Store app (Hide - Remote Coding Agents) and scan with its **Scan QR code** button; on another phone, scan with the camera, which opens `app.withhide.dev`.
Choose **연결** to see your agents and reply to them.
You need no Hide account, payment or Tailscale installation.
The QR expires after five minutes or after one phone uses it.

Your phone and computer encrypt the messages before they leave either device.
The relay passes them along and cannot read your conversations, commands or phone credentials.
It can see routing identifiers, when connections happen and how much data passes through.
Keep the computer running and connected; when it sleeps or goes offline, the phone shows that it cannot connect and retries when it returns.
The relay does not keep messages for later delivery.

Add the phone app to the Home Screen and enable notifications there if you want them.
A phone paired through the older Tailscale address cannot connect any more: its row in the **폰** group asks you to scan the QR again, with **QR 보기**; scan it and enable notifications once in the app.
The device name in the phone header lets you switch computers; **기기 추가** adds another computer that runs Hide, including inside the Home Screen app, and says where an SSH server is added instead (in the computer's Hide).
Each computer allows four paired phones; Settings › Devices lists them in its **폰** group, where each phone's ⋯ renames or disconnects it.

A computer paired with yours by its link pairs a phone from its own screen in your window, in its Settings › Devices, as on its own window.
On a computer no Hide window shows, such as a server you reach over SSH, run `hide phone pair` in a terminal outside Hide's panes: it draws the QR in the terminal and waits until a phone scans it.
It needs a terminal window big enough for the QR, about 80 columns by 45 rows, and says how big when the window is smaller; it never prints the link the QR holds.
`hide phone list` shows the paired phones, `hide phone rename <phone> <name>` changes the name this computer shows one under (an empty name gives back the one it paired with), and `hide phone remove <phone>` disconnects one, by its name or the id the list shows.
When a new phone pairs, the phones already paired with that computer are told once.

If the computer and the phone are on the same Tailscale network, the iOS and Android apps go straight to the computer over Tailscale and use the relay only when that does not answer within a few seconds; the conversation stays encrypted the same way.
For that, Tailscale must be signed in on both, with HTTPS certificates turned on in the tailnet's admin console; Hide then adds its own `tailscale serve` entry on port 47443 while a phone is paired, and removes it when the last phone is gone.
On Linux, run `sudo tailscale set --operator=$USER` once so Hide may add that entry.
Nothing asks you to set this up: without it the relay carries the phone, and **연결 정보…** on a phone's ⋯ says which way it is connected now.
On a network where a company security program inspects connections, Hide accepts what the computer accepts: the company's root certificate has to be in the computer's own trust store (the macOS keychain, the Windows certificate store, or the distribution's CA files on Linux), where the company normally puts it.
When it is not, `hide phone pair` and Settings › Devices say that this computer does not trust the relay's certificate.
With no phone paired and no QR open, the computer keeps no Tailscale entry, and no relay link unless a program on another computer is connected to a bot or a bot's connection code is waiting.

## Connect another computer that runs Hide

Two computers that each run Hide can open each other, with no account and no sign-in: one shares a link, both screens show the same four words, and each person says yes.
On the computer to be opened, open Settings › Devices › `기기 추가` › `Hide가 있는 컴퓨터` and press `공유하기` under `이 컴퓨터를 열게 하기`; the link works once and for nine minutes.
On the other computer, open the same window, paste the link under `다른 컴퓨터 열기` and press `연결`.
Both screens then show four words: check that they are the same words in the same order, press `같아요` on the computer that pasted the link and `허락` on the one that shared it.
The allow window says what allowing gives: the other computer can run commands and agents here and see the screen, and its Hide program and agent hooks are installed in this account.
A no from either person, two minutes without an answer, or a closed window connects nothing.

The connection is one-way until the other way is allowed too: the computer that was opened shows `<name>도 열기` on that row, and the other computer answers in the same allow window.
Each direction is paused, resumed and removed on its own from the row's ⋯ menu; removing a computer that opens this one cuts it off at once, and what it already ran or read cannot be undone.
The two connect directly when they can, over SSH when the computer that opens the other reaches it through an SSH alias that signs in without asking, and through Hide's relay when neither works; a row that is not connected says why when the relay is the reason, and a relayed row says why SSH was not used when the operator can do something about it.
The first time you share a Mac or add a device, macOS asks whether Hide may find devices on your local network; without it two Macs on one network still connect, through the relay.

On a Mac that runs Hide with no app, a project in the Documents, Desktop or Downloads folder or in iCloud Drive needs one answer on that Mac's own screen: the first time a pane reads it, macOS asks there whether Hide may, and the pane waits until someone presses Allow (at the Mac, or over screen sharing).
From 1.2.12 that answer is kept for Hide and holds through updates; a pane opened before the update keeps asking under the old build's name until it is closed and opened again.
A project kept outside those folders, such as `~/projects`, needs nothing, which is the easy way on a Mac nobody sits at.
An answer of Don't Allow is undone in System Settings › Privacy & Security › Files and Folders, under hide.
One limit stays: an agent that opens such a folder for a reason of its own, as Claude Code does when its settings point into iCloud Drive, is asked the same way even when the project is elsewhere.

A computer you reach over SSH that already runs its own Hide needs no link: choose its Host under `기기 추가` › `SSH 서버`, and when the card says `Hide가 있어요 → 설치 없이 바로 이어요`, press `서버로 연결`.
Nothing is installed there and there are no words to compare, because signing in to that account over SSH already proves it is yours.
A computer that runs no Hide is connected the same way by default: the card says `Hide가 없어요. Hide를 깔아 서버로 연결하면 이 컴퓨터를 꺼도 계속 돌아요.`, and `깔고 서버로 연결` installs Hide's helper there, starts that account's own Hide and connects the two, so its work goes on while this computer sleeps.
An agent that Hide there says is installed starts in its terminals however that Hide was started, by its login item (`systemd --user` on Linux, launchd on a Mac) or over SSH: a terminal there finds what your own terminal there finds on the folders your login files put on `PATH`, such as `~/.local/bin` added in `~/.profile`, and on Linux also what Hide found in its usual install folders ([What each system supports](systems.md#what-each-system-supports)).
To use a machine over SSH alone, with only a small tool there and everything run from this computer, press `이걸로 연결` in the row under the card; a machine that cannot be a server (Windows for now, a Linux without systemd, a login that asks for a password) says why in one line and offers only that way.
At a terminal, `hide device add <alias>` takes the same way, and `hide device add <alias> --ssh` adds over SSH alone.
This works when `ssh <alias>` signs in without asking; a login that needs a password or a code pairs by a link instead.
The alias is kept: when the two find no direct path, they connect over SSH through it before falling back to the relay.
For a computer you paired before by a link or over SSH with an older Hide, run `hide device add <alias>` again; the alias is recorded once that computer proves its key over it.

From a terminal outside Hide's panes the same steps are `hide device share`, `hide device add <link>` and `hide device allow`, then `hide device pause`, `resume` and `remove <device> [--outgoing|--incoming|--both]`, `hide device request <device>` to ask the other way, `hide device update <device>` to ask a computer whose Hide is too old to connect to update itself, `hide device address <device> <ip:port>` to name an address to try first, `hide device rename <device> <name>` to change the name this computer shows it under (an SSH or WSL device's too), and `hide device retry <device>`, which dials the computer again and, where this computer opens it, tries again what this computer runs there, answered and waited for with `--wait` as an SSH device's retry is; `hide device list` shows who opens whom, whether the two are connected and, when they are, the path the connection takes now: direct, Tailscale, SSH or relay.
A connected computer can still have lost what this computer runs on it: under its line the list then says what that waits on or failed with and the one thing to do next.
`hide device address` saves the address and dials again; it does not say whether the address is reachable, the path in `hide device list` does.
`hide device switch <device>` switches an SSH device, or a WSL distribution of this PC, to the connection of the Hide on its machine; nothing else switches one, an update included.
The command passes the same rule as the `서버로 연결` button in Settings › Devices: a Mac that does not log in by itself is switched, and the command says that after a restart someone logs in to that Mac once; a machine the rule leaves stays as it is with the reason and the one thing to change in the answer: a login on a Mac nobody is logged in to, the lingering command on Linux, systemd in a WSL distribution.
`--install` starts a Hide there when that machine runs none, a distribution that is off is started for the switch, and a device another computer switched first is switched only once every terminal this computer runs on it is closed: until then the command says to close them and run it again.
A device that was switched is one line of `hide device list`, its machine's.
Sharing, adding a link, allowing, resuming, asking the other way, asking for an update and naming an address are yours alone: an agent in a Hide pane that runs them is refused.

## Connect another Mac over SSH

hide can run panes and agents on another machine and show its files and Git.
Open Settings, choose Devices, and add the machine with a label and the alias `~/.ssh/config` already knows it by; that alias is the only thing hide stores about it.
If `ssh <alias>` works in your terminal, the machine connects the same way: hide runs your system's `ssh` with that alias, so its keys, ssh-agent, ProxyJump, certificates and Tailscale SSH all apply as they do there for signing in; the link itself forwards neither your agent nor X11 (nor a GSSAPI credential) to the machine, whatever your `ssh` configuration says for that alias.
When ssh asks for something, the machine's row in Settings › Devices asks you: a password, a key's passphrase or a one-time code in a masked field, a server it has not met with its key fingerprint to trust or cancel, a security key to touch, or a page to confirm in your browser, which it waits five minutes for.
hide hands the answer to that ssh and keeps it nowhere, so a later connection asks again; for a key's passphrase the row shows the `ssh-add` command (`ssh-add --apple-use-keychain <key>` on a Mac) that puts the key in your agent so it is not asked again.
A reconnect hide starts on its own asks nothing and stops at Sign in on the row until you press it; a server whose key no longer matches `known_hosts` is refused without asking, with the `ssh <alias>` to check it in a terminal.

An agent in a Hide pane that you ask to add a machine does it with `hide device add <alias> [--name <name>]`, run on the machine that runs Hide, and `hide device remove <id or alias>` removes one as Settings does; a machine added by its alias is named by its own machine id once it first connects, and its alias keeps naming it.
The command registers the machine without Hide's helper, and its answer tells the agent to ask you to choose Allow and install on the machine's row in Settings › Devices: installing writes that account's hook files, which only you agree to, and until then the machine's files, Git and terminals wait.
`hide device list` shows each machine's id and where its connection is: connected, connecting, your turn, or failed; it is connecting only while an attempt runs, and a machine whose last attempt ended is failed with its reason, whether it is an SSH device, a WSL distribution or a paired computer.
For your turn it names what the row waits on (Allow and install, a sign-in to type, a server key to trust, or a browser page with its link), and for a failure it names the row's one action for it (sign in, check the changed server key with `ssh <alias>` in a terminal, or retry once what ssh's last line names is fixed) with the finer cause beside it; it never carries what ssh asks in its own words or anything you type.
`hide device retry <id or alias>` starts the attempt the row's Retry starts, which may ask you on the row, and with `--wait` answers once the machine is connected, it is your turn, the attempt failed, or five minutes passed; a machine already connected, connecting or waiting on you gets no new attempt.
When it is your turn the agent asks you for what the row needs, such as "type the password or code ssh asks for on the row": no command answers what ssh asks, trusts a server key or allows the helper, so those stay yours, on the row.
A machine that once ran the Hide app and no longer does keeps that app's `hide` command and agent hooks beside its own; `hide device leftover show <id or alias>` lists them, and `hide device leftover remove <id or alias>` takes them off, leaves the app's files and a Claude Code or Codex entry whose command someone changed, and is refused while that app's Hide still runs there ([agent-hooks/installing.md](../agent-hooks/installing.md#more-than-one-hide-on-an-account)).
A remove is refused while a file tab of that machine is open, because Settings stores the tab's draft first and the command cannot; a command run on a connected machine is refused with `device_not_permitted`.

The remote machine needs nothing of Hide's first.
For a supported system and processor, Allow and install puts the helper and the pane holder there, and the machine's node runs each of its panes in a pane holder, which keeps the pane's program running when the node or its link restarts; the next link's node finds it ([ARCHITECTURE.md](../ARCHITECTURE.md#a-device-on-the-cores-own-engine)).
Hide starts, stops and changes no Herdr there, and the saved work of a Herdr on that machine can be imported read only, under the machine's name ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#importing-a-herdr-session-into-hide)).
For a device of another system or processor than its own, Hide downloads the device's kit from the release matching its own version on first connection: first that release's `device-bundles.json`, which must name this exact build, then the kit, whose size and SHA-256 it checks against that manifest, and it caches the verified files under `~/.hide/cache/device-bundles`.
The app carries no device kit and no manifest, only its own native programs.
An Intel Mac or a Windows ARM PC is unsupported, because Hide ships for Apple Silicon Macs and x64 Windows PCs only; the device row says so without attempting a kit download or install.
A cached kit works without a new download; a different app build replaces files that no longer match.
A missing release, download or verification failure is shown on the device row with Retry; a local/main build says that it has no published release to download the kit from and names its folder, unless its developer supplied local device artifacts there.
Adding the machine installs the same kit a first launch installs here, under that account's home, with the form listing each part and where it goes: Hide's helper and every part's files in `~/.hide/host-helper`, the `hide` link in `~/.local/bin`, the Claude Code and Codex hook entries.
A machine allowed for the older `~/.local/share/hide/host-helper` is not asked again: its next connection installs in `~/.hide/host-helper`, re-points the `hide` link and the hook entries there, and then removes the old helper folder, the old `~/.local/state/hide/workspace-bridges`, and `~/.local/share/hide` and `~/.local/state/hide` when they are left empty.
Once the helper runs from `~/.hide/host-helper`, a later step that fails (a hook entry or a link) shows on that machine's row while the old helper folder is kept as long as anything still names it, and the next connection finishes it; removing the old folders is retried on each connection and logged, not shown.
Every connection brings the kit up to this Hide's version, and a part you removed there stays removed until Reinstall on that machine's row.
A pane on that machine can then run `hide file open`, `hide diff open` or `hide browser open http://localhost:3000`, and the result opens in this Hide, with `localhost` meaning that machine; that shell's `PATH` has to include `~/.local/bin` for a bare `hide` to be found.
`hide .` in such a pane adds that machine's folder as a project of this Hide, when it is not one yet, and brings this Mac's Hide window to it ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#opening-a-folder-from-a-terminal)); in a plain SSH shell on that machine it works too while that machine is connected, as the account Hide connects with; any other `hide` command there still needs a Hide pane.
Its agent panes show labels and Workspace guidance as panes on this Mac do, with the labels made on this Mac from the device's conversations, which the helper reads and sends in memory only (this Mac keeps on disk only the session proof, the hashes of the turns already analyzed and the label the model wrote, so a restart neither asks the model about them again nor loses the label, and no request, reply or path of the conversation).
A device's session gets its Project's Memory from this Mac's store through the device's helper: the index of cards when the session starts and the cards that fit each prompt, while the device is connected and Hide's hook is installed there.
`hide memory` in a device's pane asks that same store, so its answers are this Mac's: `memory_off` until you turn Memory on for the Project in Hide.
The store stays on this Mac and is never copied to the device.
A machine allowed by an earlier version of Hide gets the whole kit on its next connection without asking again; a machine added without the helper installs nothing and does not connect until you press Allow and install on its row, because its files and terminals all travel through the helper's link.
Only supported device platforms get the kit; another platform shows why on its row and does not connect.
Removing a machine while it is connected takes Hide's hook entries, the `hide` link, the skills Hide put into the agents' folders from the store with `~/.hide/store` (a skill you had there and the store took over stays), and the helper folder `~/.hide/host-helper` off it, and leaves `~/.hide/kit` and `~/.hide/agent-hooks`; removing it while it is not connected leaves them there, where they do no harm, and adding it again replaces them.
The Herdr copy an earlier Hide put under `~/.hide/host-helper/herdr` there stays: removing the machine does not take it off, so delete that folder by hand once no Herdr server runs from it.
Each device row in Settings shows whether the remote session is connected and, when it is not, why in one of three states with its one action: a sign-in is needed or was refused (Sign in), its server key changed (the `ssh <alias>` to check it in a terminal), or it could not connect (ssh's last line, or a plain sentence when `ssh` is missing or too old, and Retry); ssh's full output goes to the diagnostic log.
`Test` runs the SSH, authentication, protocol, PTY and Git stages one after another and lists the first one that needs attention on that host.

## A core moved to another Mac before 1.2.0

Hide no longer moves a core: every computer runs a core of its own, and two computers work together by connecting ([Connect another computer that runs Hide](#connect-another-computer-that-runs-hide)).
Versions before 1.2.0 could move this Mac's core to an always-on Mac reached over SSH; no version since has moved one, and Settings and `hide device` offer nothing of the kind.

A Mac whose core was moved then is split from it the first time this version reaches the other Mac, without a question, because moving the core there was the consent:

1. This Mac updates the core on the other Mac to this app's build over the SSH alias the move used, as it always did.
2. The two are connected both ways over that same SSH login, as `SSH 서버` connects a computer that already runs Hide: no link, no words to compare.
3. This Mac reaches the other Mac once over the connection two Hides use, so a login that works is not taken for a connection that does.
4. This Mac sets its record of the moved core aside and runs a core of its own; the window reconnects to it by itself.

An SSH login that asks for a password or a key's passphrase is asked once, on this Mac's window, for all of it.

The other Mac keeps the moved core as its own: its projects, missions, letters, work and phone pairing stay as they are, and nothing closes.
Work started from this Mac's window while the core was moved stays that core's work.
The terminals that ran on this Mac for that core keep running here as that core's work on this Mac, and the other Mac's window goes on showing them; this Mac's new core starts empty of them, and this Mac's window shows the other Mac as a connected computer.
What this Mac held before its core moved away is kept apart in `~/.hide/state/moved-out/`, never deleted and never merged.

While the other Mac cannot be reached, this Mac's window says `이전 대기 중` and tries again by itself; nothing changes until it answers.
A build that does not split says `다시 연결하는 중` there, as it did before.
When the split cannot be made (the other Mac's Hide refused, the two could not reach each other over the new connection, or this Mac could not save its side), this Mac goes on as before, its window a window of the moved core, and its own row in Settings › Devices says why in one line with `다시 시도`.
A move that was cut short before 1.2.0 and never finished is not split, whichever of the two Macs still owed a step: Hide refuses to start on that folder and names the 1.2.10 release that finishes or undoes it.

What it leaves on each machine:

| Where | File | What it is |
| --- | --- | --- |
| This Mac, before the split | `~/.hide/state/core-placement.json` | Where the core runs (the SSH alias, the machine, the core's program and state folder), and `disconnected` while you disconnected from it |
| This Mac, after the split | `~/.hide/state/moved-out/core-placement.json` | That record, set aside |
| This Mac | `~/.hide/state/moved-out/<move>/` | The state this Mac held before its core moved away |
| This Mac | `~/.hide/device-node/` | The terminals this Mac ran for the moved core, with `guest.json` naming the other Mac as their owner after the split |
| The other Mac | `~/Library/LaunchAgents/dev.withhide.core.plist` | The login item that runs `hided core-login` at login and keeps the core running; kept while this Mac still dials it and, once the two are connected, as any connected computer's is |
| The other Mac | `~/.hide/state/Logs/core.log` | What the login item's core prints, set aside as `core.log.1` once it passes 1 MiB, replacing the one before; the running core looks at its size every minute and goes on in a new file |
