# Update, uninstall and troubleshooting

- Code: `hided/src/core_update.rs`, `hide-kit/src/agent_update.rs`, `hide-holder/`, `hided/src/cli.rs`
- Index: [INSTALL.md](../INSTALL.md)

## Update

A packaged release of hide updates itself from [with-hide/hide's releases](https://github.com/with-hide/hide/releases).
It looks shortly after it opens, every two hours after, and when you come back to the app an hour or more after it last looked, takes the highest release whose files for this system are all uploaded, and downloads it in the background.
An update already waiting is replaced by a newer release that comes out meanwhile, so the one you install is the newest.
Nothing shows while it looks or downloads.
When the update is ready, a dot appears on the `?` button at the bottom of the sidebar, and the last line of the Help menu reads `hide <version> ready · Restart`.

An update can be required.
A release that fixes a problem every older version has names the oldest version that may keep running in its notes, as the hidden line `<!-- hide-min-version: X.Y.Z -->`, and an app below it shows its ready update's card as **Required update**, with no close and no **Later**, until you restart.
The card says your work does not stop, because a restart closes only the window ([UI_BEHAVIOR.md](../UI_BEHAVIOR.md#help-menu)); it never takes the keyboard from a pane and never restarts the app by itself.
The highest such line among the releases your app may take counts, a line naming a version above its own release is ignored, and taking the line out of a release lifts the requirement at the next look.
Only an app that has this behavior follows the line: 1.2.8 and earlier show an ordinary update card.

- **Restart** in the Help menu, or **Restart now** in Settings > About, closes the window, installs the update and opens the new version.
- Without that, macOS and Windows install it the next time you quit hide, and the next launch is the new version.
  On macOS and Windows, closing hide's last window while an update is ready quits hide to install it, since the app otherwise keeps running with no window (on Windows, while Ask with a hotkey is on; with it off the close quits anyway).
- Linux installs it only when you choose Restart, after the system asks for your password; cancel the prompt and the update stays ready.

Settings > About shows the update row under the hide version: up to date with when it last looked and **Check now**, looking, downloading with its progress, ready with **Restart now**, or that it could not look or download with **Check again**; the reason is in the app's log.
**Check for updates…** in the app menu on macOS, or the Help menu on Windows and Linux, opens that row and looks at once.
On macOS, Windows and Linux alike the release's update file must be signed with one of two keys the app was built with, one in use and one spare, and must name the version the release is tagged with; that file names the installer's SHA-512 digest, so the signature covers what is installed.
A release with no signature is passed over, and an update whose signature is not by one of those keys reads as a look that failed: nothing is downloaded, an update that was ready stays ready, and the app keeps its version.
A download whose digest does not match the signed update file is discarded and nothing is installed; on macOS the update must also carry the same Developer ID signature as the app.
An app from before the signatures reads the same files as ever and checks only the digest, so the protection starts with the update after the first version that has it.

The **Get preview versions (rc)** switch in About, off at first, also takes release candidates (`v<version>-rc.<n>`) from the next check on.
Turning it off never installs a lower version: an app on a release candidate waits for the next stable release above it.
A development build (a version that is not a release number, such as `0.4.0-main.<commit>`), an app run from a source checkout, and a Linux app not installed from the deb or rpm never look for updates, and About says updates are off.
A CLI-only install ([Install only the hide command](install-release.md#install-only-the-hide-command)) never updates itself either: run the install command again to replace the standalone `hide` binary with the newest stable release.

The window is the only thing an update closes.
The core and the agents keep running; the new app replaces a `hided` still running from the previous build with one of its own build, and a `hided` that will not stop makes the app show its start failure instead of attaching to the old one.
Every pane keeps running: its holder runs from a folder of its own build under `~/.hide/holders`, never from the app, and the new daemon attaches to it as it does after a restart; new panes start from the new build's folder, and an old build's folder is removed once no holder runs from it.
A Hide Bot at work goes on through the update the same way ([A bot's room](../adr/0073-bot-room.md)): the new build shows its reply, its steps and its waiting card as they went on, and starts it with its own build once that work is done.
The first start of this version does not move the Herdr an earlier Hide started into Hide; its saved work stays read only, to import as [First launch](first-launch.md#first-launch) says.
State under `~/.hide/state` and the desktop profile (`~/Library/Application Support/hide-desktop` on macOS, `%APPDATA%\hide-desktop` on Windows, `~/.config/hide-desktop` on Linux) both persist across an update.
Files the previous Swift app left under `~/Library/Application Support/hide/` are not read by the current app, apart from `state.json`'s shortcut bindings, which are imported once, and can be deleted by hand.
Each packaged launch replaces an outdated part of the kit on this machine, and each device connection does the same there, hook entries included; a part you removed stays removed.
A connected device whose system the package carries gets the new helper and pane holder on its next connection, and its panes keep running the same way ([Connect another Mac](connect.md#connect-another-mac-over-ssh)); you do nothing on the device.
When the core runs on another machine, a newer app updates it to its own build before it connects, once per connection, while agents keep running; it signs in to that machine twice, once to find the older core and once to update it and connect; if that fails, the window shows both builds with Retry, and the core goes on with its previous build.
An updated app on the core's own machine updates the core the login item runs in the same way, and an older app there puts its own build there, as it does with no login item (the operator's call: the app the operator opens is the build that runs); what a newer build wrote that the older one cannot read is set aside, never written over.

### When an update goes wrong

A published release is never changed; a bad one is replaced by a higher version, which the app takes at its next check or at **Check now**.
If the app does not open after an update, install the previous release from the Releases page by hand, as in [Install a release](install-release.md#install-a-release); `~/.hide` and the desktop profile stay as they are.
After you have used a profile in the agent list (Settings › Models by purpose) or Hide AI's agent items, 1.2.6 or earlier cannot read those choices; 1.2.5 or earlier also drops a session's profile from its launch record when it saves.
Read the profile rows of [What each system supports](systems.md#what-each-system-supports) before installing one of them by hand.
Before installing 1.5.2 or earlier by hand, let the bots finish or run `hide stop --bots`: those builds do not know the room a bot works in, read its turn as cut or ended, and can open its session a second time while it still works.
Memory turned off for every project (Settings › Hide AI) is a choice 1.5.4 or earlier does not know: it goes on reading each project whose own switch is on, and forgets the choice when it saves Hide AI's settings; turn those projects off one by one before installing one of them by hand.
While a mission holds a stalled node (`멈춤` in 내 차례), 1.2.6 or earlier cannot read the missions at all, since it does not know that reason; settle the card, or wait for its move, before installing one of them by hand. A phone app from 1.2.6 or earlier shows such a card's reason as a raw key until it updates.
The app never installs a lower version by itself.
An install cut off partway is finished by installing again:

- macOS: drag `hide` from the disk image to Applications again.
- Windows: run the release's `setup.exe` again; it replaces what is there and keeps your state.
- Linux: run `sudo dpkg --configure -a`, then `sudo apt install ./hide-v<version>-linux-x64.deb` again; on an rpm system, `sudo dnf reinstall ./hide-v<version>-linux-x64.rpm`.

An update from v1.1.1 or older to this version does not move the Herdr an earlier Hide ran into Hide, so three things are lost:
- The Herdr server an earlier Hide started keeps running beside Hide, with the agents in it; stop it yourself with `herdr server stop` once none of them is needed.
- The Hide state keyed by the old Herdr pane ids (letters, watches, mission and agent registrations) is not carried over; the import brings the tabs, layout and conversations, not that ledger.
- The Herdr integration entries an earlier Hide wrote into the agents' hook files stay in place; they do nothing without `HERDR_ENV`, and Hide no longer removes them.

## Uninstall

Quit hide and move `/Applications/hide.app` to the Trash.
A Hide Bot at work works on without Hide until its work is done or it comes to a step that needs leave, which it waits at, and ends once it has said nothing for a day; run `~/.local/bin/hide stop --bots` before you remove the app to end it at once, on macOS and Linux (the Windows uninstaller does it).
This removes the application but keeps `~/.hide` and the desktop profile, `~/Library/Application Support/hide-desktop`.
A machine that holds a core moved to it before 1.2.0, or that is connected to another computer, keeps its login item running until you remove it with `launchctl bootout gui/$(id -u)/dev.withhide.core` and delete `~/Library/LaunchAgents/dev.withhide.core.plist` on that machine.
Delete both directories only when you deliberately want to reset hide's saved state.
A machine that was paired with another keeps its core running under a login item; before you move the app to the Trash, run `hide stop --bots && hide always-on remove`, which removes the item, its marker and the builds under `~/.hide/core`.
Each agent's piece stays and does nothing once the app is gone ([agent-hooks.md](../agent-hooks.md#what-is-written-and-where) lists them): delete the Claude Code and Codex entries whose command carries `hide-subagents@`, any legacy Cursor entries carrying `hide-guidance@`, Grok's `~/.grok/hooks/hide.json`, the Pi and omp extensions named `hide`, and the `hide`, `hide-mission` and `hide-issue` skill stubs (and an earlier build's `hide-browser`, `hide-conductor`, `hide-plan` or `hide-task` stub, if an edit kept it); Codex's trust records stay in `~/.codex/config.toml` and match only Hide's own command, the folder trust Hide recorded for its own worktrees stays in `~/.claude.json`, `~/.codex/config.toml`, agy's `settings.json`, Grok's `~/.grok/trusted_folders.toml`, Pi's `~/.pi/agent/trust.json` and Qwen Code's `~/.qwen/trustedFolders.json` and names only those folders (Grok's names the main checkout of each repository Hide made a Grok worktree from), and a Herdr integration entry you edited or installed yourself stays until `herdr integration uninstall <agent>`.
`~/.local/bin/hide` stays as well until you remove it.
On Windows, remove hide from Settings > Apps.
That removes the app, its Start menu entry and its Apps entry, stops `hided` and ends the bots at work, and removes a paired machine's login item and its builds; Windows then asks once for permission to remove Hide's firewall rules, and a declined prompt leaves them in the `Hide` rule group until you remove it in Windows Defender Firewall; the panes' holders and the agents in them keep running, so no work is ended without you.
Close the panes in Hide before you uninstall, or end the `hide-holder.exe` processes yourself when you are done with them.
Then delete `%USERPROFILE%\.hide\runtime`, `%USERPROFILE%\.local\bin\hide.exe` and `hide.shim` (`hide.cmd` from an earlier build) and, if an earlier build left one, the `.hide-kit` junction beside them (the junction itself, not the directory it leads to), and the `HKCU\Software\Classes\CLSID` key whose default value is `Electron Notification Activator` and whose `LocalServer32` names hide's `hide.exe`.
On Linux, run `hide stop`, then `sudo apt remove hide` or `sudo dnf remove hide`, which also stops each local account's `dev.withhide.core` user unit and, running as that account, removes the unit, its marker and `~/.hide/core`, and remove `~/.local/bin/hide`; an account from a directory service (LDAP, SSSD) runs `hide stop && hide always-on remove` first.
As on the other systems the panes' holders and the agents in them keep running, so close the panes in Hide first or end the `hide-holder` processes yourself.
On every system the agents' pieces and `~/.hide` remain until you delete them.
To remove a CLI-only install ([Install only the hide command](install-release.md#install-only-the-hide-command)), delete `~/.local/bin/hide` on macOS or Linux, or `%LOCALAPPDATA%\hide\bin\hide.exe` (and its folder) on Windows; delete `~/.hide/bot` as well to remove saved bot credentials.

### Earlier builds and the transition

An older build reads only the old places, so opened after the move it starts empty.
The coordination transition has no rollback; the preserved old folders remain available for the operator to inspect or delete.

## Troubleshooting

### The window shows a connection failure instead of the app

The desktop host shows `Starting Hide…` while it is connecting, and a failure page with `Retry` and `Copy diagnostics` (the app's build, the reason code and the host log's place) when it cannot reach the daemon: `cli_missing` when no `hide` executable was found, `start_failed` when the CLI could not start it, `no_response` when it started but never answered, `state_refused`, with the file's path under the reason, when the daemon stopped on a stored file it could not make this machine's, `made_as_administrator`, with a command under the reason, when Hide 1.5.6 or earlier first ran as administrator on this Windows account, so its folders belong to the administrators, and `running_as_administrator`, with the command that ends it, when a Hide opened as administrator still runs: run the command in a terminal opened as administrator, then press `Retry`.
A Hide opened as administrator also ends by itself ten minutes after its last window closed, when none of its terminals is open.
Read the host log at `<profile>/logs/desktop.log` (the profile is `~/Library/Application Support/hide-desktop`, or `HIDE_DESKTOP_USER_DATA_DIR`) for the detail behind whichever reason the page shows.

### A pane does not open

If the app connects but no pane opens, the daemon could not start the pane's holder, and its diagnostic log (`Logs/core.jsonl` in the state folder) records why under a `pane_holder.` kind, such as `pane_holder.start_refused`.
The holder is `hide-holder` beside `hided` (in `hide.app/Contents/Resources` on macOS, `resources` on Windows and Linux), with its pinned ConPTY runtime in `holder-conpty` beside it on Windows; an install missing either cannot open a pane, so install the app again.

### An agent cannot start

Run `command -v claude` or `command -v codex` in your login shell and complete that CLI's own sign-in flow.
hide never substitutes the other agent when the selected executable is missing.

### Remote workspaces do not connect

Confirm the SSH host works outside hide first, with the same alias the device was added with:

```sh
ssh <host-alias> true
```

hide runs that same `ssh`, so what fails there fails in hide too; the device row in Settings says whether to sign in, check the server key or retry, with ssh's last line when it could not connect, the diagnostic log keeps ssh's own words, and `Test` names the stage that failed.
What ssh asks is answered on the device row; hide does not store, log or copy an answer.
